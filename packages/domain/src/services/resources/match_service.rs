//! Saved metadata matches for tracks waiting in Review.

use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
};

use diesel::SqliteConnection;
use sha2::{Digest, Sha256};
use shared::{
    models::{version_qualifiers_conflict, Track},
    types::SoundomeResult,
};
use tagger::enricher::{self, CandidateSearch, MatchCandidate};

use crate::{
    ports::repositories::{MatchCacheEntry, MatchCacheRepository, ReviewGroup, TrackRepository},
    services::{copies_service::CopiesService, download_service::stored_fingerprint},
};

pub struct MatchService {
    match_repo: Arc<dyn MatchCacheRepository>,
    track_repo: Arc<dyn TrackRepository>,
    copies_service: Arc<CopiesService>,
}

/// Search for a track by its audio. Finds nothing without a fingerprint or an
/// AcoustID key.
pub async fn search_by_sound(track: &Track) -> CandidateSearch {
    let fingerprint = enricher::recognizes_sound()
        .then(|| stored_fingerprint(track))
        .flatten();
    let duration = track
        .duration
        .or_else(|| Track::probe_audio_duration(track.file_path.as_deref()?));
    match (fingerprint, duration) {
        (Some(fingerprint), Some(duration)) => {
            enricher::get_candidates_by_sound(&fingerprint, duration, track).await
        }
        _ => CandidateSearch {
            candidates: Vec::new(),
            complete: true,
        },
    }
}

/// Search for a track by its audio and by its artist and title.
pub async fn search(track: &Track) -> CandidateSearch {
    let by_sound = search_by_sound(track).await;
    let by_name = enricher::get_candidates_for_track(track).await;

    let mut candidates = by_sound.candidates;
    let by_name = CandidateSearch {
        candidates: plausible(track, by_name.candidates),
        ..by_name
    };
    let recording =
        |c: &MatchCandidate| c.track.get_metadata().and_then(|r| r.external_url.clone());
    let heard = candidates.first().and_then(recording);
    candidates.extend(
        by_name
            .candidates
            .into_iter()
            .filter(|c| heard.is_none() || recording(c) != heard),
    );
    candidates.sort_by(|a, b| b.score.total_cmp(&a.score));
    CandidateSearch {
        candidates,
        complete: by_sound.complete && by_name.complete,
    }
}

/// Least score for a match to be offered for approval together with others.
const SURE_SCORE: f64 = 0.9;
const SURE_DURATION_DIFF_SECS: i32 = 8;

/// Words in a title that say nothing about which recording it is.
pub(crate) const NOISE: &[&str] = &[
    "a",
    "and",
    "audio",
    "by",
    "dl",
    "download",
    "feat",
    "featuring",
    "free",
    "ft",
    "full",
    "hd",
    "hq",
    "lyric",
    "lyrics",
    "mix",
    "music",
    "mv",
    "official",
    "original",
    "out",
    "now",
    "premiere",
    "prod",
    "produced",
    "song",
    "the",
    "video",
    "visualizer",
    "with",
];
/// Bracketed text with one of these is about the upload or a credit, all of it.
pub(crate) const UPLOAD_NOTES: &[&str] = &[
    "download",
    "exclusive",
    "free",
    "lyric",
    "lyrics",
    "official",
    "premiere",
    "prod",
    "video",
];

pub(crate) fn words(text: &str) -> HashSet<String> {
    text.split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_lowercase)
        .collect()
}

/// Unless it also names another version, as in "bootleg, free download".
pub(crate) const VERSIONS: &[&str] = &[
    "bootleg", "cover", "edit", "flip", "live", "mashup", "remix", "rework", "slowed", "sped",
    "version", "vip",
];

