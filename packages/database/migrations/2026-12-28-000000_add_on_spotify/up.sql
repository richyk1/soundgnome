-- What Spotify has of a track in review, found by its sound. `found` is the track there as
-- JSON, or nothing when it doesn't have it.
CREATE TABLE on_spotify (
    track_id INTEGER NOT NULL PRIMARY KEY REFERENCES track (id) ON DELETE CASCADE,
    found TEXT,
    checked_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);

-- Blocked songs were looked for with signs that Spotify's search can't handle. Once more.
DELETE FROM match_cache
WHERE candidates = '[]'
    AND track_id IN (SELECT id FROM track WHERE needs_validation = 1 AND file_path IS NULL);
