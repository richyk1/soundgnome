-- Where tracks the user removed in Review came from. A playlist that still lists
-- them doesn't bring them back; downloading the link itself does.
CREATE TABLE removed_source (
    url TEXT NOT NULL PRIMARY KEY,
    title TEXT NOT NULL,
    removed_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP
);
