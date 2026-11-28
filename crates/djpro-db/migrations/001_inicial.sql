-- Esquema inicial (spec §17). Datas em segundos Unix (UTC). Valores livres em JSON (texto).

CREATE TABLE source (
    id            INTEGER PRIMARY KEY,
    root_path     TEXT NOT NULL,
    volume_id     TEXT,
    last_seen_at  INTEGER
);

CREATE TABLE genre (
    id          INTEGER PRIMARY KEY,
    name        TEXT NOT NULL UNIQUE COLLATE NOCASE,
    parent_id   INTEGER REFERENCES genre(id) ON DELETE SET NULL,
    color       TEXT NOT NULL DEFAULT '#8A90A0',
    favorite    INTEGER NOT NULL DEFAULT 0,
    sort_order  INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE genre_alias (
    genre_id  INTEGER NOT NULL REFERENCES genre(id) ON DELETE CASCADE,
    alias     TEXT NOT NULL UNIQUE COLLATE NOCASE
);

CREATE TABLE artwork (
    id          INTEGER PRIMARY KEY,
    hash        TEXT NOT NULL UNIQUE,
    width       INTEGER,
    height      INTEGER,
    mime        TEXT,
    thumb_path  TEXT
);

-- Gravação: a mesma música em um ou mais arquivos (spec §7.4).
CREATE TABLE recording (
    id                     INTEGER PRIMARY KEY,
    canonical_duration_ms  INTEGER,
    reference_track_id     INTEGER,
    created_at             INTEGER NOT NULL
);

CREATE TABLE track (
    id             INTEGER PRIMARY KEY,
    source_id      INTEGER REFERENCES source(id) ON DELETE SET NULL,
    rel_path       TEXT NOT NULL,
    quick_hash     TEXT,
    file_size      INTEGER,
    mtime          INTEGER,
    format         TEXT NOT NULL,
    codec          TEXT,
    bitrate        INTEGER,
    sample_rate    INTEGER,
    bit_depth      INTEGER,
    channels       INTEGER,
    duration_ms    INTEGER,
    title          TEXT,
    artist         TEXT,
    album          TEXT,
    version        TEXT,
    label          TEXT,
    year           INTEGER,
    comment        TEXT,
    genre_id       INTEGER REFERENCES genre(id) ON DELETE SET NULL,
    rating         INTEGER NOT NULL DEFAULT 0 CHECK (rating BETWEEN 0 AND 5),
    bpm            REAL,
    musical_key    TEXT,
    energy         INTEGER,
    lufs           REAL,
    artwork_id     INTEGER REFERENCES artwork(id) ON DELETE SET NULL,
    status         TEXT NOT NULL DEFAULT 'ok' CHECK (status IN ('ok', 'missing', 'corrupt', 'to_review')),
    derived_from   INTEGER REFERENCES track(id) ON DELETE SET NULL,
    dirty          INTEGER NOT NULL DEFAULT 0,
    created_at     INTEGER NOT NULL,
    updated_at     INTEGER NOT NULL,
    UNIQUE (source_id, rel_path)
);
CREATE INDEX track_quick_hash ON track(quick_hash);
CREATE INDEX track_genre ON track(genre_id);
CREATE INDEX track_bpm ON track(bpm);
CREATE INDEX track_rating ON track(rating);

CREATE TABLE track_recording (
    track_id           INTEGER PRIMARY KEY REFERENCES track(id) ON DELETE CASCADE,
    recording_id       INTEGER NOT NULL REFERENCES recording(id) ON DELETE CASCADE,
    offset_ms          INTEGER NOT NULL DEFAULT 0,
    offset_confidence  REAL,
    offset_method      TEXT CHECK (offset_method IN ('fingerprint', 'xcorr', 'manual'))
);
CREATE INDEX track_recording_rec ON track_recording(recording_id);

CREATE TABLE track_signature (
    track_id                 INTEGER PRIMARY KEY REFERENCES track(id) ON DELETE CASCADE,
    module_version           TEXT NOT NULL,
    file_hash                TEXT,
    audio_hash               TEXT,
    fingerprint              BLOB,
    fingerprint_duration_ms  INTEGER,
    computed_at              INTEGER NOT NULL
);
CREATE INDEX track_signature_file ON track_signature(file_hash);
CREATE INDEX track_signature_audio ON track_signature(audio_hash);

CREATE TABLE track_embedding (
    track_id       INTEGER NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    model_id       TEXT NOT NULL,
    model_version  TEXT NOT NULL,
    vector         BLOB NOT NULL,
    features_json  TEXT,
    PRIMARY KEY (track_id, model_id)
);

-- Cues ligados à gravação, em ms da linha do tempo canônica (spec §10.7.3).
CREATE TABLE cue (
    id            INTEGER PRIMARY KEY,
    recording_id  INTEGER NOT NULL REFERENCES recording(id) ON DELETE CASCADE,
    kind          TEXT NOT NULL CHECK (kind IN ('hot', 'memory', 'loop')),
    slot          TEXT CHECK (slot IS NULL OR slot IN ('A','B','C','D','E','F','G','H')),
    position_ms   INTEGER NOT NULL,
    length_ms     INTEGER,
    label         TEXT,
    color         TEXT,
    origin        TEXT NOT NULL,
    state         TEXT NOT NULL DEFAULT 'active' CHECK (state IN ('active', 'suggested'))
);
CREATE INDEX cue_recording ON cue(recording_id);

CREATE TABLE beatgrid (
    recording_id   INTEGER PRIMARY KEY REFERENCES recording(id) ON DELETE CASCADE,
    first_beat_ms  INTEGER NOT NULL,
    bpm            REAL NOT NULL,
    markers_json   TEXT
);

CREATE TABLE suggestion (
    id                 INTEGER PRIMARY KEY,
    track_id           INTEGER NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    module_id          TEXT NOT NULL,
    module_version     TEXT NOT NULL,
    field              TEXT NOT NULL,
    value_json         TEXT NOT NULL,
    confidence         REAL NOT NULL,
    alternatives_json  TEXT,
    state              TEXT NOT NULL DEFAULT 'pending' CHECK (state IN ('pending', 'accepted', 'rejected')),
    created_at         INTEGER NOT NULL
);
CREATE INDEX suggestion_track ON suggestion(track_id, state);

CREATE TABLE analysis_artifact (
    track_id        INTEGER NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    module_id       TEXT NOT NULL,
    module_version  TEXT NOT NULL,
    kind            TEXT NOT NULL,
    blob            BLOB NOT NULL,
    PRIMARY KEY (track_id, module_id, kind)
);

CREATE TABLE playlist (
    id           INTEGER PRIMARY KEY,
    name         TEXT NOT NULL,
    parent_id    INTEGER REFERENCES playlist(id) ON DELETE CASCADE,
    smart_query  TEXT
);

CREATE TABLE playlist_track (
    playlist_id  INTEGER NOT NULL REFERENCES playlist(id) ON DELETE CASCADE,
    track_id     INTEGER NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    position     INTEGER NOT NULL,
    PRIMARY KEY (playlist_id, position)
);

-- Histórico (spec §4.4).
CREATE TABLE history_action (
    id                     INTEGER PRIMARY KEY,
    at                     INTEGER NOT NULL,
    kind                   TEXT NOT NULL,
    description_key        TEXT NOT NULL,
    description_args_json  TEXT,
    origin                 TEXT NOT NULL,
    screen                 TEXT,
    undone_at              INTEGER,
    parent_action_id       INTEGER REFERENCES history_action(id)
);
CREATE INDEX history_action_at ON history_action(at);

CREATE TABLE change_log (
    id         INTEGER PRIMARY KEY,
    action_id  INTEGER NOT NULL REFERENCES history_action(id) ON DELETE CASCADE,
    entity     TEXT NOT NULL,
    entity_id  INTEGER NOT NULL,
    field      TEXT NOT NULL,
    old_value  TEXT,
    new_value  TEXT
);
CREATE INDEX change_log_entity ON change_log(entity, entity_id);

CREATE TABLE file_op (
    id            INTEGER PRIMARY KEY,
    action_id     INTEGER NOT NULL REFERENCES history_action(id) ON DELETE CASCADE,
    op            TEXT NOT NULL CHECK (op IN ('create', 'copy', 'move', 'rename', 'trash', 'replace')),
    src_path      TEXT,
    dst_path      TEXT,
    content_hash  TEXT,
    backup_path   TEXT,
    state         TEXT NOT NULL CHECK (state IN ('planned', 'done', 'reverted', 'failed')),
    at            INTEGER NOT NULL
);

CREATE TABLE original_tags (
    track_id   INTEGER PRIMARY KEY REFERENCES track(id) ON DELETE CASCADE,
    tags_blob  BLOB NOT NULL
);

CREATE TABLE duplicate_group (
    id                  INTEGER PRIMARY KEY,
    level               TEXT NOT NULL CHECK (level IN ('identical', 'same_audio', 'same_song', 'version')),
    status              TEXT NOT NULL DEFAULT 'open' CHECK (status IN ('open', 'resolved', 'ignored')),
    kept_track_id       INTEGER REFERENCES track(id) ON DELETE SET NULL,
    resolved_action_id  INTEGER REFERENCES history_action(id)
);

CREATE TABLE duplicate_member (
    group_id     INTEGER NOT NULL REFERENCES duplicate_group(id) ON DELETE CASCADE,
    track_id     INTEGER NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    match_score  REAL,
    PRIMARY KEY (group_id, track_id)
);

CREATE TABLE job (
    id            INTEGER PRIMARY KEY,
    kind          TEXT NOT NULL,
    payload_json  TEXT NOT NULL,
    state         TEXT NOT NULL,
    progress      REAL NOT NULL DEFAULT 0,
    created_at    INTEGER NOT NULL,
    updated_at    INTEGER NOT NULL
);

CREATE TABLE external_ref (
    track_id     INTEGER NOT NULL REFERENCES track(id) ON DELETE CASCADE,
    software     TEXT NOT NULL,
    external_id  TEXT,
    path         TEXT,
    PRIMARY KEY (track_id, software)
);

-- Busca textual (spec §10.1).
CREATE VIRTUAL TABLE track_fts USING fts5(
    title, artist, album, comment,
    content = 'track', content_rowid = 'id'
);
CREATE TRIGGER track_fts_ai AFTER INSERT ON track BEGIN
    INSERT INTO track_fts(rowid, title, artist, album, comment)
    VALUES (new.id, new.title, new.artist, new.album, new.comment);
END;
CREATE TRIGGER track_fts_ad AFTER DELETE ON track BEGIN
    INSERT INTO track_fts(track_fts, rowid, title, artist, album, comment)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.comment);
END;
CREATE TRIGGER track_fts_au AFTER UPDATE ON track BEGIN
    INSERT INTO track_fts(track_fts, rowid, title, artist, album, comment)
    VALUES ('delete', old.id, old.title, old.artist, old.album, old.comment);
    INSERT INTO track_fts(rowid, title, artist, album, comment)
    VALUES (new.id, new.title, new.artist, new.album, new.comment);
END;
