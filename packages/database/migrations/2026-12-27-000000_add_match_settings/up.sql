-- One row. `auto_approve_from`: matches at least this certain (0 to 1) are
-- approved without asking. NULL turns it off.
CREATE TABLE match_settings (
    id INTEGER NOT NULL PRIMARY KEY CHECK (id = 1),
    auto_approve_from DOUBLE
);
INSERT INTO match_settings (id) VALUES (1);
