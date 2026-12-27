use std::sync::Arc;

use diesel::{Connection as _, SqliteConnection};
use domain::services::{free_version_service::Offer, sound, ServiceLayer};
use rocket::{delete, get, http::Status, post, serde::json::Json};
use rocket_okapi::openapi;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use shared::models::{
    AiCleanupLogEntry, DataQualityEntityType, DedupIgnoreEntry, DuplicateGroup,
    OrphanCleanupResult, OrphanedEntity, Platform, PlaylistConsistencyIssue, ReferenceAuditView,
    StructuralFinding, StructuralFindingEntity, StructuralFindingKind, TaskStatus,
    TaskTrackValidation, TaskType, Track,
};
use shared::types::SoundomeResult;

use crate::routes::{tracks::TrackQualityDto, validations::PendingValidationDto};
use crate::utils::{
    database::Db,
    error::CustomError,
    match_approval::CHANGING,
    response::Success,
    task_executor::{TaskExecutor, Work},
};

// ================================================================================================
// DTOs
// ================================================================================================

#[derive(Debug, Serialize, JsonSchema)]
pub struct StructuralFindingEntityDto {
    pub entity_type: String,
    pub id: i32,
    pub name: String,
}

impl From<StructuralFindingEntity> for StructuralFindingEntityDto {
    fn from(e: StructuralFindingEntity) -> Self {
        Self {
            entity_type: e.entity_type.as_str().to_string(),
            id: e.id,
            name: e.name,
        }
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct StructuralFindingDto {
    pub kind: String,
    pub message: String,
    pub entities: Vec<StructuralFindingEntityDto>,
    pub platform: Option<String>,
    pub reference_id: Option<i32>,
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct IgnoreDuplicateBody {
    pub id_a: i32,
    pub id_b: i32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct DedupIgnoreDto {
    pub entity_type: String,
    pub id_a: i32,
    pub id_b: i32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct RemoteAuditTaskDto {
    pub task_id: i32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AiCleanupLogDto {
    pub id: i32,
    pub track_id: Option<i32>,
    pub platform: String,
    pub source_external_id: Option<String>,
    pub before_title: String,
    pub before_artists: Vec<String>,
    pub after_title: String,
    pub after_artists: Vec<String>,
    pub rejected_artists: Vec<String>,
    pub created_at: Option<String>,
}

impl From<AiCleanupLogEntry> for AiCleanupLogDto {
    fn from(entry: AiCleanupLogEntry) -> Self {
        Self {
            id: entry.id.unwrap_or_default(),
            track_id: entry.track_id,
            platform: entry.platform.as_ref().to_string(),
            source_external_id: entry.source_external_id,
            before_title: entry.before_title,
            before_artists: entry.before_artists,
            after_title: entry.after_title,
            after_artists: entry.after_artists,
            rejected_artists: entry.rejected_artists,
            created_at: entry.created_at.map(|created_at| created_at.to_string()),
        }
    }
}

impl From<DedupIgnoreEntry> for DedupIgnoreDto {
    fn from(entry: DedupIgnoreEntry) -> Self {
        Self {
            entity_type: entry.entity_type.as_str().to_string(),
            id_a: entry.id_a,
            id_b: entry.id_b,
        }
    }
}

impl From<StructuralFinding> for StructuralFindingDto {
    fn from(f: StructuralFinding) -> Self {
        Self {
            kind: kind_as_str(f.kind).to_string(),
            message: f.message,
            entities: f.entities.into_iter().map(Into::into).collect(),
            platform: f.platform.map(|p: Platform| p.as_ref().to_string()),
            reference_id: f.reference_id,
        }
    }
}

fn kind_as_str(kind: StructuralFindingKind) -> &'static str {
    match kind {
        StructuralFindingKind::ConflictingReference => "conflicting_reference",
        StructuralFindingKind::MultiplePlatformReferences => "multiple_platform_references",
        StructuralFindingKind::PlatformUrlMismatch => "platform_url_mismatch",
        StructuralFindingKind::TrackMissingSourceReference => "track_missing_source_reference",
    }
}

fn parse_entity_type(entity_type: &str) -> Option<DataQualityEntityType> {
    match entity_type {
        "artists" | "artist" => Some(DataQualityEntityType::Artist),
        "albums" | "album" => Some(DataQualityEntityType::Album),
        "tracks" | "track" => Some(DataQualityEntityType::Track),
        _ => None,
    }
}

// ================================================================================================
// Routes
// ================================================================================================

/// Runs the structural reference audit (A-D): conflicting references shared
/// across entities, multiple platform references on the same entity,
/// platform/URL mismatches, and tracks missing a `Source` reference. Pure
/// reads over existing data, no network calls — safe to call on every page
/// load of the Data Quality > Reference Audit > Structural tab.
#[openapi]
#[get("/data-quality/audit/structural")]
pub async fn get_structural_findings(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<StructuralFindingDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| services.data_quality_service.structural_findings(conn))
        .await
        .map(|findings| Json(findings.into_iter().map(Into::into).collect()))
        .map_err(|err| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: err.to_string(),
            })
        })
}

/// Lists connected components of similar library entities, excluding pairs
/// the user has previously marked as "not a duplicate".
#[openapi]
#[get("/data-quality/duplicates/<entity_type>")]
pub async fn get_duplicate_groups(
    entity_type: &str,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<DuplicateGroup>>, crate::utils::error::Error> {
    let Some(entity_type) = parse_entity_type(entity_type) else {
        return Err(crate::utils::error::Error::Custom(CustomError {
            status: Status::BadRequest,
            code: "BadRequest".to_string(),
            message: "entity_type must be artists, albums, or tracks".to_string(),
        }));
    };
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .duplicate_groups(conn, entity_type)
    })
    .await
    .map(Json)
    .map_err(internal_error)
}

