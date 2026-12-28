use std::sync::Arc;

use domain::{
    ports::repositories::ReviewGroup,
    services::{
        download_service::{youtube_cover, MatchCandidate},
        match_service::{self, Certain},
        track_service::ValidationPatch,
        ServiceLayer,
    },
};
use rocket::{delete, get, http::Status, patch, post, put, serde::json::Json};
use rocket_okapi::openapi;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use shared::models::{Reference, TaskStatus, TaskType, Track};

use crate::utils::{
    database::Db,
    error::{CustomError, Error},
    match_approval::CHANGING,
    match_lookup::{tasks_active, MatchLookup},
    task_executor::{TaskExecutor, Work},
};

// ================================================================================================
// DTOs
// ================================================================================================

#[derive(Debug, Serialize, JsonSchema)]
pub struct ArtistDto {
    pub id: Option<i32>,
    pub name: String,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AlbumDto {
    pub id: Option<i32>,
    pub title: String,
    pub artists: Vec<ArtistDto>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ReferenceDto {
    pub id: Option<i32>,
    pub ref_type: String,
    pub platform: String,
    pub external_id: Option<String>,
    pub external_url: Option<String>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PendingValidationDto {
    pub id: i32,
    pub title: String,
    pub artists: Vec<ArtistDto>,
    pub album: Option<AlbumDto>,
    pub date: Option<String>,
    pub genre: Option<String>,
    pub cover: Option<String>,
    pub duration: Option<i32>,
    pub track_number: Option<i32>,
    pub disc_number: Option<i32>,
    pub label: Option<String>,
    pub file_path: Option<String>,
    pub validation_reason: Option<String>,
    pub references: Vec<ReferenceDto>,
    /// The same recording on Spotify, with better audio. Only for a page of tracks.
    pub on_spotify: Option<Box<MatchCandidateDto>>,
}

impl PendingValidationDto {
    pub fn from_track(track: Track) -> Option<Self> {
        Some(Self {
            id: track.id?,
            title: track.title,
            artists: track
                .artists
                .into_iter()
                .map(|a| ArtistDto {
                    id: a.id,
                    name: a.name,
                })
                .collect(),
            album: track.album.map(|a| AlbumDto {
                id: a.id,
                title: a.title,
                artists: a
                    .artists
                    .into_iter()
                    .map(|a| ArtistDto {
                        id: a.id,
                        name: a.name,
                    })
                    .collect(),
            }),
            date: track.date,
            genre: track.genre,
            // What it gets when it is added.
            cover: track.cover.or_else(|| youtube_cover(&track.references)),
            duration: track.duration,
            track_number: track.track_number,
            disc_number: track.disc_number,
            label: track.label,
            file_path: track
                .file_path
                .and_then(|p| p.to_str().map(|s| s.to_string())),
            validation_reason: track.validation_reason,
            references: track
                .references
                .into_iter()
                .filter(|r| !crate::routes::tracks::is_internal_reference(r))
                .map(reference_to_dto)
                .collect(),
            on_spotify: None,
        })
    }
}

fn reference_to_dto(r: Reference) -> ReferenceDto {
    ReferenceDto {
        id: r.id,
        ref_type: r.ref_type.as_ref().to_string(),
        platform: r.platform.as_ref().to_string(),
        external_id: r.external_id,
        external_url: r.external_url,
    }
}

// ================================================================================================
// Approve / Reject DTOs
// ================================================================================================

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ApproveValidationBody {
    pub title: Option<String>,
    /// Replace track artists by name (comma-separated split handled client-side).
    pub artists: Option<Vec<String>>,
    pub album_title: Option<String>,
    pub genre: Option<String>,
    pub date: Option<String>,
    pub track_number: Option<i32>,
    pub disc_number: Option<i32>,
    pub label: Option<String>,
    /// Address of a better cover than its own.
    pub cover: Option<String>,
    /// YouTube or YouTube Music URL to download from when the track has no staged file.
    /// Required for SoundCloud DRM-protected tracks.
    pub provider_url: Option<String>,
}

// ================================================================================================
// Routes
// ================================================================================================

#[openapi]
#[get("/validations")]
pub async fn get_pending(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<PendingValidationDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);

    db.run(move |conn| services.track_service.get_pending_validations(conn))
        .await
        .map(|tracks| {
            Json(
                tracks
                    .into_iter()
                    .filter_map(PendingValidationDto::from_track)
                    .collect(),
            )
        })
        .map_err(|err| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: err.to_string(),
            })
        })
}

