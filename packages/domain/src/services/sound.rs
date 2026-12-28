//! How good an audio file really sounds, and which release it says it is.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Command,
    sync::{LazyLock, Mutex},
    time::{SystemTime, UNIX_EPOCH},
};

use rustfft::{num_complex::Complex, FftPlanner};
use shared::models::{AudioQuality, Platform, Track};
use tagger::file::Origin;

/// Files of one release differ by a few seconds at most.
const SAME_LENGTH_SECS: i32 = 8;
/// Highest tones this close are the same, so a copy isn't judged by a rounding error.
const SAME_TONES_HZ: u32 = 1500;

/// What was measured in an audio file.
#[derive(Debug, Clone)]
pub struct Sound {
    pub quality: AudioQuality,
    /// Up to where there is sound. Compressing a file cuts off its highest tones, and
    /// saving it as FLAC afterwards doesn't bring them back.
    pub highest_hz: u32,
    /// What its format makes of the bits, compared to AAC, in percent.
    efficiency: u32,
}

/// Opus keeps clearly more at the same size, MP3 less.
fn efficiency(path: &Path) -> u32 {
    match path.extension().and_then(|e| e.to_str()) {
        Some("opus") => 125,
        Some("mp3") => 85,
        _ => 100,
    }
}

impl Sound {
    /// The bitrate an AAC file needs to sound like this one.
    fn detail(&self) -> u32 {
        self.quality.bitrate_bps / 100 * self.efficiency
    }

    /// Bits per second the sound is worth, given the highest tones it is judged by.
    fn worth(&self, highest_hz: u32) -> u32 {
        let by_tones = match highest_hz {
            0..=16_500 => 128_000,
            16_501..=17_500 => 160_000,
            17_501..=18_500 => 192_000,
            18_501..=19_500 => 224_000,
            19_501..=20_500 => 320_000,
            _ => u32::MAX,
        };
        let by_file = match self.quality {
            AudioQuality { lossless: true, .. } => 1_411_000,
            // Its size says nothing about what it was made from: the sound of a video,
            // which is 192 kbps at best.
            AudioQuality {
                converted: true, ..
            } => 192_000,
            _ => self.detail(),
        };
        by_tones.min(by_file)
    }

    fn beats(&self, other: &Self) -> bool {
        let (mut own, mut theirs) = (self.highest_hz, other.highest_hz);
        if own.abs_diff(theirs) < SAME_TONES_HZ {
            own = own.max(theirs);
            theirs = own;
        }
        let (a, b) = (self.quality, other.quality);
        // A few kbps make no difference, and are not worth replacing a file for.
        let clearly = |x: u32, y: u32| x > y / 10 * 11;
        let (own, theirs) = (self.worth(own), other.worth(theirs));
        if clearly(own, theirs) || clearly(theirs, own) {
            return own > theirs;
        }
        // A dull recording has no high tones to lose: then the better file still wins.
        // How good the file was that a converted one was made from, nobody knows.
        (a.lossless && !b.lossless)
            || (!a.lossless
                && !b.lossless
                && !a.converted
                && !b.converted
                && clearly(self.detail(), other.detail()))
    }
}

/// Results by path. A file that changed since is measured again.
struct Measured<T>(LazyLock<Mutex<HashMap<PathBuf, (Stamp, T)>>>);
type Stamp = (u64, Option<SystemTime>);

impl<T: Clone> Measured<T> {
    const fn new() -> Self {
        Self(LazyLock::new(Default::default))
    }

    fn get(&self, path: &Path, measure: impl FnOnce() -> T) -> Option<T> {
        let meta = std::fs::metadata(path).ok()?;
        let stamp = (meta.len(), meta.modified().ok());
        let lock = || self.0.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((at, found)) = lock().get(path) {
            if *at == stamp {
                return Some(found.clone());
            }
        }
        // Not under the lock: this takes a while, and others may be measuring too.
        let found = measure();
        lock().insert(path.to_path_buf(), (stamp, found.clone()));
        Some(found)
    }
}

/// Highest tones by path, with the size and time of the file. The only slow part, so
/// they are kept across restarts, beside the waveforms.
type Tones = HashMap<PathBuf, (u64, u64, Option<u32>)>;
const TONES_FILE: &str = "data/highest-tones.json";
static TONES: LazyLock<Mutex<Tones>> = LazyLock::new(|| {
    let saved = std::fs::read(TONES_FILE).ok();
    Mutex::new(
        saved
            .and_then(|json| serde_json::from_slice(&json).ok())
            .unwrap_or_default(),
    )
});

