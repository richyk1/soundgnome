-- What looking for the artist's own free download of a SoundCloud track gave. `outcome`:
--   offered     a better file waits in `file_name` for the user's answer
--   accepted, declined
--   no_link     the track page has none
--   unavailable the page wants an email address or a login, or has no audio file
--   not_better  it has nothing better, or another song
--   failed
CREATE TABLE free_version (
    track_id INTEGER NOT NULL PRIMARY KEY REFERENCES track (id) ON DELETE CASCADE,
    outcome TEXT NOT NULL,
    url TEXT,
    file_name TEXT,
    same_recording BOOLEAN NOT NULL DEFAULT 1,
    checked_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);