/// Whether the title mentions something neither the match nor the uploader explains,
/// like "flip", "slowed", or a second song.
fn says_more(track: &Track, found: &Track) -> bool {
    let mut explained = words(&found.title);
    for artist in track.artists.iter().chain(&found.artists) {
        explained.extend(words(&artist.name));
    }
    // Pieces between brackets, so each note is judged on its own.
    track
        .title
        .split(['(', ')', '[', ']'])
        .enumerate()
        .any(|(i, piece)| {
            let piece = words(piece);
            let has = |any: &[&str]| any.iter().any(|w| piece.contains(*w));
            let is_note = i > 0 && has(UPLOAD_NOTES) && !has(VERSIONS);
            !is_note
                && piece
                    .iter()
                    .any(|w| !explained.contains(w) && !NOISE.contains(&w.as_str()))
        })
}

/// Words that make it another recording. "Version" is not one: "single version" and
/// the like name the release.
pub(crate) fn is_other_version(track: &Track, found: &Track) -> bool {
    const MORE: &[&str] = &["acapella", "demo", "instrumental"];
    let explained = words(&found.title);
    version_qualifiers_conflict(&track.title, &found.title)
        || words(&track.title).iter().any(|w| {
            w != "version"
                && (VERSIONS.contains(&w.as_str()) || MORE.contains(&w.as_str()))
                && !explained.contains(w)
        })
}

/// Leaves out matches by name that are of another song or version: their title says more
/// than that of the track, like "Song (Someone Remix)" for "Song", or the other way around.
fn plausible(track: &Track, mut candidates: Vec<MatchCandidate>) -> Vec<MatchCandidate> {
    candidates.retain(|c| {
        // Found by sound, whatever they are called.
        if matches!(c.provider.as_str(), "acoustid" | "spotify") {
            return true;
        }
        let mut found = c.track.clone();
        found.title = without_guests(&found.title);
        // Part of the name there, though it says nothing in the title of an upload.
        let has_song = |t: &Track| words(&t.title).contains("song");
        !says_more(&found, track)
            && !(has_song(&found) && !has_song(track))
            && !is_other_version(track, &c.track)
    });
    candidates
}

/// A title without "feat. someone", as long as nothing comes after it.
fn without_guests(title: &str) -> String {
    let words: Vec<&str> = title.split_whitespace().collect();
    let guests = words.iter().position(|w| {
        let w = w.to_lowercase();
        let w = w.trim_start_matches(['(', '[']);
        ["feat", "featuring", "ft"].contains(&w) || w.starts_with("feat.") || w.starts_with("ft.")
    });
    match guests {
        // The rest is only names when a bracket doesn't open again.
        Some(at) if !words[at + 1..].iter().any(|w| w.starts_with(['(', '['])) => {
            words[..at].join(" ")
        }
        _ => title.to_string(),
    }
}

fn same_length(ours: Option<i32>, theirs: Option<i32>) -> bool {
    match (ours, theirs) {
        (Some(ours), Some(theirs)) => (ours - theirs).abs() <= SURE_DURATION_DIFF_SECS,
        _ => true,
    }
}

/// Whether a track found elsewhere is without doubt the same song: nothing in either title
/// but the same words, an artist in common, and the same length.
pub fn is_same_song(track: &Track, found: &Track) -> bool {
    const NOISE: &[&str] = &[
        "feat",
        "ft",
        "featuring",
        "with",
        "prod",
        "free",
        "download",
        "dl",
        "official",
        "audio",
        "out",
        "now",
        "original",
        "mix",
    ];
    let artists =
        |t: &Track| -> HashSet<String> { t.artists.iter().flat_map(|a| words(&a.name)).collect() };
    let (ours, theirs) = (artists(track), artists(found));
    let title = |t: &Track| -> HashSet<String> {
        words(&t.title)
            .into_iter()
            .filter(|w| !NOISE.contains(&w.as_str()) && !ours.contains(w) && !theirs.contains(w))
            .collect()
    };
    let (our_title, their_title) = (title(track), title(found));
    // Uploaded by a label or a fan, with the artist in the title.
    let all_ours = words(&track.title);
    let credited = found.artists.iter().any(|artist| {
        let name = words(&artist.name);
        !name.is_empty() && name.iter().all(|w| all_ours.contains(w))
    });
    // A title that is only names says too little.
    !our_title.is_empty()
        && our_title == their_title
        && (!ours.is_disjoint(&theirs) || credited)
        && !is_other_version(track, found)
        && matches!((track.duration, found.duration), (Some(a), Some(b)) if (a - b).abs() <= 3)
}