#[derive(Debug, Default, Serialize, JsonSchema)]
pub struct PendingCountsDto {
    pub possible: i64,
    pub no_match: i64,
    pub blocked: i64,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct PendingPageDto {
    pub items: Vec<PendingValidationDto>,
    /// Tracks matching the group and search, across all pages.
    pub total: i64,
    /// Size of every group, ignoring the search.
    pub counts: PendingCountsDto,
    /// Tracks in `no_match` still to be checked again in the background.
    pub rechecking: i64,
}

/// One page of a review group: `possible`, `no_match`, or `blocked`. Pass the last
/// id of a page as `after` to get the next.
#[openapi]
#[get("/validations/page?<group>&<search>&<after>&<limit>")]
pub async fn get_pending_page(
    group: &str,
    search: Option<String>,
    after: Option<i32>,
    limit: Option<i64>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<PendingPageDto>, Error> {
    let group = match group {
        "possible" => ReviewGroup::Possible,
        "no_match" => ReviewGroup::NoMatch,
        "blocked" => ReviewGroup::Blocked,
        other => {
            return Err(Error::Custom(CustomError {
                status: Status::BadRequest,
                code: "UnknownGroup".to_string(),
                message: format!("Unknown review group: {other}"),
            }))
        }
    };
    let search = search
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());
    let services = Arc::clone(services);
    db.run(move |conn| {
        let page = services.track_service.get_pending_page(
            conn,
            group,
            search.as_deref(),
            after,
            limit.unwrap_or(50).clamp(1, 500),
        )?;
        let ids: Vec<i32> = page.items.iter().filter_map(|t| t.id).collect();
        let mut found = services.on_spotify_service.found(conn, &ids)?;
        let items = page.items.into_iter().filter_map(|track| {
            let mut item = PendingValidationDto::from_track(track)?;
            item.on_spotify = found.remove(&item.id).map(|track| {
                Box::new(MatchCandidateDto::from_candidate(MatchCandidate {
                    track,
                    score: 1.0,
                    provider: "spotify".to_string(),
                }))
            });
            Some(item)
        });
        let items: Vec<PendingValidationDto> = items.collect();
        let mut counts = PendingCountsDto::default();
        for (reason, count) in services.track_service.count_pending_by_reason(conn)? {
            match ReviewGroup::of(reason.as_deref()) {
                ReviewGroup::Possible => counts.possible += count,
                ReviewGroup::NoMatch => counts.no_match += count,
                ReviewGroup::Blocked => counts.blocked += count,
            }
        }
        Ok(Json(PendingPageDto {
            items,
            total: page.total,
            counts,
            rechecking: services.match_service.count_unchecked(conn)?,
        }))
    })
    .await
    .map_err(internal)
}

/// Cheap `{ count }` used by the header badge poll, instead of fetching the
/// full pending-validations payload just to read `.length`.
#[openapi]
#[get("/validations/count")]
pub async fn get_pending_count(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<crate::utils::response::CountDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    db.run(move |conn| services.track_service.count_pending_validations(conn))
        .await
        .map(|count| Json(crate::utils::response::CountDto { count }))
        .map_err(|err| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: err.to_string(),
            })
        })
}

