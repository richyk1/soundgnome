use std::path::{Path, PathBuf};

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct Config {
    #[serde(default)]
    pub general: GeneralConfig,
    #[serde(default)]
    pub logs: LogsConfig,
    #[serde(default)]
    pub database: DatabaseConfig,
    #[serde(default)]
    pub providers: ProvidersConfig,
    #[serde(default)]
    pub ai: AiConfig,
    pub proxy: Option<ProxyConfig>,
    #[serde(default)]
    pub tagger: TaggerConfig,
    #[serde(default)]
    pub server: ServerConfig,
    #[serde(default)]
    pub playlists: PlaylistsConfig,
    #[serde(default)]
    pub downloader: DownloaderConfig,
}

impl Config {
    /// Where the SoundCloud `oauth_token` cookie submitted through the UI is
    /// stored. Kept next to the database so it survives restarts and lands on
    /// the same mounted volume in Docker.
    pub fn soundcloud_cookies_path(&self) -> PathBuf {
        Path::new(&self.database.url)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("soundcloud_cookies.txt")
    }

    /// Where the YouTube Music login is stored. Kept beside
    /// the other stored credentials.
    pub fn youtube_music_session_path(&self) -> PathBuf {
        Path::new(&self.database.url)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("youtube_music_session.json")
    }

    /// The file to hand yt-dlp via `--cookies` for YouTube downloads, if any.
    ///
    /// Uses `downloader.youtube_cookies_file` when set, falling back to the
    /// shared `downloader.cookies_file`. Never falls back to SoundCloud's
    /// `soundcloud_cookies.txt`.
    pub fn resolved_youtube_cookies_file(&self) -> Option<PathBuf> {
        self.downloader
            .youtube_cookies_file
            .as_deref()
            .or(self.downloader.cookies_file.as_deref())
            .map(PathBuf::from)
    }

    /// The file to hand yt-dlp via `--cookies` for SoundCloud downloads, if any.
    ///
    /// Precedence: `downloader.soundcloud_cookies_file` ->
    /// `downloader.cookies_file` -> UI-stored `soundcloud_cookies.txt`.
    pub fn resolved_soundcloud_cookies_file(&self) -> Option<PathBuf> {
        if let Some(explicit) = self
            .downloader
            .soundcloud_cookies_file
            .as_deref()
            .or(self.downloader.cookies_file.as_deref())
        {
            return Some(PathBuf::from(explicit));
        }
        let stored = self.soundcloud_cookies_path();
        stored.is_file().then_some(stored)
    }

    /// Where Spotify app credentials submitted through the UI are stored.
    /// Kept beside the SoundCloud session for the same reasons.
    pub fn spotify_credentials_path(&self) -> PathBuf {
        Path::new(&self.database.url)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("spotify_credentials.json")
    }

    /// Directory holding librespot's reusable Spotify credentials blob
    /// (`credentials.json`). Kept beside the database for the same reasons as
    /// the other stored credentials: it survives restarts and lands on the same
    /// mounted volume in Docker.
    pub fn librespot_cache_dir(&self) -> PathBuf {
        Path::new(&self.database.url)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("spotify_librespot")
    }

    /// Where Last.fm API credentials (key + shared secret) submitted through the
    /// UI are stored. Kept beside the other stored credentials.
    pub fn lastfm_credentials_path(&self) -> PathBuf {
        Path::new(&self.database.url)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("lastfm_credentials.json")
    }

    /// Where the AI connection set up through the UI is stored, API key included.
    pub fn ai_settings_path(&self) -> PathBuf {
        Path::new(&self.database.url)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("ai_settings.json")
    }

    /// Where the connected Last.fm user session (session key + username) is
    /// stored. The session key does not expire, so this persists the login.
    pub fn lastfm_session_path(&self) -> PathBuf {
        Path::new(&self.database.url)
            .parent()
            .unwrap_or_else(|| Path::new("."))
            .join("lastfm_session.json")
    }
}