/// Which matches to approve together.
#[derive(Clone, Copy)]
pub enum Certain {
    /// Those hardly anyone would turn down, offered as one question.
    Sure,
    /// Those at least this certain (0 to 1), as the user chose to approve unasked.
    From(f64),
}

/// The match of a track, if it is certain enough to approve without a closer look.
fn certain_match(
    track: &Track,
    candidates: Vec<MatchCandidate>,
    certain: Certain,
) -> Option<MatchCandidate> {
    let best = candidates.into_iter().next()?;
    let found = &best.track;
    let ok = match certain {
        Certain::Sure => {
            best.provider == "acoustid"
                && best.score >= SURE_SCORE
                && same_length(track.duration, found.duration)
                && !version_qualifiers_conflict(&track.title, &found.title)
                && !says_more(track, found)
        }
        Certain::From(from) => {
            best.score >= from
                && !is_other_version(track, found)
                && same_length(
                    track
                        .duration
                        .or_else(|| Track::probe_audio_duration(track.file_path.as_deref()?)),
                    found.duration,
                )
        }
    };
    ok.then_some(best)
}

fn recording_url(track: &Track) -> Option<String> {
    track.get_metadata()?.external_url
}

/// Fingerprint of everything a lookup's result depends on: what is searched for
/// and scored against, and where.
fn lookup_key(track: &Track) -> SoundomeResult<String> {
    // Queries don't guarantee an order.
    let mut artists: Vec<&str> = track.artists.iter().map(|a| a.name.as_str()).collect();
    artists.sort_unstable();
    let inputs = serde_json::to_vec(&(
        &track.title,
        artists,
        track.album.as_ref().map(|a| &a.title),
        &track.date,
        track.duration,
        track.track_number,
        enricher::provider_names(),
        enricher::recognizes_sound(),
    ))?;
    Ok(format!("{:x}", Sha256::digest(inputs)))
}

impl MatchService {
    pub fn new(
        match_repo: Arc<dyn MatchCacheRepository>,
        track_repo: Arc<dyn TrackRepository>,
        copies_service: Arc<CopiesService>,
    ) -> Self {
        Self {
            match_repo,
            track_repo,
            copies_service,
        }
    }

    /// Saved matches by track id. Tracks never looked up, or changed since, are absent.
    pub fn saved(
        &self,
        conn: &mut SqliteConnection,
        tracks: &[Track],
    ) -> SoundomeResult<HashMap<i32, Vec<MatchCandidate>>> {
        let mut keys = HashMap::with_capacity(tracks.len());
        for track in tracks {
            if let Some(id) = track.id {
                keys.insert(id, lookup_key(track)?);
            }
        }
        let ids: Vec<i32> = keys.keys().copied().collect();
        Ok(self
            .match_repo
            .get(conn, &ids)?
            .into_iter()
            .filter(|entry| keys.get(&entry.track_id) == Some(&entry.lookup_key))
            .filter_map(|entry| {
                // Written by a version with other fields: look it up again.
                let candidates = serde_json::from_str(&entry.candidates).ok()?;
                let track = tracks.iter().find(|t| t.id == Some(entry.track_id))?;
                Some((entry.track_id, plausible(track, candidates)))
            })
            .collect())
    }

    pub fn save(
        &self,
        conn: &mut SqliteConnection,
        track: &Track,
        candidates: &[MatchCandidate],
    ) -> SoundomeResult<()> {
        let Some(track_id) = track.id else {
            return Ok(());
        };
        self.match_repo.save(
            conn,
            &MatchCacheEntry {
                track_id,
                lookup_key: lookup_key(track)?,
                candidates: serde_json::to_string(candidates)?,
            },
        )
    }