#[openapi]
#[patch("/validations/<id>", data = "<body>")]
pub async fn approve_validation(
    id: i32,
    body: Json<ApproveValidationBody>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<PendingValidationDto>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let body = body.into_inner();
    // A download takes long, so it doesn't hold up the others.
    let _turn = match body.provider_url {
        None => Some(CHANGING.lock().await),
        Some(_) => None,
    };

    db.run(move |conn| {
        let patch = ValidationPatch {
            title: body.title,
            artists: body.artists,
            album_title: body.album_title,
            genre: body.genre,
            date: body.date,
            track_number: body.track_number,
            disc_number: body.disc_number,
            label: body.label,
            cover: body.cover,
            provider_url: body.provider_url,
        };
        let track = tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(
                services
                    .download_service
                    .finalize_validated_track(conn, id, patch),
            )
        })?;
        services.task_service.record_review(conn, &track, true);
        Ok(track)
    })
    .await
    .and_then(|track| {
        PendingValidationDto::from_track(track).ok_or_else(|| {
            shared::errors::Error::Internal("track has no id after validation".into())
        })
    })
    .map(Json)
    .map_err(|err| {
        crate::utils::error::Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: err.to_string(),
        })
    })
}

#[openapi]
#[delete("/validations/<id>")]
pub async fn reject_validation(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<serde_json::Value>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let _turn = CHANGING.lock().await;

    db.run(move |conn| {
        let track = services.track_service.get_by_id(conn, id)?;
        services.track_service.delete_pending_validation(conn, id)?;
        services.task_service.record_review(conn, &track, false);
        Ok::<_, shared::errors::Error>(())
    })
    .await
    .map(|_| Json(serde_json::json!({ "deleted": true })))
    .map_err(|err| {
        crate::utils::error::Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: err.to_string(),
        })
    })
}

// ================================================================================================
// Match candidates
// ================================================================================================

#[derive(Debug, Serialize, JsonSchema)]
pub struct MatchCandidateDto {
    pub title: String,
    pub artists: Vec<ArtistDto>,
    pub album: Option<AlbumDto>,
    pub date: Option<String>,
    pub genre: Option<String>,
    pub cover: Option<String>,
    pub duration: Option<i32>,
    pub track_number: Option<i32>,
    pub disc_number: Option<i32>,
    pub label: Option<String>,
    pub score: f64,
    pub provider: String,
    pub references: Vec<ReferenceDto>,
}

impl MatchCandidateDto {
    fn from_candidate(c: MatchCandidate) -> Self {
        Self {
            title: c.track.title,
            artists: c
                .track
                .artists
                .into_iter()
                .map(|a| ArtistDto {
                    id: a.id,
                    name: a.name,
                })
                .collect(),
            album: c.track.album.map(|a| AlbumDto {
                id: a.id,
                title: a.title,
                artists: a
                    .artists
                    .into_iter()
                    .map(|a| ArtistDto {
                        id: a.id,
                        name: a.name,
                    })
                    .collect(),
            }),
            date: c.track.date,
            genre: c.track.genre,
            cover: c.track.cover,
            duration: c.track.duration,
            track_number: c.track.track_number,
            disc_number: c.track.disc_number,
            label: c.track.label,
            score: c.score,
            provider: c.provider,
            references: c
                .track
                .references
                .into_iter()
                .map(reference_to_dto)
                .collect(),
        }
    }
}

fn internal(err: shared::errors::Error) -> Error {
    Error::Custom(CustomError {
        status: Status::InternalServerError,
        code: "Internal".to_string(),
        message: err.to_string(),
    })
}

