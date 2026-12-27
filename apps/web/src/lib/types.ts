export interface ArtistDto {
  id: number | null;
  name: string;
}

export interface AlbumDto {
  id: number | null;
  title: string;
  artists: ArtistDto[];
}

export interface ReferenceDto {
  id: number | null;
  ref_type: string;
  platform: string;
  external_id: string | null;
  external_url: string | null;
}

export interface AddReferenceBody {
  ref_type: string;
  /** Optional — inferred server-side from `external_url` when omitted. */
  platform?: string | null;
  external_id?: string | null;
  external_url?: string | null;
}

export interface PendingValidationDto {
  id: number;
  title: string;
  artists: ArtistDto[];
  album: AlbumDto | null;
  date: string | null;
  genre: string | null;
  cover: string | null;
  duration: number | null;
  track_number: number | null;
  disc_number: number | null;
  label: string | null;
  file_path: string | null;
  validation_reason: string | null;
  references: ReferenceDto[];
}

export interface PatchValidationBody {
  title?: string;
  artists?: string[];
  album_title?: string;
  genre?: string;
  date?: string;
  track_number?: number;
  disc_number?: number;
  label?: string;
  /** YouTube or YouTube Music URL to download from (required for DRM-protected SoundCloud tracks). */
  provider_url?: string;
}

export interface MatchCandidateDto {
  title: string;
  artists: ArtistDto[];
  album: AlbumDto | null;
  date: string | null;
  genre: string | null;
  cover: string | null;
  duration: number | null;
  track_number: number | null;
  disc_number: number | null;
  label: string | null;
  score: number;
  provider: string;
  references: ReferenceDto[];
}

export interface MatchLookupDto {
  id: number;
  /** `unavailable`: a provider didn't answer, so `candidates` may be incomplete. */
  state: 'ready' | 'searching' | 'unavailable';
  candidates: MatchCandidateDto[];
}

export interface SureMatchDto {
  track: PendingValidationDto;
  candidate: MatchCandidateDto;
}

export interface ApprovalDto {
  task_id: number;
  progress: number;
  total: number;
  /** Another task has to finish first. */
  waiting: boolean;
}

export interface LookupProgressDto {
  state: 'working' | 'waiting' | 'paused' | 'done';
  checked: number;
  total: number;
  current: string | null;
}

export interface SureMatchesDto {
  /** Empty while `running`. */
  items: SureMatchDto[];
  running: ApprovalDto | null;
}

export type ReviewGroup = 'possible' | 'no_match' | 'blocked';

export interface PendingPageDto {
  items: PendingValidationDto[];
  total: number;
  counts: Record<ReviewGroup, number>;
  /** Tracks in `no_match` the server is still checking again. */
  rechecking: number;
}

export type TaskStatus = 'Pending' | 'Running' | 'Completed' | 'Failed' | 'Cancelled' | 'Cancelling';
export type TaskType =
  | 'SyncPlaylist'
  | 'SyncArtist'
  | 'SyncAlbum'
  | 'DownloadTrack'
  | 'IngestDir'
  | 'ReferenceAudit'
  | 'EmbedArtworkBackfill'
  | 'FingerprintBackfill'
  | 'ApproveMatches'
  | 'RestoreFile'
  | 'FindImages'
  | 'ReviewTracks'
  | 'LibraryChange'
  | 'SpotifyNight';

export interface TaskTrackErrorDto {
  track: string;
  reason: string;
  provider_url: string | null;
}

export interface TaskTrackValidationDto {
  track: string;
  track_id: number | null;
  reason: string | null;
}

export interface TaskStatsDto {
  downloaded: number;
  to_validate: number;
  skipped: number;
  /** Songs left for the nightly downloads from Spotify. */
  waiting: number;
  /** Tracks that aren't in the playlist anymore, but stay in the library. */
  unlinked: number;
  errors: TaskTrackErrorDto[];
  /** What is being worked on right now. */
  current: string | null;
  removed: number;
  /** The latest few in a list of tasks, all of them in a single task. */
  added_tracks: TaskTrackValidationDto[];
  to_validate_tracks: TaskTrackValidationDto[];
  skipped_tracks: TaskTrackValidationDto[];
  removed_tracks: TaskTrackValidationDto[];
  ai_curation: AiCurationProgressDto | null;
  backfill: BackfillProgressDto | null;
}

export interface AiCurationProgressDto {
  processed: number;
  total: number;
}

export interface BackfillProgressDto {
  /** 'fingerprint' or 'artwork' */
  kind: string;
  ok: number;
  skipped: number;
  errors: number;
}

export interface TaskDto {
  id: number;
  task_type: TaskType;
  status: TaskStatus;
  label: string | null;
  progress: number;
  total: number | null;
  error: string | null;
  stats: TaskStatsDto | null;
  /** Platform/source inferred from task payload (e.g. "soundcloud", "spotify", "youtube") */
  source_platform: string | null;
  can_retry: boolean;
  created_at: string | null;
  updated_at: string | null;
}

