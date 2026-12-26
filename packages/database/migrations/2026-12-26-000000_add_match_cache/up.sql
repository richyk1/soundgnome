-- Metadata matches found for tracks waiting in Review, so each track is looked
-- up once instead of on every visit. `lookup_key` fingerprints what the lookup
-- depended on (the track's details and the enabled providers): when it no
-- longer matches, the row is stale and the track is looked up again.
CREATE TABLE match_cache (
    track_id INTEGER NOT NULL PRIMARY KEY,
    lookup_key TEXT NOT NULL,
    candidates TEXT NOT NULL,
    checked_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);
