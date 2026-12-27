use domain::ports::repositories::{
    Page, ReviewGroup, SortDir, TrackQuery, TrackRepository, TrackSortBy,
};
use std::collections::{HashMap, HashSet};

use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Integer, Nullable, Text};
use diesel::{ExpressionMethods, QueryDsl, RunQueryDsl};
use shared::{
    models::{Reference, Track},
    types::SoundomeResult,
};

use crate::{
    delete_with_relations,
    entities::{
        AlbumEntity, ArtistEntity, ArtistTrackEntity, NewTrackEntity, NewTrackRefEntity,
        TrackEntity, TrackRefEntity, UpdateTrackEntity,
    },
    mappers::map_error,
    schema,
};

#[derive(QueryableByName)]
struct IdRow {
    #[diesel(sql_type = Integer)]
    id: i32,
}

/// Attach albums, artists, and references to a batch of track rows with three
/// bulk queries, instead of a per-row N+1 fan-out that makes large lists (the
/// Validations page with ~1k pending tracks) slow.
fn hydrate_tracks(
    conn: &mut SqliteConnection,
    tracks: Vec<TrackEntity>,
) -> SoundomeResult<Vec<Track>> {
    if tracks.is_empty() {
        return Ok(Vec::new());
    }

    let track_ids: Vec<i32> = tracks.iter().map(|t| t.id).collect();
    let album_ids: HashSet<i32> = tracks.iter().filter_map(|t| t.album_id).collect();

    let albums: HashMap<i32, AlbumEntity> = schema::album::table
        .filter(schema::album::id.eq_any(album_ids))
        .load::<AlbumEntity>(conn)
        .map_err(|err| shared::errors::Error::Database(format!("Failed to load albums: {}", err)))?
        .into_iter()
        .map(|a| (a.id, a))
        .collect();

    let artist_rows: Vec<(i32, ArtistEntity)> = schema::artist_tracks::table
        .inner_join(
            schema::artist::table.on(schema::artist_tracks::artist_id.eq(schema::artist::id)),
        )
        .filter(schema::artist_tracks::track_id.eq_any(&track_ids))
        .select((schema::artist_tracks::track_id, schema::artist::all_columns))
        .load(conn)
        .map_err(|err| {
            shared::errors::Error::Database(format!("Failed to load artists: {}", err))
        })?;
    let mut artists_by_track: HashMap<i32, Vec<ArtistEntity>> = HashMap::new();
    for (track_id, artist) in artist_rows {
        artists_by_track.entry(track_id).or_default().push(artist);
    }

    let ref_rows: Vec<TrackRefEntity> = schema::track_ref::table
        .filter(schema::track_ref::track_id.eq_any(&track_ids))
        .load(conn)
        .map_err(|err| {
            shared::errors::Error::Database(format!("Failed to load references: {}", err))
        })?;
    let mut refs_by_track: HashMap<i32, Vec<TrackRefEntity>> = HashMap::new();
    for reference in ref_rows {
        refs_by_track
            .entry(reference.track_id)
            .or_default()
            .push(reference);
    }

    Ok(tracks
        .into_iter()
        .map(|track| {
            let album = track.album_id.and_then(|id| albums.get(&id).cloned());
            let artists = artists_by_track.remove(&track.id).unwrap_or_default();
            let references = refs_by_track.remove(&track.id).unwrap_or_default();
            TrackEntity::convert_to_domain(track, album, artists, references)
        })
        .collect())
}

#[derive(Default)]
pub struct DieselTrackRepository {}

impl DieselTrackRepository {
    pub fn new() -> Self {
        Self {}
    }

    /// Hydrate a page of tracks (album + artists + references) given an
    /// already-ordered list of ids, preserving that order.
    fn hydrate_tracks_by_ids(
        &self,
        conn: &mut SqliteConnection,
        ids: &[i32],
    ) -> SoundomeResult<Vec<Track>> {
        if ids.is_empty() {
            return Ok(Vec::new());
        }

        let entities: Vec<TrackEntity> = schema::track::table
            .filter(schema::track::id.eq_any(ids.to_vec()))
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to load tracks page: {}", err))
            })?;
        let mut by_id: HashMap<i32, TrackEntity> =
            entities.into_iter().map(|e| (e.id, e)).collect();
        let ordered = ids.iter().filter_map(|id| by_id.remove(id)).collect();

        hydrate_tracks(conn, ordered)
    }

    /// Order+page track ids by their (first, alphabetically) linked artist name.
    /// Raw SQL: many-to-many artist join + aggregate ordering isn't expressible
    /// cleanly with the Diesel query builder for SQLite, so this is isolated here.
    fn ordered_track_ids_by_artist(
        &self,
        conn: &mut SqliteConnection,
        needs_validation: Option<bool>,
        rating: Option<shared::models::Rating>,
        lossless_only: bool,
        search: Option<&str>,
        dir: SortDir,
        limit: i64,
        offset: i64,
    ) -> SoundomeResult<Vec<i32>> {
        let lossless_clause = if lossless_only {
            " AND (LOWER(t.file_path) LIKE '%.flac' OR LOWER(t.file_path) LIKE '%.wav' OR LOWER(t.file_path) LIKE '%.wave' OR LOWER(t.file_path) LIKE '%.aiff' OR LOWER(t.file_path) LIKE '%.alac')"
        } else {
            ""
        };
        let sql = format!(
            "SELECT t.id AS id \
             FROM track t \
             LEFT JOIN ( \
                 SELECT at.track_id AS track_id, MIN(ar.name) AS artist_name \
                 FROM artist_tracks at JOIN artist ar ON at.artist_id = ar.id \
                 GROUP BY at.track_id \
             ) ta ON ta.track_id = t.id \
             WHERE (? IS NULL OR t.needs_validation = ?) \
               AND (? IS NULL OR t.rating = ?) \
               AND (? IS NULL OR t.title LIKE ? OR t.id IN ( \
                     SELECT at2.track_id FROM artist_tracks at2 \
                     JOIN artist ar2 ON at2.artist_id = ar2.id \
                     WHERE ar2.name LIKE ? \
                   )){} \
             ORDER BY ta.artist_name {} \
             LIMIT ? OFFSET ?",
            lossless_clause,
            dir.as_sql()
        );

        let pattern = search.map(|s| format!("%{}%", s));
        let rating_str = rating.map(|r| r.as_db().to_string());

        let rows: Vec<IdRow> = diesel::sql_query(sql)
            .bind::<Nullable<Bool>, _>(needs_validation)
            .bind::<Nullable<Bool>, _>(needs_validation)
            .bind::<Nullable<Text>, _>(rating_str.clone())
            .bind::<Nullable<Text>, _>(rating_str)
            .bind::<Nullable<Text>, _>(pattern.clone())
            .bind::<Nullable<Text>, _>(pattern.clone())
            .bind::<Nullable<Text>, _>(pattern)
            .bind::<BigInt, _>(limit)
            .bind::<BigInt, _>(offset)
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to sort tracks by artist: {}", err))
            })?;

        Ok(rows.into_iter().map(|r| r.id).collect())
    }
}