/// Lists persisted "not a duplicate" pairs for a review queue tab.
#[openapi]
#[get("/data-quality/duplicates/<entity_type>/ignored")]
pub async fn get_ignored_duplicates(
    entity_type: &str,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<DedupIgnoreDto>>, crate::utils::error::Error> {
    let Some(entity_type) = parse_entity_type(entity_type) else {
        return Err(crate::utils::error::Error::Custom(CustomError {
            status: Status::BadRequest,
            code: "BadRequest".to_string(),
            message: "entity_type must be artists, albums, or tracks".to_string(),
        }));
    };
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .list_ignored_duplicates(conn, entity_type)
    })
    .await
    .map(|entries| Json(entries.into_iter().map(Into::into).collect()))
    .map_err(internal_error)
}

/// Persist one pair that the user has confirmed is not a duplicate.
#[openapi]
#[post(
    "/data-quality/duplicates/<entity_type>/ignore",
    format = "json",
    data = "<body>"
)]
pub async fn ignore_duplicate(
    entity_type: &str,
    body: Json<IgnoreDuplicateBody>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let Some(entity_type) = parse_entity_type(entity_type) else {
        return Err(crate::utils::error::Error::Custom(CustomError {
            status: Status::BadRequest,
            code: "BadRequest".to_string(),
            message: "entity_type must be artists, albums, or tracks".to_string(),
        }));
    };
    let body = body.into_inner();
    if body.id_a == body.id_b {
        return Err(crate::utils::error::Error::Custom(CustomError {
            status: Status::BadRequest,
            code: "BadRequest".to_string(),
            message: "id_a and id_b must be different".to_string(),
        }));
    }
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .ignore_duplicate(conn, entity_type, body.id_a, body.id_b)
    })
    .await
    .map(|_| Json(Success { success: true }))
    .map_err(internal_error)
}

/// Undo a previous "not a duplicate" decision.
#[openapi]
#[delete("/data-quality/duplicates/<entity_type>/ignore/<id_a>/<id_b>")]
pub async fn restore_ignored_duplicate(
    entity_type: &str,
    id_a: i32,
    id_b: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let Some(entity_type) = parse_entity_type(entity_type) else {
        return Err(crate::utils::error::Error::Custom(CustomError {
            status: Status::BadRequest,
            code: "BadRequest".to_string(),
            message: "entity_type must be artists, albums, or tracks".to_string(),
        }));
    };
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .restore_ignored_duplicate(conn, entity_type, id_a, id_b)
    })
    .await
    .map(|_| Json(Success { success: true }))
    .map_err(internal_error)
}