// ===============================================================================
// General
// ===============================================================================

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct GeneralConfig {
    #[serde(default = "GeneralConfig::default_base_library_dir")]
    pub base_library_dir: String,
    #[serde(default = "GeneralConfig::default_temp_download_dir")]
    pub temp_download_dir: String,
    /// Directory watched for local audio files to ingest.
    /// Files submitted via `POST /api/library/ingest` without an explicit path
    /// are resolved relative to this directory.
    /// Defaults to `./ingest`.
    /// ENV: SOUNDOME__GENERAL__INGEST_DIR
    #[serde(default = "GeneralConfig::default_ingest_dir")]
    pub ingest_dir: String,

    /// Max parallel workers preparing files (tag-read + hash + fingerprint) during
    /// batch ingest. 0 = auto (CPU count, clamped). The DB commit stays serial.
    /// ENV: SOUNDOME__GENERAL__INGEST_CONCURRENCY
    #[serde(default = "GeneralConfig::default_ingest_concurrency")]
    pub ingest_concurrency: usize,
}

impl Default for GeneralConfig {
    fn default() -> Self {
        Self {
            base_library_dir: Self::default_base_library_dir(),
            temp_download_dir: Self::default_temp_download_dir(),
            ingest_dir: Self::default_ingest_dir(),
            ingest_concurrency: Self::default_ingest_concurrency(),
        }
    }
}

impl GeneralConfig {
    fn default_base_library_dir() -> String {
        "./library".to_string()
    }
    fn default_temp_download_dir() -> String {
        "./temp".to_string()
    }
    fn default_ingest_dir() -> String {
        "./ingest".to_string()
    }
    fn default_ingest_concurrency() -> usize {
        0
    }
}

// ===============================================================================
// Logs
// ===============================================================================

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct LogsConfig {
    #[serde(default = "LogsConfig::default_level")]
    pub level: String,
    #[serde(default)]
    pub enable_reqwest_logging: bool,
}

impl Default for LogsConfig {
    fn default() -> Self {
        Self {
            level: Self::default_level(),
            enable_reqwest_logging: false,
        }
    }
}

impl LogsConfig {
    fn default_level() -> String {
        "info".to_string()
    }
}

// ===============================================================================
// Database
// ===============================================================================

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct DatabaseConfig {
    #[serde(default = "DatabaseConfig::default_url")]
    pub url: String,
    pub pool_size: Option<u32>,
}

impl Default for DatabaseConfig {
    fn default() -> Self {
        Self {
            url: Self::default_url(),
            pool_size: None,
        }
    }
}

impl DatabaseConfig {
    fn default_url() -> String {
        "./data/soundome.db".to_string()
    }
}

// ===============================================================================
// Providers
// ===============================================================================

#[derive(Debug, Clone, Deserialize, Default)]
#[allow(unused)]
pub struct ProvidersConfig {
    pub spotify: Option<SpotifyConfig>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct SpotifyConfig {
    pub client_id: String,
    pub client_secret: String,
}

// ===============================================================================
// AI
// ===============================================================================

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct AiConfig {
    #[serde(default)]
    pub enabled: bool,
    /// Ordered list of AI provider names to try. The first available provider is used;
    /// if it fails, the next one is attempted. Supported values: "ollama", "openrouter".
    #[serde(default = "AiConfig::default_provider_order")]
    pub provider_order: Vec<String>,
    pub openrouter: Option<OpenRouterConfig>,
    pub ollama: Option<OllamaConfig>,
    /// Maximum number of tracks sent to the AI in a single metadata cleanup request.
    /// Keeping this small helps the model maintain track boundaries and avoids
    /// "leaking" artist names across unrelated tracks in the same batch.
    /// ENV: SOUNDOME__AI__CLEANUP_BATCH_SIZE
    #[serde(default = "AiConfig::default_cleanup_batch_size")]
    pub cleanup_batch_size: usize,
}

impl Default for AiConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            provider_order: Self::default_provider_order(),
            openrouter: None,
            ollama: None,
            cleanup_batch_size: Self::default_cleanup_batch_size(),
        }
    }
}

impl AiConfig {
    fn default_provider_order() -> Vec<String> {
        vec!["openrouter".to_string()]
    }

    fn default_cleanup_batch_size() -> usize {
        10
    }
}

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct OpenRouterConfig {
    pub api_key: String,
    pub model: Option<String>,
    pub provider: Option<String>,
    pub base_url: Option<String>,
    pub timeout: Option<u64>,
}

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct OllamaConfig {
    /// Base URL of the Ollama instance, e.g. "http://192.168.1.10". Default: "http://localhost".
    pub host: Option<String>,
    /// Port of the Ollama instance. Default: 11434.
    pub port: Option<u16>,
    /// Model identifier, e.g. "llama3.2" or "qwen2.5:7b".
    pub model: Option<String>,
    /// HTTP request timeout in seconds.
    pub timeout: Option<u64>,
}