/// Whether a blocked track is on its way from Spotify, so the user has nothing to answer.
/// Once that failed it is asked about again.
macro_rules! waits_for_spotify {
    () => {
        schema::track::file_path.is_null().and(
            schema::track::id.eq_any(
                schema::spotify_queue::table
                    .filter(schema::spotify_queue::track_id.is_not_null())
                    .filter(schema::spotify_queue::tries.eq(0))
                    .select(schema::spotify_queue::track_id.assume_not_null()),
            ),
        )
    };
}

impl TrackRepository for DieselTrackRepository {
    // =================================================================================
    // Custom
    // =================================================================================

    fn get_recent(&self, conn: &mut SqliteConnection, limit: i64) -> SoundomeResult<Vec<Track>> {
        let tracks: Vec<TrackEntity> = schema::track::table
            .order(schema::track::id.desc())
            .limit(limit)
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to get recent tracks: {}", err))
            })?;

        hydrate_tracks(conn, tracks)
    }

    fn get_pending_validations(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<Track>> {
        let tracks: Vec<TrackEntity> = schema::track::table
            .filter(schema::track::needs_validation.eq(true))
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to get pending validations: {}",
                    err
                ))
            })?;

        hydrate_tracks(conn, tracks)
    }

    fn get_pending_page(
        &self,
        conn: &mut SqliteConnection,
        group: ReviewGroup,
        search: Option<&str>,
        after: Option<i32>,
        limit: i64,
    ) -> SoundomeResult<Page<Track>> {
        use schema::{album, artist, artist_tracks, track};

        // The count and the page need the same filters, and a boxed query can't be cloned.
        let pending = || {
            let mut query = track::table
                .filter(track::needs_validation.eq(true))
                .filter(diesel::dsl::not(waits_for_spotify!()))
                .into_boxed::<diesel::sqlite::Sqlite>();
            query = match group {
                ReviewGroup::NoMatch => {
                    query.filter(track::validation_reason.eq(ReviewGroup::NO_MATCH))
                }
                ReviewGroup::Blocked => {
                    query.filter(track::validation_reason.eq(ReviewGroup::BLOCKED))
                }
                ReviewGroup::Possible => query.filter(track::validation_reason.is_null().or(
                    track::validation_reason.ne_all([ReviewGroup::NO_MATCH, ReviewGroup::BLOCKED]),
                )),
            };
            if let Some(term) = search {
                let escaped = term
                    .replace('\\', "\\\\")
                    .replace('%', "\\%")
                    .replace('_', "\\_");
                let like = format!("%{escaped}%");
                let by_artist = artist_tracks::table
                    .inner_join(artist::table.on(artist_tracks::artist_id.eq(artist::id)))
                    .filter(artist::name.like(like.clone()).escape('\\'))
                    .select(artist_tracks::track_id);
                let by_album = album::table
                    .filter(album::title.like(like.clone()).escape('\\'))
                    .select(album::id.nullable());
                query = query.filter(
                    track::title
                        .like(like)
                        .escape('\\')
                        .or(track::id.eq_any(by_artist))
                        .or(track::album_id.eq_any(by_album).assume_not_null()),
                );
            }
            query
        };

        let total = pending().count().get_result(conn).map_err(map_error)?;
        let tracks: Vec<TrackEntity> = pending()
            .filter(track::id.gt(after.unwrap_or(0)))
            .order(track::id.asc())
            .limit(limit)
            .load(conn)
            .map_err(map_error)?;
        Ok(Page {
            items: hydrate_tracks(conn, tracks)?,
            total,
        })
    }

    fn promote_to_possible_match(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
    ) -> SoundomeResult<()> {
        diesel::update(
            schema::track::table
                .filter(schema::track::id.eq(id))
                .filter(schema::track::needs_validation.eq(true))
                .filter(schema::track::validation_reason.eq(ReviewGroup::NO_MATCH)),
        )
        .set(schema::track::validation_reason.eq(ReviewGroup::PARTIAL_MATCH))
        .execute(conn)
        .map_err(map_error)?;
        Ok(())
    }

    fn count_pending_by_reason(
        &self,
        conn: &mut SqliteConnection,
    ) -> SoundomeResult<Vec<(Option<String>, i64)>> {
        schema::track::table
            .filter(schema::track::needs_validation.eq(true))
            .filter(diesel::dsl::not(waits_for_spotify!()))
            .group_by(schema::track::validation_reason)
            .select((schema::track::validation_reason, diesel::dsl::count_star()))
            .load(conn)
            .map_err(map_error)
    }

    fn get_by_url(&self, conn: &mut SqliteConnection, url: &str) -> SoundomeResult<Track> {
        let track_ref = schema::track_ref::table
            .filter(schema::track_ref::external_url.eq(url))
            .first::<TrackRefEntity>(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to get resource by url: {}", err))
            })?;

        self.get_by_id(conn, track_ref.track_id)
    }

    fn create_references(
        &self,
        conn: &mut SqliteConnection,
        track_id: i32,
        references: &[Reference],
    ) -> SoundomeResult<()> {
        for reference in references {
            let new_track_ref = NewTrackRefEntity::convert_from_domain(reference, track_id);

            diesel::insert_into(schema::track_ref::table)
                .values(&new_track_ref)
                .execute(conn)
                .map_err(|err| {
                    shared::errors::Error::Database(format!(
                        "Failed to create track reference: {}",
                        err
                    ))
                })?;
        }
        Ok(())
    }

    fn set_references(
        &self,
        conn: &mut SqliteConnection,
        track_id: i32,
        references: &[Reference],
    ) -> SoundomeResult<()> {
        // Semantics:
        // - Source/Provider: replace (ensure single row): delete existing of that type then insert.
        // - Metadata/Reference: merge (insert missing only), preserving existing ids.
        if references.is_empty() {
            return Ok(());
        }

        // Handle Source and Provider replacement first
        for reference in references {
            let ref_type = reference.ref_type.as_ref().to_string().to_lowercase();
            if ref_type == "source" || ref_type == "provider" {
                diesel::delete(
                    schema::track_ref::table
                        .filter(schema::track_ref::track_id.eq(track_id))
                        .filter(schema::track_ref::type_.eq(&ref_type)),
                )
                .execute(conn)
                .map_err(|err| {
                    shared::errors::Error::Database(format!(
                        "Failed to replace track {} reference: {}",
                        ref_type, err
                    ))
                })?;

                if reference.external_id.is_none() && reference.external_url.is_none() {
                    continue;
                }

                let new_track_ref = NewTrackRefEntity::convert_from_domain(reference, track_id);
                diesel::insert_into(schema::track_ref::table)
                    .values(&new_track_ref)
                    .execute(conn)
                    .map_err(|err| {
                        shared::errors::Error::Database(format!(
                            "Failed to create track {} reference: {}",
                            ref_type, err
                        ))
                    })?;
            }
        }

        // Then merge everything else
        let existing: Vec<TrackRefEntity> = schema::track_ref::table
            .filter(schema::track_ref::track_id.eq(track_id))
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to load track references: {}", err))
            })?;

        for reference in references {
            let ref_type = reference.ref_type.as_ref().to_string().to_lowercase();
            if ref_type == "source" || ref_type == "provider" {
                continue;
            }
            if reference.external_id.is_none() && reference.external_url.is_none() {
                continue;
            }

            let platform = reference.platform.as_ref().to_string().to_lowercase();

            let already_exists = existing.iter().any(|r| {
                r.ref_type.to_lowercase() == ref_type
                    && r.platform.to_lowercase() == platform
                    && r.external_id == reference.external_id
                    && r.external_url == reference.external_url
            });

            if !already_exists {
                let new_track_ref = NewTrackRefEntity::convert_from_domain(reference, track_id);
                diesel::insert_into(schema::track_ref::table)
                    .values(&new_track_ref)
                    .execute(conn)
                    .map_err(|err| {
                        shared::errors::Error::Database(format!(
                            "Failed to create track reference: {}",
                            err
                        ))
                    })?;
            }
        }

        Ok(())
    }

    // fn find_by_unique_fields(&self, conn: &mut SqliteConnection, track: &Track) -> SoundomeResult<Option<Track>> {
    //     use diesel::prelude::*;
    //     use crate::schema;
    //     use crate::schema::track::dsl::*;
    //     let mut query = track.into_boxed();
    //     query = query.filter(title.eq(&track.));
    //     if let Some(album) = &track.album {
    //         if let Some(album_id_val) = album.id {
    //             query = query.filter(album_id.eq(album_id_val));
    //         }
    //     }
    //     let found: Option<TrackEntity> = query
    //         .first::<TrackEntity>(conn)
    //         .optional()
    //         .map_err(|err| shared::errors::Error::Database(format!("Failed to find track by unique fields: {}", err)))?;
    //     if let Some(entity) = found {
    //         let album = super::album::find_one(conn, entity.album_id.unwrap_or_default()).ok();
    //         let artists: Vec<ArtistEntity> = schema::artist_tracks::table
    //             .inner_join(schema::artist::table.on(schema::artist_tracks::artist_id.eq(schema::artist::id)))
    //             .filter(schema::artist_tracks::track_id.eq(entity.id))
    //             .select(schema::artist::all_columns)
    //             .load(conn)
    //             .unwrap_or_default();
    //         let references: Vec<TrackRefEntity> = schema::track_ref::table
    //             .filter(schema::track_ref::track_id.eq(entity.id))
    //             .load(conn)
    //             .unwrap_or_default();
    //         Ok(Some(TrackEntity::convert_to_domain(entity, album, artists, references)))
    //     } else {
    //         Ok(None)
    //     }
    // }

    // =================================================================================
    // CRUD
    // =================================================================================

    fn get_by_id(&self, conn: &mut SqliteConnection, id: i32) -> SoundomeResult<Track> {
        let (track, album): (TrackEntity, Option<AlbumEntity>) = schema::track::table
            .left_join(
                schema::album::table.on(schema::album::id.nullable().eq(schema::track::album_id)),
            )
            .filter(schema::track::id.eq(id))
            .first(conn)
            .map_err(|err| match err {
                diesel::result::Error::NotFound => {
                    shared::errors::Error::NotFound(format!("Track {id} not found"))
                }
                other => shared::errors::Error::Database(format!(
                    "Failed to get resource by id: {}",
                    other
                )),
            })?;

        let artists: Vec<ArtistEntity> = schema::artist_tracks::table
            .inner_join(
                schema::artist::table.on(schema::artist_tracks::artist_id.eq(schema::artist::id)),
            )
            .filter(schema::artist_tracks::track_id.eq(track.id))
            .select(schema::artist::all_columns)
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to get resource by id: {}", err))
            })?;

        let references: Vec<TrackRefEntity> = schema::track_ref::table
            .filter(schema::track_ref::track_id.eq(track.id))
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to get resource by id: {}", err))
            })?;

        Ok(TrackEntity::convert_to_domain(
            track, album, artists, references,
        ))
    }

    fn get_all(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<Track>> {
        let tracks: Vec<TrackEntity> = schema::track::table.load(conn).map_err(|err| {
            shared::errors::Error::Database(format!("Failed to get all resources: {}", err))
        })?;

        hydrate_tracks(conn, tracks)
    }

    fn create(&self, conn: &mut SqliteConnection, new_track: &Track) -> SoundomeResult<Track> {
        let new_track_entity = NewTrackEntity::convert_from_domain(new_track);
        let inserted_track = diesel::insert_into(schema::track::table)
            .values(&new_track_entity)
            .execute(conn)
            .and_then(|_| {
                schema::track::table
                    .order(schema::track::id.desc())
                    .first::<TrackEntity>(conn)
            })
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to create resource: {}", err))
            })?;

        Ok(TrackEntity::convert_to_domain(
            inserted_track,
            None,
            vec![],
            vec![],
        ))
    }

    fn update(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
        updated_track: &Track,
    ) -> SoundomeResult<Track> {
        let updated_track_entity = UpdateTrackEntity::convert_from_domain(updated_track);
        let updated_track = diesel::update(schema::track::table.filter(schema::track::id.eq(id)))
            .set(&updated_track_entity)
            .execute(conn)
            .and_then(|_| {
                schema::track::table
                    .filter(schema::track::id.eq(id))
                    .first::<TrackEntity>(conn)
            })
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to update resource: {}", err))
            })?;

        Ok(TrackEntity::convert_to_domain(
            updated_track,
            None,
            vec![],
            vec![],
        ))
    }

    fn mark_removed(
        &self,
        conn: &mut SqliteConnection,
        url: &str,
        title: &str,
    ) -> SoundomeResult<()> {
        diesel::replace_into(schema::removed_source::table)
            .values((
                schema::removed_source::url.eq(url),
                schema::removed_source::title.eq(title),
            ))
            .execute(conn)
            .map_err(map_error)?;
        Ok(())
    }

    fn was_removed(&self, conn: &mut SqliteConnection, url: &str) -> SoundomeResult<bool> {
        diesel::select(diesel::dsl::exists(schema::removed_source::table.find(url)))
            .get_result(conn)
            .map_err(map_error)
    }

    fn delete(&self, conn: &mut SqliteConnection, id: i32) -> SoundomeResult<()> {
        delete_with_relations!(
            conn,
            id,
            [
                (
                    schema::track_ref::table,
                    schema::track_ref::track_id,
                    "Failed to delete associated track references"
                ),
                (
                    schema::artist_tracks::table,
                    schema::artist_tracks::track_id,
                    "Failed to delete associated artist-track relationships"
                ),
                (
                    schema::track::table,
                    schema::track::id,
                    "Failed to delete resource"
                ),
            ]
        )?;
        Ok(())
    }

    fn count(&self, conn: &mut SqliteConnection) -> SoundomeResult<i64> {
        schema::track::table
            .count()
            .get_result(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to count tracks: {}", err))
            })
    }

    fn count_waiting(&self, conn: &mut SqliteConnection) -> SoundomeResult<i64> {
        schema::track::table
            .filter(schema::track::needs_validation.eq(true))
            .filter(waits_for_spotify!())
            .count()
            .get_result(conn)
            .map_err(map_error)
    }

    fn count_pending_validations(&self, conn: &mut SqliteConnection) -> SoundomeResult<i64> {
        schema::track::table
            .filter(schema::track::needs_validation.eq(true))
            .filter(diesel::dsl::not(waits_for_spotify!()))
            .count()
            .get_result(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to count pending validations: {}",
                    err
                ))
            })
    }

    fn set_rating(
        &self,
        conn: &mut SqliteConnection,
        id: i32,
        rating: Option<shared::models::Rating>,
    ) -> SoundomeResult<()> {
        let value: Option<String> = rating.map(|r| r.as_db().to_string());
        diesel::update(schema::track::table.find(id))
            .set(schema::track::rating.eq(value))
            .execute(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to set track rating: {}", err))
            })?;
        Ok(())
    }

    fn get_ratings(
        &self,
        conn: &mut SqliteConnection,
    ) -> SoundomeResult<Vec<(i32, shared::models::Rating)>> {
        let rows: Vec<(i32, Option<String>)> = schema::track::table
            .filter(schema::track::rating.is_not_null())
            .select((schema::track::id, schema::track::rating))
            .load::<(i32, Option<String>)>(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to load ratings: {}", err))
            })?;
        Ok(rows
            .into_iter()
            .filter_map(|(id, r)| {
                r.and_then(|s| shared::models::Rating::from_db(&s))
                    .map(|r| (id, r))
            })
            .collect())
    }

    fn fingerprint_candidates(
        &self,
        conn: &mut SqliteConnection,
        min_secs: i32,
        max_secs: i32,
    ) -> SoundomeResult<Vec<(i32, String)>> {
        let rows: Vec<(i32, Option<String>)> = schema::track_ref::table
            .inner_join(schema::track::table)
            .filter(schema::track_ref::external_url.like("soundome:chromaprint:%"))
            .filter(
                schema::track::duration
                    .between(min_secs, max_secs)
                    .or(schema::track::duration.is_null()),
            )
            .select((schema::track_ref::track_id, schema::track_ref::external_url))
            .load::<(i32, Option<String>)>(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to load fingerprint candidates: {}",
                    err
                ))
            })?;

        Ok(rows
            .into_iter()
            .filter_map(|(id, url)| url.map(|u| (id, u)))
            .collect())
    }

    fn count_by_file_path(
        &self,
        conn: &mut SqliteConnection,
        file_path: &str,
        exclude_id: Option<i32>,
    ) -> SoundomeResult<i64> {
        // Stored relative to its root; either order of the roots gives the same path.
        let stored = shared::utils::fs::track_file_path_for_storage_from_config(
            std::path::Path::new(file_path),
            false,
        );
        let mut query = schema::track::table
            .filter(schema::track::file_path.eq(stored.to_string_lossy().into_owned()))
            .into_boxed();
        if let Some(id) = exclude_id {
            query = query.filter(schema::track::id.ne(id));
        }
        query.count().get_result(conn).map_err(|err| {
            shared::errors::Error::Database(format!("Failed to count tracks by file_path: {}", err))
        })
    }

    fn get_by_soundome_id(
        &self,
        conn: &mut SqliteConnection,
        soundome_id: &str,
    ) -> SoundomeResult<Option<Track>> {
        let track: Option<TrackEntity> = schema::track::table
            .filter(schema::track::soundome_id.eq(soundome_id))
            .first::<TrackEntity>(conn)
            .optional()
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to get track by soundome_id: {}",
                    err
                ))
            })?;

        let Some(track) = track else {
            return Ok(None);
        };

        let album = if let Some(album_id) = track.album_id {
            schema::album::table
                .filter(schema::album::id.eq(album_id))
                .first::<AlbumEntity>(conn)
                .ok()
        } else {
            None
        };

        let artists: Vec<ArtistEntity> = schema::artist_tracks::table
            .inner_join(
                schema::artist::table.on(schema::artist_tracks::artist_id.eq(schema::artist::id)),
            )
            .filter(schema::artist_tracks::track_id.eq(track.id))
            .select(schema::artist::all_columns)
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to get artists for track by soundome_id: {}",
                    err
                ))
            })?;

        let references: Vec<TrackRefEntity> = schema::track_ref::table
            .filter(schema::track_ref::track_id.eq(track.id))
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to get references for track by soundome_id: {}",
                    err
                ))
            })?;

        Ok(Some(TrackEntity::convert_to_domain(
            track, album, artists, references,
        )))
    }

    fn get_all_finalized(&self, conn: &mut SqliteConnection) -> SoundomeResult<Vec<Track>> {
        let tracks: Vec<TrackEntity> = schema::track::table
            .filter(schema::track::file_path.is_not_null())
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!("Failed to get finalized tracks: {}", err))
            })?;

        hydrate_tracks(conn, tracks)
    }

    fn delete_reference(&self, conn: &mut SqliteConnection, ref_id: i32) -> SoundomeResult<()> {
        diesel::delete(schema::track_ref::table.filter(schema::track_ref::id.eq(ref_id)))
            .execute(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to delete track reference {}: {}",
                    ref_id, err
                ))
            })?;
        Ok(())
    }

    // =================================================================================
    // Pagination / search / sort (library UI)
    // =================================================================================

    fn get_page(&self, conn: &mut SqliteConnection, q: TrackQuery) -> SoundomeResult<Page<Track>> {
        // Sub-query: track ids whose linked artist name matches the search pattern.
        let build_artist_match = |term: &str| {
            let like = format!("%{}%", term);
            schema::artist_tracks::table
                .inner_join(
                    schema::artist::table
                        .on(schema::artist_tracks::artist_id.eq(schema::artist::id)),
                )
                .filter(schema::artist::name.like(like))
                .select(schema::artist_tracks::track_id)
        };

        // -- total count matching filters (independent of sort/order) --
        let total: i64 = {
            let mut count_q = schema::track::table.into_boxed();
            if let Some(nv) = q.needs_validation {
                count_q = count_q.filter(schema::track::needs_validation.eq(nv));
            }
            if let Some(r) = q.rating {
                count_q = count_q.filter(schema::track::rating.eq(r.as_db()));
            }
            if q.lossless_only {
                count_q = count_q.filter(
                    schema::track::file_path
                        .like("%.flac")
                        .or(schema::track::file_path.like("%.wav"))
                        .or(schema::track::file_path.like("%.wave"))
                        .or(schema::track::file_path.like("%.aiff"))
                        .or(schema::track::file_path.like("%.alac")),
                );
            }
            if let Some(term) = &q.search {
                let like = format!("%{}%", term);
                count_q = count_q.filter(
                    schema::track::title
                        .like(like)
                        .or(schema::track::id.eq_any(build_artist_match(term))),
                );
            }
            count_q.count().get_result(conn).map_err(|err| {
                shared::errors::Error::Database(format!("Failed to count tracks: {}", err))
            })?
        };

        // -- ids for the requested page, in the requested order --
        let ids: Vec<i32> = match q.sort_by {
            TrackSortBy::Artist => self.ordered_track_ids_by_artist(
                conn,
                q.needs_validation,
                q.rating,
                q.lossless_only,
                q.search.as_deref(),
                q.sort_dir,
                q.limit,
                q.offset,
            )?,
            TrackSortBy::Album => {
                let mut query = schema::track::table
                    .left_join(
                        schema::album::table
                            .on(schema::album::id.nullable().eq(schema::track::album_id)),
                    )
                    .into_boxed();
                if let Some(nv) = q.needs_validation {
                    query = query.filter(schema::track::needs_validation.eq(nv));
                }
                if let Some(r) = q.rating {
                    query = query.filter(schema::track::rating.eq(r.as_db()));
                }
                if q.lossless_only {
                    query = query.filter(
                        schema::track::file_path
                            .like("%.flac")
                            .or(schema::track::file_path.like("%.wav"))
                            .or(schema::track::file_path.like("%.wave"))
                            .or(schema::track::file_path.like("%.aiff"))
                            .or(schema::track::file_path.like("%.alac")),
                    );
                }
                if let Some(term) = &q.search {
                    let like = format!("%{}%", term);
                    query = query.filter(
                        schema::track::title
                            .like(like)
                            .or(schema::track::id.eq_any(build_artist_match(term))),
                    );
                }
                query = match q.sort_dir {
                    SortDir::Asc => query.order(schema::album::title.asc()),
                    SortDir::Desc => query.order(schema::album::title.desc()),
                };
                query
                    .select(schema::track::id)
                    .limit(q.limit)
                    .offset(q.offset)
                    .load::<i32>(conn)
                    .map_err(|err| {
                        shared::errors::Error::Database(format!(
                            "Failed to page tracks by album: {}",
                            err
                        ))
                    })?
            }
            TrackSortBy::Title | TrackSortBy::Date | TrackSortBy::Duration => {
                let mut query = schema::track::table.into_boxed();
                if let Some(nv) = q.needs_validation {
                    query = query.filter(schema::track::needs_validation.eq(nv));
                }
                if let Some(r) = q.rating {
                    query = query.filter(schema::track::rating.eq(r.as_db()));
                }
                if q.lossless_only {
                    query = query.filter(
                        schema::track::file_path
                            .like("%.flac")
                            .or(schema::track::file_path.like("%.wav"))
                            .or(schema::track::file_path.like("%.wave"))
                            .or(schema::track::file_path.like("%.aiff"))
                            .or(schema::track::file_path.like("%.alac")),
                    );
                }
                if let Some(term) = &q.search {
                    let like = format!("%{}%", term);
                    query = query.filter(
                        schema::track::title
                            .like(like)
                            .or(schema::track::id.eq_any(build_artist_match(term))),
                    );
                }
                query = match (q.sort_by, q.sort_dir) {
                    (TrackSortBy::Title, SortDir::Asc) => query.order(schema::track::title.asc()),
                    (TrackSortBy::Title, SortDir::Desc) => query.order(schema::track::title.desc()),
                    (TrackSortBy::Date, SortDir::Asc) => query.order(schema::track::date.asc()),
                    (TrackSortBy::Date, SortDir::Desc) => query.order(schema::track::date.desc()),
                    (TrackSortBy::Duration, SortDir::Asc) => {
                        query.order(schema::track::duration.asc())
                    }
                    (TrackSortBy::Duration, SortDir::Desc) => {
                        query.order(schema::track::duration.desc())
                    }
                    _ => unreachable!("Artist/Album sorts are handled in dedicated branches"),
                };
                query
                    .select(schema::track::id)
                    .limit(q.limit)
                    .offset(q.offset)
                    .load::<i32>(conn)
                    .map_err(|err| {
                        shared::errors::Error::Database(format!("Failed to page tracks: {}", err))
                    })?
            }
        };

        let items = self.hydrate_tracks_by_ids(conn, &ids)?;
        Ok(Page { items, total })
    }

    fn get_by_artist(
        &self,
        conn: &mut SqliteConnection,
        artist_id: i32,
    ) -> SoundomeResult<Vec<Track>> {
        let ids: Vec<i32> = schema::artist_tracks::table
            .filter(schema::artist_tracks::artist_id.eq(artist_id))
            .select(schema::artist_tracks::track_id)
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to load tracks for artist {}: {}",
                    artist_id, err
                ))
            })?;
        self.hydrate_tracks_by_ids(conn, &ids)
    }

    fn get_by_album(
        &self,
        conn: &mut SqliteConnection,
        album_id: i32,
    ) -> SoundomeResult<Vec<Track>> {
        let ids: Vec<i32> = schema::track::table
            .filter(schema::track::album_id.eq(album_id))
            .select(schema::track::id)
            .load(conn)
            .map_err(|err| {
                shared::errors::Error::Database(format!(
                    "Failed to load tracks for album {}: {}",
                    album_id, err
                ))
            })?;
        self.hydrate_tracks_by_ids(conn, &ids)
    }

    fn merge_into(
        &self,
        conn: &mut SqliteConnection,
        source_ids: &[i32],
        target_id: i32,
        merged_track: &Track,
    ) -> SoundomeResult<()> {
        use diesel::Connection as _;

        if source_ids.is_empty() || source_ids.contains(&target_id) {
            return Err(shared::errors::Error::Custom(
                "Track merge requires source ids distinct from the target".to_string(),
            ));
        }
        let mut unique_sources = HashSet::with_capacity(source_ids.len());
        if source_ids.iter().any(|id| !unique_sources.insert(*id)) {
            return Err(shared::errors::Error::Custom(
                "Track merge source ids must be unique".to_string(),
            ));
        }

        conn.transaction(|tx| {
            // Apply the quality winner's metadata/path to the surviving row.
            self.update(tx, target_id, merged_track)?;

            // Keep the winner's artist relationships; artist associations from
            // inferior duplicate recordings are not copied onto the survivor.
            diesel::delete(
                schema::artist_tracks::table.filter(schema::artist_tracks::track_id.eq(target_id)),
            )
            .execute(tx)
            .map_err(|e| {
                shared::errors::Error::Database(format!("merge: clear target artists: {e}"))
            })?;
            let mut artist_ids = HashSet::new();
            for artist_id in merged_track.artists.iter().filter_map(|artist| artist.id) {
                if artist_ids.insert(artist_id) {
                    diesel::insert_into(schema::artist_tracks::table)
                        .values(ArtistTrackEntity {
                            track_id: target_id,
                            artist_id,
                        })
                        .execute(tx)
                        .map_err(|e| {
                            shared::errors::Error::Database(format!(
                                "merge: set target artists: {e}"
                            ))
                        })?;
                }
            }

            // Preserve the union of playlist memberships. When two duplicate
            // tracks occur in the same playlist, keep the target's existing
            // position; otherwise keep the first source position encountered.
            let all_ids: Vec<i32> = std::iter::once(target_id)
                .chain(source_ids.iter().copied())
                .collect();
            let playlist_rows: Vec<(i32, i32, Option<i32>)> = schema::playlist_tracks::table
                .filter(schema::playlist_tracks::track_id.eq_any(&all_ids))
                .select((
                    schema::playlist_tracks::track_id,
                    schema::playlist_tracks::playlist_id,
                    schema::playlist_tracks::position,
                ))
                .load(tx)
                .map_err(|e| {
                    shared::errors::Error::Database(format!("merge: load playlist links: {e}"))
                })?;
            let mut playlist_positions: HashMap<i32, Option<i32>> = HashMap::new();
            for (track_id, playlist_id, position) in &playlist_rows {
                if *track_id == target_id {
                    playlist_positions.insert(*playlist_id, *position);
                }
            }
            for (_, playlist_id, position) in &playlist_rows {
                playlist_positions.entry(*playlist_id).or_insert(*position);
            }
            for (playlist_id, position) in playlist_positions {
                diesel::insert_or_ignore_into(schema::playlist_tracks::table)
                    .values((
                        schema::playlist_tracks::track_id.eq(target_id),
                        schema::playlist_tracks::playlist_id.eq(playlist_id),
                        schema::playlist_tracks::position.eq(position),
                    ))
                    .execute(tx)
                    .map_err(|e| {
                        shared::errors::Error::Database(format!(
                            "merge: preserve playlist link: {e}"
                        ))
                    })?;
            }

            // `track_genres` is currently unused by Soundome's model, but keep
            // any existing rows rather than dropping them during a merge.
            let genre_ids: Vec<i32> = schema::track_genres::table
                .filter(schema::track_genres::track_id.eq_any(&all_ids))
                .select(schema::track_genres::genre_id)
                .distinct()
                .load(tx)
                .map_err(|e| {
                    shared::errors::Error::Database(format!("merge: load track genres: {e}"))
                })?;
            for genre_id in genre_ids {
                diesel::insert_or_ignore_into(schema::track_genres::table)
                    .values((
                        schema::track_genres::track_id.eq(target_id),
                        schema::track_genres::genre_id.eq(genre_id),
                    ))
                    .execute(tx)
                    .map_err(|e| {
                        shared::errors::Error::Database(format!("merge: preserve track genre: {e}"))
                    })?;
            }

            // References supplied by the domain service already follow the
            // Source/Provider replacement and Metadata/Reference merge rules.
            self.set_references(tx, target_id, &merged_track.references)?;

            diesel::delete(
                schema::dedup_ignore::table
                    .filter(schema::dedup_ignore::entity_type.eq("track"))
                    .filter(
                        schema::dedup_ignore::id_a
                            .eq_any(source_ids)
                            .or(schema::dedup_ignore::id_b.eq_any(source_ids)),
                    ),
            )
            .execute(tx)
            .map_err(|e| {
                shared::errors::Error::Database(format!("merge: delete stale track ignores: {e}"))
            })?;

            // Better audio that is on its way is for the song, whichever entry stays.
            diesel::update(
                schema::spotify_queue::table
                    .filter(schema::spotify_queue::track_id.eq_any(source_ids)),
            )
            .set(schema::spotify_queue::track_id.eq(target_id))
            .execute(tx)
            .map_err(|e| {
                shared::errors::Error::Database(format!("merge: move queued downloads: {e}"))
            })?;

            for &source_id in source_ids {
                diesel::delete(
                    schema::playlist_tracks::table
                        .filter(schema::playlist_tracks::track_id.eq(source_id)),
                )
                .execute(tx)
                .map_err(|e| {
                    shared::errors::Error::Database(format!(
                        "merge: remove source playlist links: {e}"
                    ))
                })?;
                diesel::delete(
                    schema::track_genres::table
                        .filter(schema::track_genres::track_id.eq(source_id)),
                )
                .execute(tx)
                .map_err(|e| {
                    shared::errors::Error::Database(format!("merge: remove source genres: {e}"))
                })?;
                self.delete(tx, source_id)?;
            }

            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use diesel::connection::SimpleConnection;
    use diesel_migrations::MigrationHarness;

    fn migrated_conn() -> SqliteConnection {
        let mut conn = SqliteConnection::establish(":memory:").unwrap();
        conn.run_pending_migrations(crate::MIGRATIONS).unwrap();
        conn
    }

    #[test]
    fn count_by_file_path_detects_rows_sharing_one_file() {
        let mut conn = migrated_conn();
        conn.batch_execute(
            "INSERT INTO track (title, needs_validation, file_path) VALUES ('shared', 0, '/tmp/shared.m4a');\
             INSERT INTO track (title, needs_validation, file_path) VALUES ('shared', 1, '/tmp/shared.m4a');\
             INSERT INTO track (title, needs_validation, file_path) VALUES ('solo', 0, '/tmp/solo.m4a');",
        )
        .unwrap();
        let repo = DieselTrackRepository::new();

        // Two rows point at the same physical file.
        assert_eq!(
            repo.count_by_file_path(&mut conn, "/tmp/shared.m4a", None)
                .unwrap(),
            2
        );
        // Deleting row 2 (the loser) still leaves row 1 holding the file, so the
        // guard sees a positive count and must preserve it - this is the exact
        // case that orphaned a keeper before the fix.
        assert_eq!(
            repo.count_by_file_path(&mut conn, "/tmp/shared.m4a", Some(2))
                .unwrap(),
            1
        );
        // A uniquely-referenced file has no other holder, so deletion is safe.
        assert_eq!(
            repo.count_by_file_path(&mut conn, "/tmp/solo.m4a", Some(3))
                .unwrap(),
            0
        );
    }

    #[test]
    fn pending_page_groups_searches_and_pages() {
        let mut conn = migrated_conn();
        conn.batch_execute(
            "INSERT INTO album (id, title, album_type) VALUES (1, 'Night Drive', 'Album');\
             INSERT INTO artist (id, name) VALUES (1, 'Artemas');\
             INSERT INTO track (id, title, needs_validation, validation_reason, album_id) VALUES
                (1, '100% Pure', 1, 'metadata_partial_match', NULL),
                (2, '100 Proof', 1, 'audio_duration_mismatch', 1),
                (3, 'Unlabelled', 1, NULL, NULL),
                (4, 'Lost', 1, 'metadata_no_match', NULL),
                (5, 'Locked', 1, 'soundcloud_drm_protected', NULL),
                (6, '100% Done', 0, NULL, NULL);\
             INSERT INTO artist_tracks (track_id, artist_id) VALUES (3, 1);",
        )
        .unwrap();
        let repo = DieselTrackRepository::new();
        let mut page = |group, search: Option<&str>, after, limit| {
            let page = repo
                .get_pending_page(&mut conn, group, search, after, limit)
                .unwrap();
            let ids: Vec<i32> = page.items.iter().filter_map(|t| t.id).collect();
            (ids, page.total)
        };

        // Reasons without a group of their own still show up somewhere.
        assert_eq!(
            page(ReviewGroup::Possible, None, None, 50),
            (vec![1, 2, 3], 3)
        );
        assert_eq!(page(ReviewGroup::NoMatch, None, None, 50), (vec![4], 1));
        assert_eq!(page(ReviewGroup::Blocked, None, None, 50), (vec![5], 1));
        assert_eq!(page(ReviewGroup::Possible, None, Some(1), 1), (vec![2], 3));
        // Title, artist, and album; `%` is a character, not a wildcard.
        assert_eq!(
            page(ReviewGroup::Possible, Some("100%"), None, 50).0,
            vec![1]
        );
        assert_eq!(
            page(ReviewGroup::Possible, Some("artem"), None, 50).0,
            vec![3]
        );
        assert_eq!(
            page(ReviewGroup::Possible, Some("night"), None, 50).0,
            vec![2]
        );

        // Only a track still waiting without a match moves.
        for id in [4, 5, 6] {
            repo.promote_to_possible_match(&mut conn, id).unwrap();
        }
        let counts = repo.count_pending_by_reason(&mut conn).unwrap();
        let count = |reason: &str| {
            counts
                .iter()
                .find(|(r, _)| r.as_deref() == Some(reason))
                .map_or(0, |(_, n)| *n)
        };
        assert_eq!(count(ReviewGroup::PARTIAL_MATCH), 2);
        assert_eq!(count(ReviewGroup::NO_MATCH), 0);
        assert_eq!(count(ReviewGroup::BLOCKED), 1);
    }
}
