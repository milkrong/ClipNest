use crate::history::{Content, Entry, History, BUDGET};
use anyhow::{anyhow, ensure, Result};
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

pub fn home() -> Result<PathBuf> {
    Ok(dirs::data_local_dir()
        .ok_or_else(|| anyhow!("未找到应用数据目录"))?
        .join("local.clipnest.tauri"))
}
pub const FILE: &str = "clips.sqlite3";

fn open(file: &Path, flags: OpenFlags) -> Result<Connection> {
    static INIT: std::sync::OnceLock<i32> = std::sync::OnceLock::new();
    // sqlite-vec exposes its C entry point as an untyped function in the Rust bindings.
    let rc = INIT.get_or_init(|| unsafe {
        #[allow(clippy::missing_transmute_annotations)]
        rusqlite::ffi::sqlite3_auto_extension(Some(std::mem::transmute(
            sqlite_vec::sqlite3_vec_init as *const (),
        )))
    });
    ensure!(*rc == 0, "无法注册 sqlite-vec");
    let conn = Connection::open_with_flags(file, flags | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(std::time::Duration::from_secs(2))?;
    conn.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA temp_store=MEMORY;")?;
    Ok(conn)
}

pub(crate) struct Store {
    conn: Connection,
    pub(crate) mcp: bool,
    pub(crate) semantic: bool,
}

impl Store {
    fn create(file: &Path) -> Result<Self> {
        let dir = file.parent().ok_or_else(|| anyhow!("目录不可用"))?;
        std::fs::create_dir_all(dir)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            if !file.exists() {
                std::fs::OpenOptions::new()
                    .create_new(true)
                    .write(true)
                    .mode(0o600)
                    .open(file)?;
            }
        }
        let conn = open(
            file,
            OpenFlags::SQLITE_OPEN_READ_WRITE | OpenFlags::SQLITE_OPEN_CREATE,
        )?;
        conn.execute_batch(include_str!("schema.sql"))?;
        Ok(Self {
            conn,
            mcp: false,
            semantic: false,
        })
    }
    fn write(
        &mut self,
        previous: &[Entry],
        entries: &[Entry],
        next: u64,
        enabled: bool,
    ) -> Result<()> {
        let tx = self.conn.transaction()?;
        tx.execute(
            "UPDATE settings SET seq=max(seq,?1),persist=?2,mcp=?3,semantic=?4 WHERE singleton=1",
            params![next, enabled, enabled && self.mcp, enabled && self.semantic],
        )?;
        let keep = entries.iter().map(|e| e.id).collect::<Vec<_>>();
        tx.execute(
            "DELETE FROM clips WHERE id NOT IN (SELECT value FROM json_each(?1))",
            [serde_json::to_string(&keep)?],
        )?;
        {
            let mut touch=tx.prepare("UPDATE clips SET kind=?2,copied=?3,body=?4,favorite=?5,shared=?6,embedding=CASE WHEN body IS ?4 THEN embedding END WHERE id=?1")?;
            let mut add=tx.prepare("INSERT INTO clips(id,kind,copied,body,favorite,shared,png,thumb,info) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)")?;
            for entry in entries {
                // Immutable payloads keep their ID. Avoid rewriting unchanged PNG blobs.
                if previous.iter().any(|old| {
                    old.id == entry.id
                        && old.time == entry.time
                        && old.kind == entry.kind
                        && old.text == entry.text
                        && old.favorite == entry.favorite
                        && old.shared == entry.shared
                }) {
                    continue;
                }
                if touch.execute(params![
                    entry.id,
                    entry.kind,
                    entry.time,
                    entry.text,
                    entry.favorite,
                    entry.shared
                ])? == 0
                {
                    let png = match entry.content.as_ref() {
                        Content::Png(data) => Some(data),
                        _ => None,
                    };
                    add.execute(params![
                        entry.id,
                        entry.kind,
                        entry.time,
                        entry.text,
                        entry.favorite,
                        entry.shared,
                        png,
                        entry.thumb,
                        entry.info
                    ])?;
                }
            }
        }
        if !self.semantic {
            tx.execute(
                "UPDATE clips SET embedding=NULL WHERE embedding IS NOT NULL",
                [],
            )?;
        }
        tx.commit()?;
        Ok(())
    }
}

