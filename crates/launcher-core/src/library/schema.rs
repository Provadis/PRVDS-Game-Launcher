//! The structure of the database and how older ones are brought up to date.

pub(super) const MIGRATIONS: &[&str] = &[
    r#"
CREATE TABLE games (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    platform TEXT NOT NULL,
    platform_id TEXT,
    shortcut_path TEXT NOT NULL,
    original_path TEXT,
    journal_id TEXT,
    launch_target TEXT,
    install_dir TEXT,
    process_exe TEXT,
    cover_path TEXT,
    hero_path TEXT,
    added_at INTEGER NOT NULL,
    last_played INTEGER,
    play_count INTEGER NOT NULL DEFAULT 0,
    playtime_secs INTEGER NOT NULL DEFAULT 0,
    favorite INTEGER NOT NULL DEFAULT 0,
    hidden INTEGER NOT NULL DEFAULT 0,
    genre TEXT,
    release_year INTEGER,
    developer TEXT,
    summary TEXT
);
CREATE TABLE tags (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL UNIQUE COLLATE NOCASE
);
CREATE TABLE game_tags (
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    tag_id INTEGER NOT NULL REFERENCES tags(id) ON DELETE CASCADE,
    PRIMARY KEY (game_id, tag_id)
);
CREATE TABLE collections (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE collection_games (
    collection_id INTEGER NOT NULL REFERENCES collections(id) ON DELETE CASCADE,
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    PRIMARY KEY (collection_id, game_id)
);
CREATE TABLE views (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    definition TEXT NOT NULL,
    position INTEGER NOT NULL DEFAULT 0
);
CREATE TABLE sessions (
    id INTEGER PRIMARY KEY,
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    started_at INTEGER NOT NULL,
    ended_at INTEGER NOT NULL,
    duration_secs INTEGER NOT NULL
);
CREATE INDEX sessions_game ON sessions(game_id, started_at);
"#,
    // 0.4: games read straight from the launchers.
    r#"
ALTER TABLE games ADD COLUMN launch_args TEXT;
ALTER TABLE games ADD COLUMN source TEXT NOT NULL DEFAULT 'desktop';
ALTER TABLE games ADD COLUMN installed INTEGER NOT NULL DEFAULT 1;
"#,
    // 0.5: boards (hand-arranged views), stored as one JSON layout each.
    r#"
CREATE TABLE boards (
    id INTEGER PRIMARY KEY,
    name TEXT NOT NULL,
    layout TEXT NOT NULL DEFAULT '{}',
    position INTEGER NOT NULL DEFAULT 0
);
"#,
    // 0.6: links and programs to open before a game.
    r#"
CREATE TABLE bookmarks (
    id INTEGER PRIMARY KEY,
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    name TEXT NOT NULL,
    kind TEXT NOT NULL,
    target TEXT NOT NULL,
    args TEXT,
    enabled INTEGER NOT NULL DEFAULT 1
);
CREATE INDEX bookmarks_game ON bookmarks(game_id);
ALTER TABLE games ADD COLUMN launch_with_bookmarks INTEGER NOT NULL DEFAULT 0;
"#,
    // 0.6: current and earlier covers and hero images.
    r#"
CREATE TABLE art (
    id INTEGER PRIMARY KEY,
    game_id INTEGER NOT NULL REFERENCES games(id) ON DELETE CASCADE,
    kind TEXT NOT NULL,
    path TEXT NOT NULL,
    source TEXT,
    url TEXT,
    etag TEXT,
    chosen INTEGER NOT NULL DEFAULT 0,
    replaced_at INTEGER
);
CREATE INDEX art_game ON art(game_id, kind);
INSERT INTO art (game_id, kind, path) SELECT id, 'cover', cover_path FROM games WHERE cover_path IS NOT NULL;
INSERT INTO art (game_id, kind, path) SELECT id, 'hero', hero_path FROM games WHERE hero_path IS NOT NULL;
ALTER TABLE games ADD COLUMN art_checked_at INTEGER;
"#,
    // 0.6: the user's own game folders and corrected services.
    r#"
CREATE TABLE game_folders (
    id INTEGER PRIMARY KEY,
    path TEXT NOT NULL,
    platform TEXT
);
CREATE TABLE folder_choices (
    game TEXT PRIMARY KEY,
    platform TEXT,
    exe TEXT
);
ALTER TABLE games ADD COLUMN store_platform TEXT;
"#,
    // 0.6: the interface's settings, so they are part of a backup.
    r#"
CREATE TABLE settings (
    key TEXT PRIMARY KEY,
    value TEXT NOT NULL
);
"#,
    // 0.6: sessions are saved while they run; at most one per game is open.
    r#"
ALTER TABLE sessions ADD COLUMN open INTEGER NOT NULL DEFAULT 0;
CREATE UNIQUE INDEX sessions_open ON sessions(game_id) WHERE open;
"#,
    // 0.6: how far the user is with a game, and notes.
    r#"
ALTER TABLE games ADD COLUMN status TEXT NOT NULL DEFAULT 'none';
ALTER TABLE games ADD COLUMN notes TEXT NOT NULL DEFAULT '';
"#,
    // 0.6: how much space a game takes. Void once it moves, due once it is back.
    r#"
ALTER TABLE games ADD COLUMN size_bytes INTEGER;
ALTER TABLE games ADD COLUMN size_checked_at INTEGER;
CREATE TRIGGER games_moved AFTER UPDATE OF install_dir ON games
WHEN old.install_dir IS NOT new.install_dir
BEGIN
    UPDATE games SET size_bytes = NULL, size_checked_at = NULL WHERE id = new.id;
END;
CREATE TRIGGER games_back AFTER UPDATE OF installed ON games
WHEN new.installed AND NOT old.installed
BEGIN
    UPDATE games SET size_checked_at = NULL WHERE id = new.id;
END;
"#,
    // 0.6: games whose shortcut went back to the desktop. They are kept out of
    // sight, so the next import finds their playtime and places on boards.
    r#"
ALTER TABLE games ADD COLUMN away_since INTEGER;
"#,
];
