PRAGMA secure_delete=ON;
PRAGMA trusted_schema=OFF;
CREATE TABLE IF NOT EXISTS settings (
    singleton INTEGER PRIMARY KEY CHECK(singleton=1),
    persist INTEGER NOT NULL DEFAULT 0,
    mcp INTEGER NOT NULL DEFAULT 0 CHECK(mcp<=persist),
    seq INTEGER NOT NULL DEFAULT 0,
    semantic INTEGER NOT NULL DEFAULT 0 CHECK(semantic<=persist)
);
INSERT OR IGNORE INTO settings(singleton) VALUES(1);
CREATE TABLE IF NOT EXISTS clips(
    id INTEGER PRIMARY KEY,
    kind TEXT NOT NULL CHECK(kind IN ('text','image','shot')),
    copied INTEGER NOT NULL,
    body TEXT,
    png BLOB,
    info TEXT NOT NULL,
    thumb TEXT,
    favorite INTEGER NOT NULL,
    shared INTEGER NOT NULL DEFAULT 0,
    embedding BLOB CHECK(embedding IS NULL OR length(embedding)=2048)
);
CREATE VIEW IF NOT EXISTS published AS
SELECT id,kind,copied,body,favorite,embedding FROM clips
WHERE shared=1 AND length(body)>0 AND EXISTS
(SELECT 1 FROM settings WHERE singleton=1 AND persist=1 AND mcp=1);
CREATE INDEX IF NOT EXISTS pending_embeddings ON clips(copied DESC,id DESC)
WHERE embedding IS NULL AND length(body)>0;