// ===============================================================================
// Tagger
// ===============================================================================

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct TaggerConfig {
    /// List of enabled metadata provider names, in priority order.
    /// Supported values: "musicbrainz", "bandcamp", "spotify"
    #[serde(default = "TaggerConfig::default_providers")]
    pub metadata_providers: Vec<String>,

    /// Provider order used specifically for local-file ingest.
    /// Defaults to `["spotify", "musicbrainz", "bandcamp"]` so that Spotify's
    /// richer metadata (cover art, ISRC, track_number) takes priority over
    /// MusicBrainz when ingesting files from disk.
    /// ENV: SOUNDOME__TAGGER__INGEST_METADATA_PROVIDERS
    #[serde(default = "TaggerConfig::default_ingest_providers")]
    pub ingest_metadata_providers: Vec<String>,

    /// Optional AcoustID API key (application key) used as an acoustic-fingerprint
    /// fallback when text-based metadata enrichment cannot find an exact match.
    /// ENV: SOUNDOME__TAGGER__ACOUSTID_API_KEY
    #[serde(default)]
    pub acoustid_api_key: Option<String>,
}

impl Default for TaggerConfig {
    fn default() -> Self {
        Self {
            metadata_providers: Self::default_providers(),
            ingest_metadata_providers: Self::default_ingest_providers(),
            acoustid_api_key: None,
        }
    }
}

impl TaggerConfig {
    fn default_providers() -> Vec<String> {
        vec![
            "musicbrainz".to_string(),
            "bandcamp".to_string(),
            "spotify".to_string(),
        ]
    }

    fn default_ingest_providers() -> Vec<String> {
        vec![
            "spotify".to_string(),
            "musicbrainz".to_string(),
            "bandcamp".to_string(),
        ]
    }
}

// ===============================================================================
// Proxy
// ===============================================================================

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct ProxyConfig {
    pub enabled: bool,
    pub urls: Vec<String>, // List of proxy URLs with embedded credentials if needed
    pub strategy: Option<ProxyStrategy>, // Proxy rotation strategy
    pub no_proxy: Option<Vec<String>>, // List of domains to exclude from proxy
}

#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub enum ProxyStrategy {
    #[serde(rename = "round_robin")]
    RoundRobin,
    #[serde(rename = "random")]
    Random,
    #[serde(rename = "sticky_per_hour")]
    StickyPerHour,
    #[serde(rename = "first_available")]
    FirstAvailable,
}

// ===============================================================================
// Server
// ===============================================================================

/// Optional server binding overrides. When omitted, Rocket.toml values apply.
#[derive(Debug, Clone, Deserialize, Default)]
#[allow(unused)]
pub struct ServerConfig {
    /// IP address or hostname to bind. E.g. "0.0.0.0" or "127.0.0.1".
    /// ENV: SOUNDOME__SERVER__HOST
    pub host: Option<String>,
    /// TCP port to listen on.
    /// ENV: SOUNDOME__SERVER__PORT
    pub port: Option<u16>,
}

// ===============================================================================
// Playlists
// ===============================================================================

/// Configuration for playlist-related features.
#[derive(Debug, Clone, Deserialize, Default)]
#[allow(unused)]
pub struct PlaylistsConfig {
    /// Output root where `.m3u8` playlist files are grouped by platform and owner.
    /// May be relative (to the working directory) or absolute.
    /// Defaults to `{base_library_dir}/.playlists/` when absent.
    pub m3u8_dir: Option<String>,
}

// ===============================================================================
// Downloader
// ===============================================================================

/// Configuration for downloader tools and audio quality/format options.
#[derive(Debug, Clone, Deserialize)]
#[allow(unused)]
pub struct DownloaderConfig {
    #[serde(default)]
    pub ytdlp: YtDlpConfig,

    /// Output audio format. `"best"` (default) keeps the best *taggable* source
    /// audio without re-encoding.
    /// ENV: SOUNDOME__DOWNLOADER__AUDIO_FORMAT
    #[serde(default = "DownloaderConfig::default_audio_format")]
    pub audio_format: String,