fn remembered_highest_tone(path: &Path) -> Option<u32> {
    let meta = std::fs::metadata(path).ok()?;
    let changed = meta.modified().ok()?.duration_since(UNIX_EPOCH).ok()?;
    let stamp = (meta.len(), changed.as_secs());
    let tones = || TONES.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(&(len, secs, found)) = tones().get(path) {
        if (len, secs) == stamp {
            return found;
        }
    }
    let found = highest_tone(path);
    tones().insert(path.to_path_buf(), (stamp.0, stamp.1, found));
    found
}

fn save_tones() {
    let json = {
        let mut tones = TONES.lock().unwrap_or_else(|e| e.into_inner());
        tones.retain(|path, _| path.exists());
        serde_json::to_vec(&*tones)
    };
    let saved = json
        .map_err(std::io::Error::from)
        .and_then(|json| std::fs::write(TONES_FILE, json));
    if let Err(e) = saved {
        tracing::warn!("Could not save the measured sounds: {e}");
    }
}

static SOUNDS: Measured<Option<Sound>> = Measured::new();
static ORIGINS: Measured<Origin> = Measured::new();

/// `None` when there is no file, or it can't be read.
pub fn measure(track: &Track) -> Option<Sound> {
    let path = track.file_path.as_deref()?;
    SOUNDS.get(path, || {
        Some(Sound {
            quality: track.audio_quality()?,
            highest_hz: remembered_highest_tone(path)?,
            efficiency: efficiency(path),
        })
    })?
}

static DIGESTS: Measured<Option<String>> = Measured::new();

/// Tells files with the very same audio, whatever their tags and cover. `None` when it
/// can't be read.
pub fn audio_digest(path: &Path) -> Option<String> {
    const NO_AUDIO: &str = "MD5=d41d8cd98f00b204e9800998ecf8427e";
    DIGESTS.get(path, || {
        let output = std::process::Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(path)
            .args(["-map", "0:a:0", "-c", "copy", "-f", "md5", "-"])
            .stdin(std::process::Stdio::null())
            .output()
            .ok()?;
        let digest = String::from_utf8(output.stdout).ok()?.trim().to_string();
        let read = output.status.success() && !digest.is_empty() && digest != NO_AUDIO;
        read.then_some(digest)
    })?
}

static BEST_PARTS: Measured<Option<f64>> = Measured::new();

/// Where the part of a song starts that tells best what it is, in seconds. `None` when
/// it can't be read.
pub fn best_part(path: &Path) -> Option<f64> {
    BEST_PARTS.get(path, || {
        const RATE: usize = 8000;
        let output = Command::new("ffmpeg")
            .args(["-nostdin", "-v", "error", "-i"])
            .arg(path)
            .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"])
            .output()
            .ok()?;
        let levels: Vec<f64> = output
            .stdout
            .chunks_exact(RATE / STEPS_PER_SEC * 2)
            .map(|step| {
                let power: f64 = step
                    .chunks_exact(2)
                    .map(|b| f64::from(i16::from_le_bytes([b[0], b[1]])).powi(2))
                    .sum();
                10.0 * (power / (step.len() / 2) as f64 + 1e-3).log10()
            })
            .collect();
        (!levels.is_empty()).then(|| loudest_part(&levels) as f64 / STEPS_PER_SEC as f64)
    })?
}

const STEPS_PER_SEC: usize = 2;

/// The step where the loudest half minute starts, leaning towards the middle: that is
/// where the chorus or the drop is, rather than a loud ending. Of 245 songs, this met the
/// clip Spotify plays of them in 71%.
fn loudest_part(levels: &[f64]) -> usize {
    const PART: usize = 30 * STEPS_PER_SEC;
    /// How far into a song its best part usually starts, and how much that counts.
    const USUAL: f64 = 0.4;
    const LEAN: f64 = 3.0;
    // Too short to skip anything.
    if levels.len() < 2 * PART {
        return 0;
    }
    let mut sum: f64 = levels[..PART].iter().sum();
    let mut parts = vec![sum / PART as f64];
    for i in PART..levels.len() {
        sum += levels[i] - levels[i - PART];
        parts.push(sum / PART as f64);
    }
    let count = parts.len() as f64;
    let mean = parts.iter().sum::<f64>() / count;
    let spread = (parts.iter().map(|p| (p - mean).powi(2)).sum::<f64>() / count).sqrt();
    let score = |(i, part): (usize, &f64)| {
        let place = i as f64 / levels.len() as f64;
        (part - mean) / (spread + 1e-9) - (place - USUAL).abs() * LEAN
    };
    let scores = parts.iter().enumerate().map(score);
    let best = scores.enumerate().max_by(|(_, a), (_, b)| a.total_cmp(b));
    best.map_or(0, |(i, _)| i)
}

