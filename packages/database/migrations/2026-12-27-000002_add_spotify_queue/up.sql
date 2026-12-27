-- Songs to download from Spotify, a few every night. `track_id` is set when the
-- track is already in the library and only gets better audio. Lowest `rank` first.
CREATE TABLE spotify_queue (
    id INTEGER NOT NULL PRIMARY KEY AUTOINCREMENT,
    url TEXT NOT NULL UNIQUE,
    title TEXT NOT NULL,
    rank INTEGER NOT NULL,
    track_id INTEGER REFERENCES track (id) ON DELETE CASCADE,
    playlist_id INTEGER REFERENCES playlist (id) ON DELETE SET NULL,
    position INTEGER,
    tries INTEGER NOT NULL DEFAULT 0,
    try_after TIMESTAMP
);
-- One row. `plan`: the times drawn for `night`, as JSON. `failures`: errors in a row.
CREATE TABLE spotify_pace (
    id INTEGER NOT NULL PRIMARY KEY CHECK (id = 1),
    night TEXT NOT NULL DEFAULT '',
    plan TEXT NOT NULL DEFAULT '[]',
    failures INTEGER NOT NULL DEFAULT 0,
    resting_until TIMESTAMP,
    error TEXT
);
INSERT INTO spotify_pace (id) VALUES (1);