/// Starts the remote provider audit as one serialized background task. This
/// endpoint is manual-only: no scheduler or page-load path enqueues it.
#[openapi]
#[post("/data-quality/audit/remote/run")]
pub async fn start_remote_reference_audit(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
    executor: &rocket::State<Arc<TaskExecutor>>,
) -> Result<Json<RemoteAuditTaskDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let task = db
        .run(move |conn| {
            conn.transaction(|tx| {
                let active = services.task_service.get_all(tx)?.into_iter().any(|task| {
                    task.task_type == TaskType::ReferenceAudit
                        && (task.status == TaskStatus::Pending
                            || task.status == TaskStatus::Running)
                });
                if active {
                    return Ok(None);
                }
                services.task_service.create_reference_audit(tx).map(Some)
            })
        })
        .await
        .map_err(internal_error)?;

    let Some(task) = task else {
        return Err(crate::utils::error::Error::Custom(CustomError {
            status: Status::Conflict,
            code: "AuditAlreadyRunning".to_string(),
            message: "A remote reference audit is already pending or running".to_string(),
        }));
    };
    let task_id = task.id.ok_or_else(|| {
        crate::utils::error::Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: "Created remote audit task has no id".to_string(),
        })
    })?;
    executor.enqueue(task_id, Work::ReferenceAudit);
    Ok(Json(RemoteAuditTaskDto { task_id }))
}

/// Returns cached remote audit outcomes enriched with the current local entity
/// name and the audited reference URL/type.
#[openapi]
#[get("/data-quality/audit/remote")]
pub async fn get_remote_reference_audit(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<ReferenceAuditView>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .list_reference_audit_views(conn)
    })
    .await
    .map(Json)
    .map_err(internal_error)
}

fn audited(
    services: &ServiceLayer,
    conn: &mut SqliteConnection,
    audit_id: i32,
) -> SoundomeResult<Option<ReferenceAuditView>> {
    Ok(services
        .data_quality_service
        .list_reference_audit_views(conn)?
        .into_iter()
        .find(|audit| audit.id == audit_id))
}

/// Apply the provider's current remote name/title to the local entity.
#[openapi]
#[post("/data-quality/audit/remote/<audit_id>/apply")]
pub async fn apply_remote_reference_name(
    audit_id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        let names = audited(&services, conn, audit_id)?
            .and_then(|audit| Some((audit.local_name, audit.remote_name?)));
        services
            .data_quality_service
            .apply_remote_reference_name(conn, audit_id)?;
        if let Some((from, to)) = names {
            services.task_service.record_change(
                conn,
                format!("Renamed {from} to {to}"),
                Vec::new(),
            );
        }
        Ok::<_, shared::errors::Error>(())
    })
    .await
    .map(|_| Json(Success { success: true }))
    .map_err(internal_error)
}

/// Dismiss the audit result while preserving it in the history/cache.
#[openapi]
#[post("/data-quality/audit/remote/<audit_id>/dismiss")]
pub async fn dismiss_remote_reference_audit(
    audit_id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .dismiss_remote_reference_audit(conn, audit_id)
    })
    .await
    .map(|_| Json(Success { success: true }))
    .map_err(internal_error)
}

/// Delete the audited entity reference from the library and remove its cached result.
#[openapi]
#[post("/data-quality/audit/remote/<audit_id>/delete-reference")]
pub async fn delete_audited_reference(
    audit_id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        let audit = audited(&services, conn, audit_id)?;
        services
            .data_quality_service
            .delete_audited_reference(conn, audit_id)?;
        if let Some(audit) = audit {
            services.task_service.record_change(
                conn,
                format!("Removed a link from {}", audit.local_name),
                Vec::new(),
            );
        }
        Ok::<_, shared::errors::Error>(())
    })
    .await
    .map(|_| Json(Success { success: true }))
    .map_err(internal_error)
}

/// Lists artists and albums that are not linked to any track.
#[openapi]
#[get("/data-quality/orphans")]
pub async fn get_orphans(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<OrphanedEntity>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| services.data_quality_service.list_orphans(conn))
        .await
        .map(Json)
        .map_err(internal_error)
}