fn reason(e: impl std::fmt::Display) -> String {
    format!("本地历史操作失败：{e}")
}
impl History {
    pub fn restore(file: &Path) -> Result<Self> {
        let mut h = Self::default();
        if !file.try_exists()? {
            return Ok(h);
        }
        let mut db = Store::create(file)?;
        let (active, mcp, seq, semantic): (bool, bool, u64, bool) = db.conn.query_row(
            "SELECT persist,mcp,seq,semantic FROM settings WHERE singleton=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
        )?;
        h.next = seq;
        if !active {
            return Ok(h);
        }
        db.mcp = mcp;
        db.semantic = semantic;
        {
            let mut st=db.conn.prepare("SELECT id,kind,copied,body,png,info,thumb,favorite,shared FROM clips ORDER BY copied DESC,id DESC LIMIT 51")?;
            let mut rows = st.query([])?;
            let mut bytes = 0;
            while let Some(r) = rows.next()? {
                let kind = match r.get::<_, String>(1)?.as_str() {
                    "text" => "text",
                    "shot" => "shot",
                    "image" => "image",
                    _ => return Err(anyhow!("记录类型损坏")),
                };
                let text: Option<String> = r.get(3)?;
                let value = if kind == "text" {
                    Content::Text(text.clone().unwrap_or_default())
                } else {
                    Content::Png(r.get(4)?)
                };
                bytes += value.bytes().len();
                ensure!(
                    value.valid() && bytes <= BUDGET && h.items.len() < 50,
                    "历史记录损坏或超限"
                );
                h.items.push(Entry {
                    id: r.get(0)?,
                    kind,
                    time: r.get(2)?,
                    text,
                    content: Arc::new(value),
                    info: r.get(5)?,
                    thumb: r.get(6)?,
                    favorite: r.get(7)?,
                    shared: mcp && r.get(8)?,
                });
            }
        }
        h.store = Some(db);
        Ok(h)
    }
    pub fn persistent(&self) -> bool {
        self.store.is_some()
    }
    pub fn mcp(&self) -> bool {
        self.store.as_ref().is_some_and(|db| db.mcp)
    }
    pub fn semantic(&self) -> bool {
        self.store.as_ref().is_some_and(|db| db.semantic)
    }
    pub fn persist(&mut self, file: &Path, on: bool) -> Result<(), String> {
        if on == self.persistent() {
            return Ok(());
        }
        if on {
            let mut db = Store::create(file).map_err(reason)?;
            let previous: u64 = db
                .conn
                .query_row(
                    "SELECT seq FROM settings WHERE singleton=1 AND persist=0",
                    [],
                    |r| r.get(0),
                )
                .map_err(reason)?;
            if previous > self.next {
                return Err("历史已变更，请重启应用".into());
            }
            db.write(&[], &self.items, self.next, true)
                .map_err(reason)?;
            self.store = Some(db);
        } else if let Some(db) = &mut self.store {
            db.write(&self.items, &[], self.next, false)
                .map_err(reason)?;
            self.store = None;
            for e in &mut self.items {
                e.shared = false;
            }
        }
        Ok(())
    }
    pub(crate) fn commit(&mut self, items: Vec<Entry>) -> Result<(), String> {
        if let Some(db) = &mut self.store {
            db.write(&self.items, &items, self.next, true)
                .map_err(reason)?;
        }
        self.items = items;
        Ok(())
    }
    pub fn clear(&mut self) -> Result<(), String> {
        self.commit(vec![])
    }
    pub fn remove(&mut self, id: u64) -> Result<(), String> {
        let mut entries = self.items.clone();
        entries.retain(|e| e.id != id);
        self.commit(entries)
    }
    pub fn allow_mcp(&mut self, on: bool) -> Result<(), String> {
        let db = self.store.as_mut().ok_or("请先开启本地保存")?;
        let old = db.mcp;
        db.mcp = on;
        let mut items = self.items.clone();
        if !on {
            for e in &mut items {
                e.shared = false;
            }
        }
        if let Err(err) = db.write(&self.items, &items, self.next, true) {
            db.mcp = old;
            return Err(reason(err));
        }
        self.items = items;
        Ok(())
    }
    pub fn allow_semantic(&mut self, on: bool) -> Result<(), String> {
        let db = self.store.as_mut().ok_or("请先开启本地保存")?;
        let old = db.semantic;
        db.semantic = on;
        if let Err(err) = db.write(&self.items, &self.items, self.next, true) {
            db.semantic = old;
            return Err(reason(err));
        }
        Ok(())
    }
    pub fn favorite(&mut self, id: u64, on: bool) -> Result<(), String> {
        let mut items = self.items.clone();
        items
            .iter_mut()
            .find(|e| e.id == id)
            .ok_or("条目已移除")?
            .favorite = on;
        self.commit(items)
    }
    pub fn share(&mut self, id: u64, on: bool) -> Result<(), String> {
        if !self.mcp() {
            return Err("请先开启 MCP".into());
        }
        let mut items = self.items.clone();
        let item = items.iter_mut().find(|e| e.id == id).ok_or("条目已移除")?;
        if on && item.text.as_deref().unwrap_or("").trim().is_empty() {
            return Err("没有可共享的文字".into());
        }
        item.shared = on;
        self.commit(items)
    }
}