/// Match candidates of one pending track: saved ones, or else a live lookup,
/// which can take half a minute.
#[openapi]
#[get("/validations/<id>/matches")]
pub async fn get_match_candidates(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<MatchCandidateDto>>, Error> {
    let layer = Arc::clone(services);
    let (track, saved) = db
        .run(move |conn| {
            let track = layer.track_service.get_by_id(conn, id)?;
            let saved = layer
                .match_service
                .saved(conn, std::slice::from_ref(&track))?
                .remove(&id);
            Ok((track, saved))
        })
        .await
        .map_err(internal)?;

    let candidates = match saved {
        Some(candidates) => candidates,
        None => {
            let search = match_service::search(&track).await;
            if search.complete {
                let layer = Arc::clone(services);
                let candidates = search.candidates.clone();
                db.run(move |conn| layer.match_service.save(conn, &track, &candidates))
                    .await
                    .map_err(internal)?;
            }
            search.candidates
        }
    };
    Ok(Json(
        candidates
            .into_iter()
            .map(MatchCandidateDto::from_candidate)
            .collect(),
    ))
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct MatchLookupBody {
    /// Tracks to get matches for, most urgent first.
    pub ids: Vec<i32>,
    /// Drop what is saved and look these tracks up again.
    #[serde(default)]
    pub refresh: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum MatchLookupState {
    Ready,
    /// Being looked up. Ask again shortly.
    Searching,
    /// A provider didn't answer, so matches may be missing. Retried automatically.
    Unavailable,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct MatchLookupDto {
    pub id: i32,
    pub state: MatchLookupState,
    pub candidates: Vec<MatchCandidateDto>,
}

/// Matches of the tracks on screen. Answers at once with what is known and
/// moves the rest to the front of the lookup queue; repeat it while waiting.
#[openapi]
#[post("/validations/matches", data = "<body>")]
pub async fn look_up_matches(
    body: Json<MatchLookupBody>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
    lookup: &rocket::State<Arc<MatchLookup>>,
) -> Result<Json<Vec<MatchLookupDto>>, Error> {
    let MatchLookupBody { mut ids, refresh } = body.into_inner();
    ids.truncate(50);
    if refresh {
        lookup.clear_failed(&ids);
    }

    let services = Arc::clone(services);
    let requested = ids.clone();
    let (tracks, mut saved) = db
        .run(move |conn| {
            if refresh {
                services.match_service.forget(conn, &requested)?;
            }
            // One removed since the page loaded is simply left out of the answer.
            let tracks: Vec<Track> = requested
                .iter()
                .filter_map(|id| services.track_service.get_by_id(conn, *id).ok())
                .collect();
            let saved = services.match_service.saved(conn, &tracks)?;
            Ok((tracks, saved))
        })
        .await
        .map_err(internal)?;

    let mut missing = Vec::new();
    let answer = tracks
        .into_iter()
        .filter_map(|track| track.id)
        .map(|id| {
            let (state, candidates) = match saved.remove(&id) {
                Some(candidates) => (MatchLookupState::Ready, candidates),
                None => {
                    missing.push(id);
                    match lookup.failed(id) {
                        Some(partial) => (MatchLookupState::Unavailable, partial),
                        None => (MatchLookupState::Searching, Vec::new()),
                    }
                }
            };
            MatchLookupDto {
                id,
                state,
                candidates: candidates
                    .into_iter()
                    .map(MatchCandidateDto::from_candidate)
                    .collect(),
            }
        })
        .collect();
    lookup.want(missing);
    Ok(Json(answer))
}

#[derive(Debug, Serialize, JsonSchema)]
#[serde(rename_all = "lowercase")]
pub enum LookupActivity {
    Working,
    /// Gives way to running tasks, which share its rate limits.
    Waiting,
    /// The databases are not answering. It tries again in a few minutes.
    Paused,
    Done,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct LookupProgressDto {
    pub state: LookupActivity,
    pub checked: usize,
    pub total: usize,
    pub current: Option<String>,
}

/// How far the background lookup of matches for the tracks in Review is.
#[openapi]
#[get("/validations/lookup")]
pub async fn get_lookup_progress(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
    lookup: &rocket::State<Arc<MatchLookup>>,
) -> Result<Json<LookupProgressDto>, Error> {
    let services = Arc::clone(services);
    let (current, resting) = lookup.activity();
    db.run(move |conn| {
        let (checked, total) = services.match_service.progress(conn)?;
        let state = if checked == total {
            LookupActivity::Done
        } else if tasks_active(conn, &services)? {
            LookupActivity::Waiting
        } else if resting {
            LookupActivity::Paused
        } else {
            LookupActivity::Working
        };
        Ok(Json(LookupProgressDto {
            state,
            checked,
            total,
            current,
        }))
    })
    .await
    .map_err(internal)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SureMatchDto {
    pub track: PendingValidationDto,
    pub candidate: MatchCandidateDto,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct ApprovalDto {
    pub task_id: i32,
    pub progress: i32,
    pub total: i32,
    /// Another task has to finish first.
    pub waiting: bool,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct SureMatchesDto {
    /// Empty while `running`: what is left of it is known once that is done.
    pub items: Vec<SureMatchDto>,
    /// Matches being added to the library right now.
    pub running: Option<ApprovalDto>,
}

/// Matches certain enough to approve together, for the user to look through first.
#[openapi]
#[get("/validations/sure")]
pub async fn get_sure_matches(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<SureMatchesDto>, Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        let running = services
            .task_service
            .get_active(conn, TaskType::ApproveMatches)?;
        let running = running.into_iter().next().and_then(|task| {
            Some(ApprovalDto {
                task_id: task.id?,
                progress: task.progress,
                total: task.total.unwrap_or(0),
                waiting: task.status == TaskStatus::Pending,
            })
        });
        let items = match running {
            Some(_) => Vec::new(),
            None => services
                .match_service
                .certain_matches(conn, Certain::Sure)?
                .into_iter()
                .filter_map(|(track, found)| {
                    Some(SureMatchDto {
                        track: PendingValidationDto::from_track(track)?,
                        candidate: MatchCandidateDto::from_candidate(found),
                    })
                })
                .collect(),
        };
        Ok(Json(SureMatchesDto { items, running }))
    })
    .await
    .map_err(internal)
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AutoApproveDto {
    /// Matches at least this certain (0 to 1) are approved unasked. `null` when off.
    pub from: Option<f64>,
    /// How many tracks in Review that covers now.
    pub matches: usize,
}

/// Whether certain matches are approved without asking. Pass `at` to count what
/// another limit would cover.
#[openapi]
#[get("/validations/auto-approve?<at>")]
pub async fn get_auto_approve(
    at: Option<f64>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<AutoApproveDto>, Error> {
    let services = Arc::clone(services);
    db.run(move |conn| {
        let from = services.match_service.auto_approve_from(conn)?;
        let matches = match at.or(from) {
            Some(limit) => services
                .match_service
                .certain_matches(conn, Certain::From(limit))?
                .len(),
            None => 0,
        };
        Ok(Json(AutoApproveDto { from, matches }))
    })
    .await
    .map_err(internal)
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct AutoApproveBody {
    /// 0.5 to 1, or `null` to ask about every match.
    pub from: Option<f64>,
}

#[derive(Debug, Serialize, JsonSchema)]
pub struct AutoApprovedDto {
    pub from: Option<f64>,
    /// The task adding what is covered already, if there is anything.
    pub task_id: Option<i32>,
    pub track_ids: Vec<i32>,
}

/// Approve matches from this certainty up without asking: those in Review now, in
/// a background task, and later ones as they are found. Tracks whose length or
/// version differs from the match are left for the user.
#[openapi]
#[put("/validations/auto-approve", data = "<body>")]
pub async fn set_auto_approve(
    body: Json<AutoApproveBody>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
    lookup: &rocket::State<Arc<MatchLookup>>,
) -> Result<Json<AutoApprovedDto>, Error> {
    let from = body.into_inner().from;
    if from.is_some_and(|f| !(0.5..=1.0).contains(&f)) {
        return Err(Error::Custom(CustomError {
            status: Status::BadRequest,
            code: "InvalidLimit".to_string(),
            message: "The limit must be between 0.5 and 1".to_string(),
        }));
    }
    let services = Arc::clone(services);
    let lookup = Arc::clone(lookup);
    db.run(move |conn| {
        services.match_service.set_auto_approve_from(conn, from)?;
        let started = lookup.auto_approve(conn, &services, true)?;
        let (task_id, track_ids) = started.unzip();
        Ok(Json(AutoApprovedDto {
            from,
            task_id,
            track_ids: track_ids.unwrap_or_default(),
        }))
    })
    .await
    .map_err(internal)
}

#[derive(Debug, Deserialize, JsonSchema)]
pub struct ApproveMatchesBody {
    pub ids: Vec<i32>,
}

/// Add these tracks to the library with their match, in a background task. Tracks
/// not in `/validations/sure` (any more) are skipped.
#[openapi]
#[post("/validations/sure/approve", data = "<body>")]
pub async fn approve_sure_matches(
    body: Json<ApproveMatchesBody>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
    executor: &rocket::State<Arc<TaskExecutor>>,
) -> Result<Json<ApprovalDto>, Error> {
    let ids = body.into_inner().ids;
    let total = ids.len() as i32;
    let services = Arc::clone(services);
    let queued = ids.clone();
    let task = db
        .run(move |conn| {
            services
                .task_service
                .create_match_approval(conn, &queued, None)
        })
        .await
        .map_err(internal)?;
    let task_id = task.id.expect("created task must have an id");
    executor.enqueue(
        task_id,
        Work::ApproveMatches {
            track_ids: ids,
            from: None,
        },
    );
    Ok(Json(ApprovalDto {
        task_id,
        progress: 0,
        total,
        waiting: true,
    }))
}

#[openapi]
#[get("/tracks/recent?<limit>")]
pub async fn get_recent(
    limit: Option<i64>,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<PendingValidationDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);
    let limit = limit.unwrap_or(20).min(100);

    db.run(move |conn| services.track_service.get_recent(conn, limit))
        .await
        .map(|tracks| {
            Json(
                tracks
                    .into_iter()
                    .filter_map(PendingValidationDto::from_track)
                    .collect(),
            )
        })
        .map_err(|err| {
            crate::utils::error::Error::Custom(CustomError {
                status: Status::InternalServerError,
                code: "Internal".to_string(),
                message: err.to_string(),
            })
        })
}

// ================================================================================================
// Versions elsewhere (for DRM-protected SoundCloud tracks)
// ================================================================================================

/// Where a track that its own source blocks can be downloaded instead: Spotify,
/// YouTube Music and YouTube.
#[openapi]
#[get("/validations/<id>/versions")]
pub async fn get_versions(
    id: i32,
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<Vec<MatchCandidateDto>>, crate::utils::error::Error> {
    let services = Arc::clone(services);

    let layer = Arc::clone(&services);
    let track = db
        .run(move |conn| layer.track_service.get_by_id(conn, id))
        .await
        .map_err(internal)?;
    services
        .download_service
        .find_versions(&track)
        .await
        .map(|candidates| {
            Json(
                candidates
                    .into_iter()
                    .map(MatchCandidateDto::from_candidate)
                    .collect(),
            )
        })
        .map_err(internal)
}

/// Re-run metadata enrichment (including AcoustID when configured) over all
/// pending validation tracks and automatically finalize any that now reach
/// a high-confidence exact match.
#[openapi]
#[post("/validations/reenrich")]
pub async fn reenrich_pending(
    db: Db,
    services: &rocket::State<Arc<ServiceLayer>>,
) -> Result<Json<domain::services::download_service::ReenrichSummary>, crate::utils::error::Error> {
    let services = Arc::clone(services);

    db.run(move |conn| {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current()
                .block_on(services.download_service.reenrich_pending_validations(conn))
        })
    })
    .await
    .map(Json)
    .map_err(|err| {
        crate::utils::error::Error::Custom(CustomError {
            status: Status::InternalServerError,
            code: "Internal".to_string(),
            message: err.to_string(),
        })
    })
}