/// Deletes the artists and albums that are currently unlinked from every track.
#[openapi]
#[post("/data-quality/orphans/cleanup")]
pub async fn cleanup_orphans(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<OrphanCleanupResult>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let _turn = CHANGING.lock().await;
    db.run(move |conn| {
        let removed: Vec<TaskTrackValidation> = services
            .data_quality_service
            .list_orphans(conn)?
            .into_iter()
            .map(|orphan| TaskTrackValidation {
                track: orphan.name,
                track_id: None,
                reason: None,
            })
            .collect();
        let result = services.data_quality_service.cleanup_orphans(conn)?;
        if result.artists_deleted + result.albums_deleted > 0 {
            services.task_service.record_change(
                conn,
                "Deleted artists and albums with no tracks".to_string(),
                removed,
            );
        }
        Ok::<_, shared::errors::Error>(result)
    })
    .await
    .map(Json)
    .map_err(internal_error)
}

/// One of several copies of a song.
#[derive(Debug, Serialize, JsonSchema)]
pub struct CopyDto {
    pub track: PendingValidationDto,
    pub in_library: bool,
    /// The first copy is clearly better, by its length or its sound.
    pub worse: bool,
    pub quality: Option<TrackQualityDto>,
    /// Lossless by format, but made from a compressed file.
    pub converted: bool,
    /// Up to where there is sound, in Hz. A compressed file lacks the highest tones.
    pub highest_hz: Option<u32>,
}