    /// yt-dlp `--audio-quality` value (`"0"` = best VBR ... `"9"` = worst).
    /// Only applied when `audio_format` forces a transcode.
    /// ENV: SOUNDOME__DOWNLOADER__AUDIO_QUALITY
    #[serde(default = "DownloaderConfig::default_audio_quality")]
    pub audio_quality: String,

    /// Prefer a SoundCloud uploader's downloadable original file (often FLAC)
    /// over the streamed transcodes.
    /// ENV: SOUNDOME__DOWNLOADER__PREFER_ORIGINAL
    #[serde(default = "DownloaderConfig::default_prefer_original")]
    pub prefer_original: bool,

    /// Re-download a track already in the library when the source can supply
    /// better audio.
    /// ENV: SOUNDOME__DOWNLOADER__UPGRADE_EXISTING
    #[serde(default = "DownloaderConfig::default_upgrade_existing")]
    pub upgrade_existing: bool,

    /// Look for the artist's own free download of SoundCloud tracks on Hypeddit, and use
    /// it when it sounds better. Other versions of a track are offered in Data quality. Follows and reposts that a page asks for
    /// are skipped, also when the artist didn't make them optional.
    /// ENV: SOUNDOME__DOWNLOADER__FREE_VERSIONS
    #[serde(default)]
    pub free_versions: bool,

    /// How much better a lossy source must be before it replaces a lossy file,
    /// as a ratio of the stored bitrate. Lossless always wins regardless.
    /// ENV: SOUNDOME__DOWNLOADER__UPGRADE_BITRATE_MARGIN
    #[serde(default = "DownloaderConfig::default_upgrade_bitrate_margin")]
    pub upgrade_bitrate_margin: f32,

    /// Try direct Spotify audio download via librespot before falling back to
    /// YouTube / YT Music. Set to `false` to use the connected Spotify session
    /// for metadata/playlists only and download audio straight from YouTube
    /// (useful for accounts affected by `librespot#1649` audio-key refusals).
    /// Defaults to `true`.
    /// ENV: SOUNDOME__DOWNLOADER__PREFER_SPOTIFY_AUDIO
    #[serde(default = "DownloaderConfig::default_prefer_spotify_audio")]
    pub prefer_spotify_audio: bool,

    /// Fallback to YouTube / YT Music matching via yt-dlp when Spotify direct
    /// audio (librespot) is unavailable or fails (e.g. librespot#1649).
    /// Defaults to `true`.
    /// ENV: SOUNDOME__DOWNLOADER__ALLOW_YOUTUBE_FOR_SPOTIFY
    #[serde(default = "DownloaderConfig::default_allow_youtube_for_spotify")]
    pub allow_youtube_for_spotify: bool,

    /// Require the 256k AAC master (itag 141) for YouTube downloads.
    /// ENV: SOUNDOME__DOWNLOADER__YOUTUBE_REQUIRE_256K
    #[serde(default)]
    pub youtube_require_256k: bool,

    /// Path to a Netscape-format cookies file passed to yt-dlp `--cookies`
    /// when no platform-specific cookies file is configured.
    /// ENV: SOUNDOME__DOWNLOADER__COOKIES_FILE
    pub cookies_file: Option<String>,

    /// Path to a Netscape-format cookies file passed to yt-dlp `--cookies`
    /// for YouTube / YT Music downloads (overrides `cookies_file`).
    /// ENV: SOUNDOME__DOWNLOADER__YOUTUBE_COOKIES_FILE
    pub youtube_cookies_file: Option<String>,

    /// Path to a Netscape-format cookies file passed to yt-dlp `--cookies`
    /// for SoundCloud downloads (overrides `cookies_file` and the UI-stored
    /// `soundcloud_cookies.txt`).
    /// ENV: SOUNDOME__DOWNLOADER__SOUNDCLOUD_COOKIES_FILE
    pub soundcloud_cookies_file: Option<String>,

    /// Command or path to the SpotiRip Lossless binary for direct Spotify audio
    /// downloads. Defaults to `spotirip-lossless` beside the server executable,
    /// then `spotirip-lossless` on `PATH`.
    /// ENV: SOUNDOME__DOWNLOADER__SPOTIRIP_BINARY
    pub spotirip_binary: Option<String>,
}