    /// Drop saved matches, so the tracks are looked up again.
    pub fn forget(&self, conn: &mut SqliteConnection, track_ids: &[i32]) -> SoundomeResult<()> {
        self.match_repo.delete(conn, track_ids)
    }

    /// Drop matches of tracks no longer waiting in Review.
    pub fn forget_resolved(&self, conn: &mut SqliteConnection) -> SoundomeResult<usize> {
        self.match_repo.delete_resolved(conn)
    }

    /// A lookup found matches for a track that had none.
    pub fn promote(&self, conn: &mut SqliteConnection, track_id: i32) -> SoundomeResult<()> {
        self.track_repo.promote_to_possible_match(conn, track_id)
    }

    /// Number of tracks filed as "no match" that are still to be checked by sound.
    pub fn count_unchecked(&self, conn: &mut SqliteConnection) -> SoundomeResult<i64> {
        if !enricher::recognizes_sound() {
            return Ok(0);
        }
        self.match_repo.count_unchecked_no_match(conn)
    }

    pub fn auto_approve_from(&self, conn: &mut SqliteConnection) -> SoundomeResult<Option<f64>> {
        self.match_repo.auto_approve_from(conn)
    }

    pub fn set_auto_approve_from(
        &self,
        conn: &mut SqliteConnection,
        from: Option<f64>,
    ) -> SoundomeResult<()> {
        self.match_repo.set_auto_approve_from(conn, from)
    }

    /// Tracks with a match certain enough to approve many at once. Leaves out those
    /// whose recording is in the library already or matched another track before, and
    /// those with a copy the user has yet to choose from.
    pub fn certain_matches(
        &self,
        conn: &mut SqliteConnection,
        certain: Certain,
    ) -> SoundomeResult<Vec<(Track, MatchCandidate)>> {
        let mut tracks = self
            .track_repo
            .get_pending_page(conn, ReviewGroup::Possible, None, None, i64::MAX)?
            .items;
        tracks.retain(|t| t.validation_reason.as_deref() == Some(ReviewGroup::PARTIAL_MATCH));
        let mut saved = self.saved(conn, &tracks)?;
        let mut seen = HashSet::new();
        let mut sure = Vec::new();
        for track in tracks {
            let Some(found) = track
                .id
                .and_then(|id| saved.remove(&id))
                .and_then(|candidates| certain_match(&track, candidates, certain))
            else {
                continue;
            };
            if let Some(url) = recording_url(&found.track) {
                if self.in_library(conn, &url) || !seen.insert(url) {
                    continue;
                }
            }
            sure.push((track, found));
        }
        if !sure.is_empty() {
            let undecided = self.copies_service.undecided(conn)?;
            sure.retain(|(track, _)| track.id.is_none_or(|id| !undecided.contains(&id)));
        }
        Ok(sure)
    }

    /// Those of these tracks that have a file, were looked up everywhere, and have no copy
    /// the user has yet to choose from.
    pub fn looked_up(
        &self,
        conn: &mut SqliteConnection,
        among: &HashSet<i32>,
    ) -> SoundomeResult<Vec<Track>> {
        let mut tracks = self.worth_a_lookup(conn, ReviewGroup::NoMatch)?;
        tracks.extend(self.worth_a_lookup(conn, ReviewGroup::Possible)?);
        tracks.retain(|t| {
            t.id.is_some_and(|id| among.contains(&id))
                && t.file_path.as_ref().is_some_and(|p| p.exists())
        });
        let saved = self.saved(conn, &tracks)?;
        tracks.retain(|t| t.id.is_some_and(|id| saved.contains_key(&id)));
        // Blocked at first, but there is a file by now: nothing is left to look up.
        let blocked = self
            .track_repo
            .get_pending_page(conn, ReviewGroup::Blocked, None, None, i64::MAX)?
            .items;
        tracks.extend(blocked.into_iter().filter(|t| {
            t.id.is_some_and(|id| among.contains(&id))
                && t.file_path.as_ref().is_some_and(|p| p.exists())
        }));
        if !tracks.is_empty() {
            let undecided = self.copies_service.undecided(conn)?;
            tracks.retain(|t| t.id.is_none_or(|id| !undecided.contains(&id)));
        }
        Ok(tracks)
    }