impl CopyDto {
    fn of(track: Track, worse: bool) -> Option<Self> {
        let sound = sound::measure(&track);
        Some(Self {
            in_library: !track.needs_validation,
            worse,
            quality: TrackQualityDto::probe(&track),
            converted: sound.as_ref().is_some_and(|s| s.quality.converted),
            highest_hz: sound.map(|s| s.highest_hz),
            track: PendingValidationDto::from_track(track)?,
        })
    }
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct CopiesDto {
    /// How long the song is meant to be, when that is known.
    pub official_secs: Option<i32>,
    /// Best first.
    pub copies: Vec<CopyDto>,
}

/// Songs that are there more than once, in the library or in Review.
#[openapi]
#[get("/data-quality/copies")]
pub async fn get_copies(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<CopiesDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        let songs = services.copies_service.find(conn)?;
        Ok::<_, shared::errors::Error>(
            songs
                .into_iter()
                .map(|tracks| {
                    let best = tracks[0].clone();
                    (best, tracks)
                })
                .map(|(best, tracks)| CopiesDto {
                    official_secs: sound::official_length(&tracks.iter().collect::<Vec<_>>()),
                    copies: tracks
                        .into_iter()
                        .filter_map(|track| {
                            let worse = track.id != best.id && sound::is_better(&track, &best);
                            CopyDto::of(track, worse)
                        })
                        .collect(),
                })
                .collect(),
        )
    })
    .await
    .map(Json)
    .map_err(internal_error)
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct KeepCopyBody {
    pub keep: i32,
    pub remove: i32,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct KeptCopyDto {
    /// The entry that stays. It can be the other one, with the audio that was kept.
    pub id: i32,
}

/// Keeps the audio of one copy of a song and removes the other. Playlists and links of
/// both end up on one entry, with the sharper cover.
#[openapi]
#[post("/data-quality/copies/keep", data = "<body>")]
pub async fn keep_copy(
    body: Json<KeepCopyBody>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<KeptCopyDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let _turn = CHANGING.lock().await;
    let runtime = tokio::runtime::Handle::current();
    db.run(move |conn| {
        let removed = services.track_service.get_by_id(conn, body.remove)?;
        let kept = runtime.block_on(services.download_service.keep_copy(
            conn,
            body.keep,
            body.remove,
        ))?;
        services.task_service.record_change(
            conn,
            format!("Kept one copy of {}", kept.title),
            vec![TaskTrackValidation {
                track: removed.display(),
                track_id: None,
                reason: None,
            }],
        );
        let id = kept
            .id
            .ok_or_else(|| shared::errors::Error::Internal("track without an id".into()))?;
        Ok::<_, shared::errors::Error>(KeptCopyDto { id })
    })
    .await
    .map(Json)
    .map_err(internal_error)
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct RemoveCopiesBody {
    pub ids: Vec<i32>,
}

/// Removes every given copy of a song with its file, in the library or in Review. A
/// sync doesn't download them again.
#[openapi]
#[post("/data-quality/copies/remove", data = "<body>")]
pub async fn remove_copies(
    body: Json<RemoveCopiesBody>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let _turn = CHANGING.lock().await;
    db.run(move |conn| {
        for track in services.track_service.remove(conn, &body.ids)? {
            services.task_service.record_review(conn, &track, false);
        }
        Ok::<_, shared::errors::Error>(Success { success: true })
    })
    .await
    .map(Json)
    .map_err(internal_error)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct BetterVersionDto {
    /// The track as it is in the library.
    pub yours: CopyDto,
    /// The same track with the other file.
    pub version: CopyDto,
    /// Rather than an extended mix or another edit of the song.
    pub same_recording: bool,
    /// The page it comes from.
    pub url: String,
}

/// Tracks for which the artist gives away a better file. It is downloaded already and
/// waits for an answer.
#[openapi]
#[get("/data-quality/better-versions")]
pub async fn get_better_versions(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<BetterVersionDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| services.free_version_service.offers(conn))
        .await
        .map(|offers| {
            let dto = |offer: Offer| {
                Some(BetterVersionDto {
                    yours: CopyDto::of(offer.track, true)?,
                    version: CopyDto::of(offer.version, false)?,
                    same_recording: offer.same_recording,
                    url: offer.url,
                })
            };
            Json(offers.into_iter().filter_map(dto).collect())
        })
        .map_err(internal_error)
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct BetterVersionBody {
    /// Replace the file, or keep the one that is there.
    pub accept: bool,
}

/// Answers whether a better version replaces the file of a track. Its details, rating
/// and playlists stay either way.
#[openapi]
#[post("/data-quality/better-versions/<track_id>", data = "<body>")]
pub async fn answer_better_version(
    track_id: i32,
    body: Json<BetterVersionBody>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let _turn = CHANGING.lock().await;
    let runtime = tokio::runtime::Handle::current();
    db.run(move |conn| {
        let versions = &services.free_version_service;
        // The same answer again: its reply was lost, not the answer.
        let Some(offer) = versions.get(conn, track_id)? else {
            return Ok(Success { success: true });
        };
        if body.accept {
            let track =
                runtime.block_on(services.download_service.use_free_version(conn, &offer))?;
            versions.note(conn, track_id, "accepted", Some(&offer.url))?;
            services.task_service.record_change(
                conn,
                format!("Better file for {}", track.title),
                Vec::new(),
            );
        } else {
            versions.note(conn, track_id, "declined", Some(&offer.url))?;
            if let Some(file) = &offer.version.file_path {
                std::fs::remove_file(file)?;
            }
        }
        Ok::<_, shared::errors::Error>(Success { success: true })
    })
    .await
    .map(Json)
    .map_err(internal_error)
}

/// Lists playlists with missing or duplicate track positions.
#[openapi]
#[get("/data-quality/playlists/issues")]
pub async fn get_playlist_issues(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<PlaylistConsistencyIssue>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .playlist_consistency_issues(conn)
    })
    .await
    .map(Json)
    .map_err(internal_error)
}

/// Restores a deterministic zero-based position sequence for a playlist.
#[openapi]
#[post("/data-quality/playlists/<playlist_id>/renumber")]
pub async fn renumber_playlist(
    playlist_id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Success>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .renumber_playlist(conn, playlist_id)?;
        let name = services.playlist_service.get_by_id(conn, playlist_id)?.name;
        services
            .task_service
            .record_change(conn, format!("Put {name} back in order"), Vec::new());
        Ok::<_, shared::errors::Error>(())
    })
    .await
    .map(|_| Json(Success { success: true }))
    .map_err(internal_error)
}

/// Returns the most recent SoundCloud AI metadata cleanup changes.
#[openapi]
#[get("/data-quality/ai-cleanup-log?<limit>")]
pub async fn get_ai_cleanup_log(
    limit: Option<i64>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<AiCleanupLogDto>>, crate::utils::error::Error> {
    let limit = limit.unwrap_or(50).clamp(1, 200);
    let services = Arc::clone(services);
    db.run(move |conn| {
        services
            .data_quality_service
            .list_ai_cleanup_log(conn, limit)
    })
    .await
    .map(|entries| Json(entries.into_iter().map(Into::into).collect()))
    .map_err(internal_error)
}

fn internal_error(err: impl std::fmt::Display) -> crate::utils::error::Error {
    crate::utils::error::Error::Custom(CustomError {
        status: Status::InternalServerError,
        code: "Internal".to_string(),
        message: err.to_string(),
    })
}