// ================================================================================================
// Library
// ================================================================================================

/** Audio quality of the local file. Null on the track when there is no file yet, or it could not be probed. */
export interface TrackQualityDto {
  /** Short uppercase label: AAC, MP3, FLAC, ALAC, OPUS, VORBIS, WAV or PCM. */
  format: string;
  bitrate_kbps: number | null;
  lossless: boolean;
}

/** One of several copies of a song. */
export interface CopyDto {
  track: PendingValidationDto;
  in_library: boolean;
  /** The first copy is clearly better, by its length or its sound. */
  worse: boolean;
  quality: TrackQualityDto | null;
  /** Lossless by format, but made from a compressed file. */
  converted: boolean;
  /** Up to where there is sound, in Hz. */
  highest_hz: number | null;
}

export interface CopiesDto {
  official_secs: number | null;
  /** Best first. */
  copies: CopyDto[];
}

/** A better file that the artist gives away. */
export interface BetterVersionDto {
  yours: CopyDto;
  /** The same track with the other file. */
  version: CopyDto;
  /** Rather than an extended mix or another edit of the song. */
  same_recording: boolean;
  url: string;
}

export type TrackRating = 'liked' | 'disliked';

export interface LibraryTrackDto {
  id: number;
  title: string;
  artists: { id: number | null; name: string }[];
  album: { id: number | null; title: string } | null;
  date: string | null;
  genre: string | null;
  cover: string | null;
  duration: number | null;
  track_number: number | null;
  disc_number: number | null;
  label: string | null;
  file_path: string | null;
  quality?: TrackQualityDto | null;
  needs_validation: boolean;
  references: ReferenceDto[];
  /** User like/dislike curation. Null = unrated. */
  rating: TrackRating | null;
}

export interface UpdateTrackBody {
  title?: string;
  artists?: string[];
  album_title?: string;
  genre?: string;
  date?: string;
  track_number?: number;
  disc_number?: number;
  label?: string;
  cover?: string;
}

export interface LibraryAlbumDto {
  id: number;
  title: string;
  artists: { id: number | null; name: string }[];
  album_type: string;
  cover: string | null;
  date: string | null;
  references: ReferenceDto[];
}

export interface UpdateAlbumBody {
  title?: string;
  date?: string;
  cover?: string;
}

export interface LibraryArtistDto {
  id: number;
  name: string;
  icon: string | null;
  references: ReferenceDto[];
}

export interface UpdateArtistBody {
  name?: string;
  icon?: string;
}

export interface LibraryPlaylistDto {
  id: number;
  name: string;
  source: string;
  owner: string | null;
  source_url: string | null;
  cover: string | null;
}

export interface PlaylistTrackDto {
  id: number;
  title: string;
  artists: { id: number | null; name: string }[];
  album: { id: number | null; title: string } | null;
  duration: number | null;
  cover: string | null;
  genre: string | null;
  file_path: string | null;
  needs_validation: boolean;
}

// ── Data Quality ─────────────────────────────────────────────────────────────

export type DuplicateEntityType = 'artists' | 'albums' | 'tracks';

export interface DuplicateCandidateDto {
  id: number;
  name: string;
  artists: string[];
  album_title: string | null;
  date: string | null;
  duration: number | null;
  track_count: number;
  album_count: number;
  reference_count: number;
  similarity_score: number;
  quality_value: number | null;
  references: ReferenceDto[];
}

export interface DuplicateGroupDto {
  entity_type: 'artist' | 'album' | 'track';
  suggested_target_id: number;
  candidates: DuplicateCandidateDto[];
}

export interface DedupIgnoreDto {
  entity_type: string;
  id_a: number;
  id_b: number;
}

export type ReferenceAuditStatus = 'ok' | 'mismatch' | 'unreachable' | 'unsupported' | 'dismissed' | 'missing';

export interface ReferenceAuditViewDto {
  id: number;
  entity_type: 'artist' | 'album' | 'track';
  entity_id: number;
  entity_name: string;
  reference_id: number;
  local_name: string;
  platform: string | null;
  ref_type: string | null;
  external_id: string | null;
  external_url: string | null;
  remote_name: string | null;
  similarity_score: number | null;
  status: ReferenceAuditStatus;
  checked_at: string | null;
}

export interface OrphanedEntityDto {
  entity_type: 'artist' | 'album';
  id: number;
  name: string;
}

export interface OrphanCleanupResultDto {
  artists_deleted: number;
  albums_deleted: number;
}

export interface AiCleanupLogDto {
  id: number;
  track_id: number | null;
  platform: string;
  source_external_id: string | null;
  before_title: string;
  before_artists: string[];
  after_title: string;
  after_artists: string[];
  rejected_artists: string[];
  created_at: string | null;
}