    /// The next of these tracks that its source blocks and that wasn't looked for on
    /// Spotify yet.
    pub fn next_blocked(
        &self,
        conn: &mut SqliteConnection,
        among: &HashSet<i32>,
    ) -> SoundomeResult<Option<Track>> {
        let mut tracks = self
            .track_repo
            .get_pending_page(conn, ReviewGroup::Blocked, None, None, i64::MAX)?
            .items;
        tracks.retain(|t| t.file_path.is_none() && t.id.is_some_and(|id| among.contains(&id)));
        Ok(self.without_saved(conn, tracks)?.into_iter().next())
    }

    /// The match `certain_matches` offered for this track, unless the track was dealt
    /// with or the recording added since.
    pub fn certain_match_of(
        &self,
        conn: &mut SqliteConnection,
        track_id: i32,
        certain: Certain,
    ) -> SoundomeResult<Option<MatchCandidate>> {
        let Ok(track) = self.track_repo.get_by_id(conn, track_id) else {
            return Ok(None);
        };
        if !track.needs_validation {
            return Ok(None);
        }
        let candidates = self
            .saved(conn, std::slice::from_ref(&track))?
            .remove(&track_id)
            .unwrap_or_default();
        let found = certain_match(&track, candidates, certain);
        Ok(
            found
                .filter(|m| recording_url(&m.track).is_none_or(|url| !self.in_library(conn, &url))),
        )
    }

    fn in_library(&self, conn: &mut SqliteConnection, recording_url: &str) -> bool {
        self.track_repo
            .get_by_url(conn, recording_url)
            .is_ok_and(|t| !t.needs_validation)
    }

    /// How many tracks waiting in Review were looked up, and how many there are.
    pub fn progress(&self, conn: &mut SqliteConnection) -> SoundomeResult<(usize, usize)> {
        let (mut left, mut total) = (0, 0);
        let mut groups = vec![ReviewGroup::Possible];
        if enricher::recognizes_sound() {
            groups.push(ReviewGroup::NoMatch);
        }
        for group in groups {
            let tracks = self.worth_a_lookup(conn, group)?;
            total += tracks.len();
            left += self.without_saved(conn, tracks)?.len();
        }
        Ok((total - left, total))
    }

    /// Tracks of a group with no saved result, among those a lookup is useful for.
    pub fn unsaved(
        &self,
        conn: &mut SqliteConnection,
        group: ReviewGroup,
    ) -> SoundomeResult<Vec<Track>> {
        let tracks = self.worth_a_lookup(conn, group)?;
        self.without_saved(conn, tracks)
    }

    fn worth_a_lookup(
        &self,
        conn: &mut SqliteConnection,
        group: ReviewGroup,
    ) -> SoundomeResult<Vec<Track>> {
        let mut tracks = self
            .track_repo
            .get_pending_page(conn, group, None, None, i64::MAX)?
            .items;
        tracks.retain(|t| {
            matches!(
                t.validation_reason.as_deref(),
                Some(ReviewGroup::PARTIAL_MATCH | ReviewGroup::NO_MATCH)
            )
        });
        Ok(tracks)
    }