impl Default for DownloaderConfig {
    fn default() -> Self {
        Self {
            ytdlp: YtDlpConfig::default(),
            audio_format: Self::default_audio_format(),
            audio_quality: Self::default_audio_quality(),
            prefer_original: Self::default_prefer_original(),
            upgrade_existing: Self::default_upgrade_existing(),
            free_versions: false,
            upgrade_bitrate_margin: Self::default_upgrade_bitrate_margin(),
            prefer_spotify_audio: Self::default_prefer_spotify_audio(),
            allow_youtube_for_spotify: Self::default_allow_youtube_for_spotify(),
            youtube_require_256k: false,
            cookies_file: None,
            youtube_cookies_file: None,
            soundcloud_cookies_file: None,
            spotirip_binary: None,
        }
    }
}

impl DownloaderConfig {
    fn default_audio_format() -> String {
        "best".to_string()
    }
    fn default_audio_quality() -> String {
        "0".to_string()
    }
    fn default_prefer_original() -> bool {
        true
    }
    fn default_upgrade_existing() -> bool {
        true
    }
    fn default_upgrade_bitrate_margin() -> f32 {
        1.15
    }
    fn default_prefer_spotify_audio() -> bool {
        true
    }
    fn default_allow_youtube_for_spotify() -> bool {
        true
    }

    /// True when the source codec is kept as-is (no re-encode).
    pub fn is_native(&self) -> bool {
        let f = self.audio_format.trim();
        f.is_empty() || f.eq_ignore_ascii_case("best")
    }

    /// The yt-dlp `-f` format selector.
    pub fn format_selector(&self) -> String {
        if self.is_native() {
            let mut parts: Vec<&str> = Vec::new();
            if self.prefer_original {
                parts.extend([
                    "download[ext=flac]",
                    "download[ext=wav]",
                    "download[ext=aiff]",
                    "download[ext=aif]",
                    "download[ext=m4a]",
                    "download[ext=mp3]",
                ]);
            }
            parts.extend(["bestaudio[ext=m4a]", "bestaudio[ext=mp3]"]);
            parts.join("/")
        } else if self.prefer_original {
            "download/bestaudio/best".to_string()
        } else {
            "bestaudio/best".to_string()
        }
    }

    /// `Some((codec, quality))` when a transcode is requested, otherwise `None`.
    pub fn transcode_target(&self) -> Option<(&str, &str)> {
        if self.is_native() {
            None
        } else {
            Some((self.audio_format.trim(), self.audio_quality.trim()))
        }
    }
}

/// Allows overriding the `yt-dlp` binary embedded in the Docker image with a
/// custom build (e.g. a nightly release that contains a fix for a YouTube
/// countermeasure) without rebuilding/redeploying the image.
///
/// When `binary_url` is set, Soundome downloads the binary once at startup,
/// caches it under `{database_dir}/bin/`, and uses it instead of the `yt-dlp`
/// found on `PATH`. Changing `binary_url` (e.g. bumping to a newer nightly)
/// only requires restarting the container, not rebuilding it.
///
/// If the download or checksum verification fails, Soundome logs an error and
/// falls back to the `yt-dlp` binary on `PATH`.
///
/// ENV: SOUNDOME__DOWNLOADER__YTDLP__BINARY_URL / SOUNDOME__DOWNLOADER__YTDLP__SHA256
#[derive(Debug, Clone, Deserialize, Default)]
#[allow(unused)]
pub struct YtDlpConfig {
    /// URL to a static yt-dlp binary release asset (e.g. a `yt-dlp_musllinux`
    /// GitHub release asset, or a nightly build). Downloaded once per
    /// distinct URL and cached on disk across restarts.
    pub binary_url: Option<String>,
    /// Optional sha256 checksum (hex) of the binary at `binary_url`. Strongly
    /// recommended: without it, a warning is logged and the download is used
    /// unverified.
    pub sha256: Option<String>,
}

// ===============================================================================
// Tests
// ===============================================================================

#[cfg(test)]
mod downloader_cfg {
    use super::*;

