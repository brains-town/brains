-- Cues table
CREATE TABLE IF NOT EXISTS cues (
    id TEXT PRIMARY KEY,
    text TEXT NOT NULL UNIQUE,
    canonical INTEGER NOT NULL DEFAULT 1,
    confidence REAL NOT NULL DEFAULT 0.5,
    created_at INTEGER NOT NULL,
    last_accessed INTEGER NOT NULL,
    access_count INTEGER NOT NULL DEFAULT 0
);

CREATE UNIQUE INDEX IF NOT EXISTS idx_cues_text ON cues(text);
CREATE INDEX IF NOT EXISTS idx_cues_canonical ON cues(canonical) WHERE canonical = 1;

-- Cue aliases
CREATE TABLE IF NOT EXISTS cue_aliases (
    canonical_cue_id TEXT NOT NULL,
    alias TEXT NOT NULL,
    PRIMARY KEY (canonical_cue_id, alias),
    FOREIGN KEY (canonical_cue_id) REFERENCES cues(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_aliases_alias ON cue_aliases(alias);

-- Notes table
CREATE TABLE IF NOT EXISTS notes (
    id TEXT PRIMARY KEY,
    content TEXT NOT NULL,
    summary TEXT,
    context_id TEXT NOT NULL,
    location TEXT NOT NULL DEFAULT 'working',
    confidence REAL NOT NULL DEFAULT 0.5,
    metadata_json TEXT NOT NULL DEFAULT '{}',
    created_at INTEGER NOT NULL,
    updated_at INTEGER NOT NULL,
    last_accessed INTEGER NOT NULL,
    access_count INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_notes_context ON notes(context_id);
CREATE INDEX IF NOT EXISTS idx_notes_location ON notes(location);
CREATE INDEX IF NOT EXISTS idx_notes_confidence ON notes(confidence);

-- Cue-Note junction
CREATE TABLE IF NOT EXISTS cue_notes (
    cue_id TEXT NOT NULL,
    note_id TEXT NOT NULL,
    PRIMARY KEY (cue_id, note_id),
    FOREIGN KEY (cue_id) REFERENCES cues(id) ON DELETE CASCADE,
    FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_cue_notes_note ON cue_notes(note_id);

-- Edges table
CREATE TABLE IF NOT EXISTS edges (
    id TEXT PRIMARY KEY,
    from_id TEXT NOT NULL,
    to_id TEXT NOT NULL,
    from_type TEXT NOT NULL,
    to_type TEXT NOT NULL,
    edge_type TEXT NOT NULL,
    strength REAL NOT NULL DEFAULT 0.5,
    created_at INTEGER NOT NULL,
    last_reinforced INTEGER NOT NULL,
    access_count INTEGER NOT NULL DEFAULT 0
);

CREATE INDEX IF NOT EXISTS idx_edges_from ON edges(from_id, from_type);
CREATE INDEX IF NOT EXISTS idx_edges_to ON edges(to_id, to_type);

-- Evidence table
CREATE TABLE IF NOT EXISTS evidence (
    id TEXT PRIMARY KEY,
    note_id TEXT NOT NULL,
    kind TEXT NOT NULL,
    reference TEXT NOT NULL,
    content_hash TEXT,
    validated INTEGER NOT NULL DEFAULT 0,
    last_checked INTEGER,
    validation_failures INTEGER NOT NULL DEFAULT 0,
    FOREIGN KEY (note_id) REFERENCES notes(id) ON DELETE CASCADE
);

CREATE INDEX IF NOT EXISTS idx_evidence_note ON evidence(note_id);

-- Schema version
CREATE TABLE IF NOT EXISTS schema_version (
    version INTEGER PRIMARY KEY,
    applied_at TEXT NOT NULL
);