/// Measures many files at once, for the calls that follow.
pub fn measure_all(tracks: &[&Track]) {
    let known = || TONES.lock().unwrap_or_else(|e| e.into_inner()).len();
    let before = known();
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while let Some(track) =
                    tracks.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed))
                {
                    measure(track);
                }
            });
        }
    });
    if known() != before {
        save_tones();
    }
}

/// The release its tags name, if any.
pub fn origin(track: &Track) -> Origin {
    track
        .file_path
        .as_deref()
        .and_then(|path| ORIGINS.get(path, || tagger::file::read_origin(path)))
        .unwrap_or_default()
}

fn length(track: &Track) -> Option<i32> {
    track
        .duration
        .or_else(|| Track::probe_audio_duration(track.file_path.as_deref()?))
}

pub fn fits(track: &Track, secs: i32) -> bool {
    length(track).is_none_or(|own| (own - secs).abs() <= SAME_LENGTH_SECS)
}

/// How long the song is meant to be: as long as the copy that came from Spotify, or
/// what a file's tags say Spotify has.
pub fn official_length(copies: &[&Track]) -> Option<i32> {
    let from_spotify = |t: &&&Track| {
        t.get_provider()
            .is_some_and(|p| p.platform == Platform::Spotify)
    };
    copies
        .iter()
        .find(from_spotify)
        .and_then(|t| length(t))
        .or_else(|| copies.iter().find_map(|t| origin(t).secs))
}

/// Whether `new` is the better file of the same song: the right version first, then
/// how it sounds.
pub fn is_better(existing: &Track, new: &Track) -> bool {
    let Some(new_sound) = measure(new) else {
        return false;
    };
    let Some(existing_sound) = measure(existing) else {
        return true;
    };
    if let Some(secs) = official_length(&[existing, new]) {
        let (old_fits, new_fits) = (fits(existing, secs), fits(new, secs));
        if old_fits != new_fits {
            return new_fits;
        }
    } else if let (Some(old), Some(new)) = (existing.duration, new.duration) {
        // Never a truncated file for a complete one, however good its format.
        if old > 0 && new > 0 && f64::from(new) < 0.9 * f64::from(old) {
            return false;
        }
    }
    new_sound.beats(&existing_sound)
}

/// How many of these bands, from low to high, have music in them. Levels are in dB
/// compared to the middle tones; up to 65 below them counts as heard.
fn heard(levels: &[f64]) -> usize {
    /// A conversion leaves even noise above the cut: at least this many bands of it,
    /// after a drop that music doesn't make.
    const NOISE_BANDS: usize = 6;
    const CUT_DB: f64 = 15.0;
    let top = levels.last().copied().unwrap_or(f64::MIN);
    let even = levels
        .iter()
        .rev()
        .take_while(|&&l| (l - top).abs() <= 3.0)
        .count();
    let start = levels.len() - even;
    if even >= NOISE_BANDS && start >= 3 && levels[start - 3] - top >= CUT_DB {
        return start;
    }
    levels.iter().rposition(|&l| l > -65.0).map_or(0, |i| i + 1)
}