    /// Build a `DownloaderConfig` with explicit format/quality/prefer_original,
    /// no cookies file. Fields are `pub` so we construct directly.
    fn cfg(audio_format: &str, audio_quality: &str, prefer_original: bool) -> DownloaderConfig {
        DownloaderConfig {
            audio_format: audio_format.to_string(),
            audio_quality: audio_quality.to_string(),
            prefer_original,
            cookies_file: None,
            ..DownloaderConfig::default()
        }
    }

    /// Containers a native download may produce. FLAC, M4A and MP3 are tagged
    /// as they are; WAV and AIFF are repacked into FLAC by the downloader
    /// before tagging. Anything else (Opus, WebM) must never be selected.
    const FINALISABLE_SUFFIXES: [&str; 6] = [
        "[ext=flac]",
        "[ext=wav]",
        "[ext=aiff]",
        "[ext=aif]",
        "[ext=m4a]",
        "[ext=mp3]",
    ];

    #[test]
    fn is_native_true_for_best_and_empty() {
        for f in ["best", "BEST", "  best  ", ""] {
            assert!(
                cfg(f, "0", true).is_native(),
                "audio_format {f:?} should be native"
            );
        }
    }

    #[test]
    fn is_native_false_for_transcode_codecs() {
        for f in ["mp3", "flac", "m4a"] {
            assert!(
                !cfg(f, "0", true).is_native(),
                "audio_format {f:?} should force a transcode (not native)"
            );
        }
    }

    #[test]
    fn format_selector_native_prefer_original() {
        assert_eq!(
            cfg("best", "0", true).format_selector(),
            "download[ext=flac]/download[ext=wav]/download[ext=aiff]/download[ext=aif]/\
             download[ext=m4a]/download[ext=mp3]/bestaudio[ext=m4a]/bestaudio[ext=mp3]"
        );
    }

    #[test]
    fn format_selector_native_no_prefer_original() {
        assert_eq!(
            cfg("best", "0", false).format_selector(),
            "bestaudio[ext=m4a]/bestaudio[ext=mp3]"
        );
    }

    #[test]
    fn format_selector_transcode_prefer_original() {
        assert_eq!(
            cfg("mp3", "0", true).format_selector(),
            "download/bestaudio/best"
        );
    }

    #[test]
    fn format_selector_transcode_no_prefer_original() {
        assert_eq!(cfg("mp3", "0", false).format_selector(), "bestaudio/best");
    }

    #[test]
    fn native_selector_only_contains_taggable_containers() {
        for prefer_original in [true, false] {
            let selector = cfg("best", "0", prefer_original).format_selector();
            for token in selector.split('/') {
                assert!(
                    FINALISABLE_SUFFIXES
                        .iter()
                        .any(|suffix| token.ends_with(suffix)),
                    "native selector token {token:?} (prefer_original={prefer_original}) \
                     is not a taggable container; bare bestaudio/best would risk \
                     untaggable Opus/WebM"
                );
            }
        }
    }

    #[test]
    fn transcode_selector_keeps_bare_fallback() {
        // Transcode mode re-encodes, so a bare `best` fallback is intentional
        // and must be present (the opposite of the native invariant).
        for prefer_original in [true, false] {
            let selector = cfg("mp3", "0", prefer_original).format_selector();
            let tokens: Vec<&str> = selector.split('/').collect();
            assert!(
                tokens.contains(&"best"),
                "transcode selector {selector:?} (prefer_original={prefer_original}) \
                 should keep a bare `best` fallback"
            );
        }
    }

    #[test]
    fn transcode_target_none_when_native() {
        assert_eq!(DownloaderConfig::default().transcode_target(), None);
        assert_eq!(cfg("  best  ", "0", true).transcode_target(), None);
    }

    #[test]
    fn transcode_target_some_when_transcoding() {
        assert_eq!(cfg("mp3", "0", true).transcode_target(), Some(("mp3", "0")));
    }

    #[test]
    fn transcode_target_trims_whitespace() {
        assert_eq!(
            cfg(" flac ", " 5 ", true).transcode_target(),
            Some(("flac", "5"))
        );
    }

    #[test]
    fn default_matches_documented_defaults() {
        let d = DownloaderConfig::default();
        assert_eq!(d.audio_format, "best");
        assert_eq!(d.audio_quality, "0");
        assert!(d.prefer_original);
        assert_eq!(d.cookies_file, None);
    }
}