#[derive(Debug, Serialize)]
pub struct Hit {
    pub id: u64,
    pub kind: String,
    pub time: u64,
    pub text: String,
    pub favorite: bool,
}
fn hit(row: &rusqlite::Row) -> rusqlite::Result<Hit> {
    Ok(Hit {
        id: row.get(0)?,
        kind: row.get(1)?,
        time: row.get(2)?,
        text: row.get(3)?,
        favorite: row.get(4)?,
    })
}
pub struct Reader(Connection);
impl Reader {
    pub fn open(file: &Path) -> Result<Self> {
        let conn = open(file, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
        conn.execute_batch("PRAGMA query_only=ON")?;
        Ok(Self(conn))
    }
    pub fn enabled(&self) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT mcp AND persist FROM settings WHERE singleton=1",
            [],
            |r| r.get(0),
        )?)
    }
    pub fn recent(&self, favorites: bool, limit: u32) -> Result<Vec<Hit>> {
        let mut st=self.0.prepare("SELECT id,kind,copied,substr(body,1,500),favorite FROM published WHERE (?1=0 OR favorite=1) ORDER BY copied DESC,id DESC LIMIT ?2")?;
        let rows = st.query_map(params![favorites, limit.clamp(1, 20)], hit)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn get(&self, id: u64) -> Result<Hit> {
        Ok(self.0.query_row(
            "SELECT id,kind,copied,body,favorite FROM published WHERE id=?1",
            [id],
            hit,
        )?)
    }
}

impl History {
    pub fn pending(&self) -> Result<Option<(u64, String)>> {
        use rusqlite::OptionalExtension;
        let Some(db) = self.store.as_ref().filter(|db| db.semantic) else {
            return Ok(None);
        };
        Ok(db.conn.query_row("SELECT id,body FROM clips WHERE embedding IS NULL AND length(body)>0 ORDER BY copied DESC,id DESC LIMIT 1",[],|r|Ok((r.get(0)?,r.get(1)?))).optional()?)
    }
    pub fn vector(&self, id: u64, text: &str, vector: &[u8]) -> Result<()> {
        if let Some(db) = self.store.as_ref().filter(|db| db.semantic) {
            db.conn.execute(
                "UPDATE clips SET embedding=?1 WHERE id=?2 AND body=?3 AND embedding IS NULL",
                params![vector, id, text],
            )?;
        }
        Ok(())
    }
    pub fn ranked_ids(&self, query: &str, vector: &[u8]) -> Result<Vec<u64>> {
        let db = self
            .store
            .as_ref()
            .filter(|db| db.semantic)
            .ok_or_else(|| anyhow!("语义检索未开启"))?;
        Ok(
            rank(&db.conn, Scope::Desktop, query, false, 50, Some(vector))?
                .into_iter()
                .map(|h| h.id)
                .collect(),
        )
    }
}
impl Reader {
    pub fn semantic_enabled(&self) -> Result<bool> {
        Ok(self.0.query_row(
            "SELECT persist AND mcp AND semantic FROM settings WHERE singleton=1",
            [],
            |r| r.get(0),
        )?)
    }
    pub fn search(
        &self,
        query: &str,
        shots: bool,
        limit: u32,
        vector: Option<&[u8]>,
    ) -> Result<Vec<Hit>> {
        rank(
            &self.0,
            Scope::Published,
            query,
            shots,
            limit.clamp(1, 20),
            vector,
        )
    }
}
enum Scope {
    Desktop,
    Published,
}
// At most 50 rows: scan the authorized set directly, without a second persistent index.
fn rank(
    conn: &Connection,
    scope: Scope,
    query: &str,
    shots: bool,
    limit: u32,
    vector: Option<&[u8]>,
) -> Result<Vec<Hit>> {
    let source = match scope {
        Scope::Published => "published",
        Scope::Desktop => "clips",
    };
    let sql = format!(
        "WITH candidates AS MATERIALIZED (
        SELECT id,kind,copied,substr(body,1,500) AS excerpt,favorite,
            instr(lower(body),lower(?1))>0 AS literal,
            CASE WHEN ?2 IS NOT NULL AND embedding IS NOT NULL
                 THEN vec_distance_cosine(embedding,?2) END AS distance
        FROM {source} WHERE (?3=0 OR kind='shot') AND length(body)>0)
        SELECT id,kind,copied,excerpt,favorite FROM candidates
        WHERE literal OR distance<=0.65
        ORDER BY literal DESC,distance ASC NULLS LAST,copied DESC,id DESC LIMIT ?4"
    );
    let mut st = conn.prepare(&sql)?;
    let rows = st.query_map(params![query, vector, shots, limit], hit)?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

impl History {
    pub fn pending_count(&self) -> Result<usize> {
        let Some(db) = self.store.as_ref().filter(|db| db.semantic) else {
            return Ok(0);
        };
        Ok(db.conn.query_row(
            "SELECT count(*) FROM clips WHERE embedding IS NULL AND length(body)>0",
            [],
            |r| r.get(0),
        )?)
    }
}

#[cfg(test)]
include!("memory_tests.rs");