/// The highest frequency that is still part of the music in most of the first minutes.
fn highest_tone(path: &Path) -> Option<u32> {
    const RATE: f32 = 44_100.0;
    const SIZE: usize = 4096;
    const STEP: usize = 500;
    /// About ten seconds, judged as one.
    const FRAMES: usize = 108;
    let output = Command::new("ffmpeg")
        .args(["-v", "error", "-t", "240", "-i"])
        .arg(path)
        .args(["-vn", "-ac", "1", "-ar", "44100", "-f", "f32le", "-"])
        .output()
        .ok()?;
    let samples: Vec<f32> = output
        .stdout
        .chunks_exact(4)
        .map(|b| f32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .collect();

    let fft = FftPlanner::new().plan_fft_forward(SIZE);
    let mut scratch = vec![Complex::default(); fft.get_inplace_scratch_len()];
    let mut frame = vec![Complex::default(); SIZE];
    let mut found: Vec<u32> = Vec::new();
    for part in samples.chunks(SIZE * FRAMES) {
        let mut power = vec![0f64; SIZE / 2];
        for chunk in part.chunks_exact(SIZE) {
            for (i, (slot, sample)) in frame.iter_mut().zip(chunk).enumerate() {
                let hann = 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / SIZE as f32).cos();
                *slot = Complex::new(sample * hann, 0.0);
            }
            fft.process_with_scratch(&mut frame, &mut scratch);
            for (sum, bin) in power.iter_mut().zip(&frame) {
                *sum += f64::from(bin.norm_sqr());
            }
        }
        // Averaged in decibels, so one stray tone doesn't count as sound up there.
        let level = |from: usize, to: usize| {
            let bin = |hz: usize| (hz as f32 / RATE * SIZE as f32) as usize;
            let bins = &power[bin(from)..bin(to).min(power.len())];
            bins.iter().map(|p| 10.0 * (p + 1e-12).log10()).sum::<f64>() / bins.len() as f64
        };
        let middle = level(1000, 4000);
        // Silence says nothing.
        if middle > -30.0 {
            let levels: Vec<f64> = (10_000..22_000)
                .step_by(STEP)
                .map(|hz| level(hz, hz + STEP) - middle)
                .collect();
            found.push((10_000 + heard(&levels) * STEP) as u32);
        }
    }
    found.sort_unstable();
    found.get(found.len() / 2).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sound(lossless: bool, converted: bool, kbps: u32, highest_hz: u32) -> Sound {
        Sound {
            quality: AudioQuality {
                lossless,
                bitrate_bps: kbps * 1000,
                converted,
            },
            highest_hz,
            efficiency: 100,
        }
    }

    #[test]
    fn noise_above_a_cut_is_not_music() {
        // Measured per 500 Hz from 10 kHz up.
        let mut cut = vec![-15.0, -16.0, -17.0, -18.0, -19.0, -20.0, -21.0, -22.0];
        cut.extend([-24.0, -26.0, -29.0, -33.0, -52.0]);
        cut.extend([-54.0; 11]);
        assert!((12..=13).contains(&heard(&cut)));
        // Music gets softer bit by bit, up to the end.
        let music: Vec<f64> = (0..24).map(|i| -15.0 - 1.7 * f64::from(i)).collect();
        assert_eq!(heard(&music), 24);
        // Nothing at all above the cut.
        let mut silent = vec![-20.0; 12];
        silent.extend([-95.0; 12]);
        assert_eq!(heard(&silent), 12);
    }

    #[test]
    fn the_best_part_is_the_loud_one_near_the_middle() {
        // Three minutes: quiet, a loud part from 1:00 to 1:30, and a loud ending.
        let mut levels = vec![40.0; 360];
        levels[120..180].fill(70.0);
        levels[300..].fill(70.0);
        assert_eq!(loudest_part(&levels), 120);
        // As loud all the way.
        assert_eq!(loudest_part(&[60.0; 360]), 144);
        assert_eq!(loudest_part(&[60.0; 100]), 0);
        assert_eq!(loudest_part(&[]), 0);
    }

    #[test]
    fn a_file_is_judged_by_its_sound_not_its_type() {
        let ogg = sound(false, false, 323, 22_000);
        let flac = sound(true, false, 900, 22_000);
        let from_video = sound(false, true, 1461, 17_000);
        assert!(flac.beats(&ogg) && !ogg.beats(&flac));
        assert!(ogg.beats(&from_video) && !from_video.beats(&ogg));
        // Both from YouTube, one of them saved as FLAC.
        let from_youtube = sound(false, false, 127, 16_000);
        let converted = sound(false, true, 1473, 16_500);
        assert!(!from_youtube.beats(&converted) && !converted.beats(&from_youtube));
        // Only the size differs: not worth replacing.
        assert!(!sound(false, false, 325, 22_000).beats(&ogg));
        // The same size, but Opus gets more out of it. Not twice as much, though.
        let aac = sound(false, false, 129, 16_500);
        let opus = Sound {
            efficiency: 125,
            ..sound(false, false, 130, 20_000)
        };
        assert!(opus.beats(&aac) && !aac.beats(&opus));
        assert!(sound(false, false, 258, 18_000).beats(&opus));
        // An old recording has no high tones in any copy.
        let dull = sound(true, false, 600, 15_000);
        assert!(dull.beats(&sound(false, false, 320, 15_500)));
        // Lossless by name only.
        assert!(ogg.beats(&sound(true, false, 900, 16_000)));
    }
}