    fn without_saved(
        &self,
        conn: &mut SqliteConnection,
        mut tracks: Vec<Track>,
    ) -> SoundomeResult<Vec<Track>> {
        let saved = self.saved(conn, &tracks)?;
        tracks.retain(|t| t.id.is_some_and(|id| !saved.contains_key(&id)));
        Ok(tracks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(artist: &str, title: &str) -> Track {
        Track {
            id: None,
            needs_validation: true,
            validation_reason: None,
            soundome_id: None,
            title: title.to_string(),
            artists: vec![shared::models::Artist {
                id: None,
                name: artist.to_string(),
                icon: None,
                references: vec![],
            }],
            album: None,
            date: None,
            genre: None,
            cover: None,
            duration: None,
            track_number: None,
            disc_number: None,
            label: None,
            file_path: None,
            references: vec![],
        }
    }

    #[test]
    fn only_titles_the_match_explains_are_sure() {
        let sure = [
            ("Trap Nation", "DISKORD - Want U", "Diskord", "Want U"),
            (
                "Freshney",
                "In Pieces [Bassrush Premiere]",
                "Freshney",
                "In Pieces",
            ),
            (
                "UKF",
                "Fade Black - Sane (ft. Leo Law) (Buunshin Remix)",
                "Fade Black, Leo Law",
                "Sane (Buunshin remix)",
            ),
            (
                "XXXTENTACION",
                "Red Light! (Prod. RONNY J!)",
                "XXXTENTACION",
                "Red Light!",
            ),
        ];
        for (uploader, title, artist, found) in sure {
            assert!(
                !says_more(&track(uploader, title), &track(artist, found)),
                "{title}"
            );
        }
        let unsure = [
            (
                "VISION",
                "Sickmode - Go Stupid (GOOFY RAWTRAP EDIT)",
                "Sickmode",
                "Go Stupid",
            ),
            ("OUTSET", "UP x SWING KING", "Cesco, Hamdi", "Swing King"),
            (
                "SCAARZ",
                "Hellberg - The Girl (SCAARZ Flip)",
                "Hellberg",
                "The Girl",
            ),
        ];
        for (uploader, title, artist, found) in unsure {
            assert!(
                says_more(&track(uploader, title), &track(artist, found)),
                "{title}"
            );
        }
    }

    #[test]
    fn only_the_very_same_song_is_without_doubt() {
        let song = |artist: &str, title: &str, secs: i32| {
            let mut song = track(artist, title);
            song.duration = Some(secs);
            song
        };
        let ours = song("Sammy Virji", "Nostalgia (feat. Issey Cross)", 211);
        let mut both = song("Sammy Virji", "Nostalgia", 210);
        both.artists.extend(track("Issey Cross", "").artists);
        assert!(is_same_song(&ours, &both));
        let by_label = song("Modus", "Secula - Silhouettes", 200);
        assert!(is_same_song(&by_label, &song("Secula", "Silhouettes", 200)));
        for other in [
            song("Sammy Virji", "Nostalgia (Slowed)", 211),
            song("Sammy Virji", "Nostalgia VIP", 211),
            song("Sammy Virji", "Nostalgia", 260),
            song("Somebody Else", "Nostalgia", 211),
        ] {
            assert!(!is_same_song(&ours, &other), "{}", other.display());
        }
    }

    #[test]
    fn a_match_that_says_more_is_another_song() {
        let fits = |ours: &str, theirs: &str| {
            let match_ = MatchCandidate {
                track: track("NRG", theirs),
                score: 0.8,
                provider: "bandcamp".to_string(),
            };
            !plausible(&track("NRG", ours), vec![match_]).is_empty()
        };
        assert!(!fits(
            "I Need Your Lovin",
            "I Need Your Lovin (Old Boots 'Gotta Learn' Revibe)"
        ));
        assert!(!fits("Redemption", "Redemption Song"));
        assert!(!fits("Life Is A Highway", "Life Is a Highway (karaoke)"));
        assert!(!fits(
            "People of Eve (Nvctve Remix)",
            "People of Eve (Tom Finster remix)"
        ));
        assert!(!fits("Fallaway (Khaos Flip)", "Fallaway"));
        assert!(!fits("Song", "Song (feat. Someone) [Other Remix]"));
        assert!(fits(
            "Give Up The Goods (Just Step)",
            "Give Up The Goods (Just Step) ft.Noyd"
        ));
        assert!(fits("Hall Of Fame", "Hall of Fame (feat. Nika)"));
        assert!(fits("Wings (Nu:Logic Remix)", "Wings (Nu:Logic remix)"));
        assert!(fits("NRG - Song (Official Video)", "Song"));
    }
}
