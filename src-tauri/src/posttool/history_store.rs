//! Project-scoped sent history lives in one relocatable, encrypted database.
use super::{copy, err, projects, root, storage};
use crate::secret_box;
use rusqlite::{params, Connection, OpenFlags, OptionalExtension, TransactionBehavior};
use serde::Serialize;
use serde_json::Value;
use std::{
    fs,
    path::{Path, PathBuf},
    time::Duration,
};
use tauri::AppHandle;

const DATABASE: &str = "posttool-history.sqlite3";
const KEY: &str = "posttool-history-key";
// SQLite application_id "PTHS" identifies files owned by this feature.
const APPLICATION_ID: i64 = 0x50544853;
const HISTORY_KINDS: &str = "kind IN ('history','imported_history')";

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HistoryLocation {
    directory: String,
    default_directory: String,
    custom: bool,
}

pub(super) fn database(dir: &Path) -> Result<Connection, String> {
    fs::create_dir_all(dir).map_err(err)?;
    let db = Connection::open(dir.join(DATABASE)).map_err(err)?;
    db.busy_timeout(Duration::from_secs(30)).map_err(err)?;
    let id: i64 = db
        .query_row("PRAGMA application_id", [], |r| r.get(0))
        .map_err(err)?;
    if id == APPLICATION_ID {
        return Ok(db);
    }
    let occupied: bool = db
        .query_row("SELECT EXISTS(SELECT 1 FROM sqlite_schema)", [], |r| {
            r.get(0)
        })
        .map_err(err)?;
    if id != 0 || occupied {
        return Err(format!(
            "所选目录中已有同名文件 {DATABASE}，请选择其他目录。"
        ));
    }
    // Use rollback journals: a relocation commits the source, destination and
    // location pointer together using SQLite's multi-database atomic commit.
    let store_id = uuid::Uuid::new_v4().to_string();
    let key = {
        let _lock = storage::STORE_LOCK.lock().unwrap();
        storage::named_key(dir, KEY)?
    };
    let (nonce, proof) = secret_box::seal(&key, store_id.as_bytes())?;
    db.execute_batch(&format!(
        "PRAGMA auto_vacuum=FULL; BEGIN IMMEDIATE;
        CREATE TABLE documents(project TEXT NOT NULL,id TEXT NOT NULL,kind TEXT NOT NULL,
            parent TEXT NOT NULL,name TEXT NOT NULL,method TEXT NOT NULL,url TEXT NOT NULL,
            updated INTEGER NOT NULL,payload BLOB NOT NULL,nonce BLOB NOT NULL,
            PRIMARY KEY(project,id));
        CREATE INDEX history_updated ON documents(project,updated DESC,id);
        CREATE INDEX history_kind_updated ON documents(project,kind,updated DESC);
        CREATE TABLE store_identity(id INTEGER PRIMARY KEY CHECK(id=1),uuid TEXT NOT NULL,
            nonce BLOB NOT NULL,proof BLOB NOT NULL);
        PRAGMA application_id={APPLICATION_ID};"
    ))
    .map_err(err)?;
    db.execute(
        "INSERT INTO store_identity VALUES(1,?1,?2,?3)",
        params![store_id, nonce, proof],
    )
    .map_err(err)?;
    db.execute_batch("COMMIT").map_err(err)?;
    Ok(db)
}

struct Identity {
    id: String,
    key: [u8; 32],
}

fn identity(dir: &Path) -> Result<Identity, String> {
    let db = database(dir)?;
    let (id, iv, proof): (String, Vec<u8>, Vec<u8>) = db
        .query_row(
            "SELECT uuid,nonce,proof FROM store_identity WHERE id=1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
        .map_err(err)?;
    let message = "历史数据库与加密密钥不匹配，请从同一份备份恢复数据库和密钥。";
    let key = storage::existing_key(dir, KEY).map_err(|_| message)?;
    if secret_box::open(&key, &iv, &proof).map_err(|_| message)? != id.as_bytes() {
        return Err(message.into());
    }
    Ok(Identity { id, key })
}

#[derive(Clone, Copy)]
pub(super) struct Project<'a> {
    pub directory: &'a Path,
    pub id: &'a str,
    pub key: [u8; 32],
}

impl<'a> Project<'a> {
    #[cfg(test)]
    pub fn default_project(directory: &'a Path) -> Self {
        Self {
            directory,
            id: projects::DEFAULT_ID,
            key: identity(directory).unwrap().key,
        }
    }
    pub fn get(&self, id: &str) -> Result<Value, String> {
        let (nonce, payload): (Vec<u8>, Vec<u8>) = database(self.directory)?
            .query_row(
                "SELECT nonce,payload FROM documents WHERE project=?1 AND id=?2",
                params![self.id, id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .optional()
            .map_err(err)?
            .ok_or("历史记录不存在")?;
        serde_json::from_slice(&secret_box::open(&self.key, &nonce, &payload)?).map_err(err)
    }

    pub fn put(&self, d: &storage::Document, bytes: &[u8]) -> Result<(), String> {
        let mut db = database(self.directory)?;
        let (nonce, payload) = secret_box::seal(&self.key, bytes)?;
        let tx = db
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(err)?;
        let now = chrono::Utc::now().timestamp_millis();
        tx.execute("INSERT INTO documents(project,id,kind,parent,name,method,url,updated,payload,nonce)
            VALUES(?1,?2,'history',?3,?4,?5,?6,?7,?8,?9)
            ON CONFLICT(project,id) DO UPDATE SET parent=excluded.parent,name=excluded.name,
            method=excluded.method,url=excluded.url,updated=excluded.updated,payload=excluded.payload,nonce=excluded.nonce",
            params![self.id,d.id,d.parent,d.name,d.method,d.url,now,payload,nonce]).map_err(err)?;
        tx.execute("DELETE FROM documents WHERE project=?1 AND kind='history' AND
            (updated<?2 OR id NOT IN (SELECT id FROM documents WHERE project=?1 AND kind='history' ORDER BY updated DESC,id LIMIT 1000))",
            params![self.id,now-30*86400*1000]).map_err(err)?;
        tx.commit().map_err(err)
    }

    pub fn list(
        &self,
        kind: &str,
        parent: Option<&str>,
        filter: &str,
        page: u32,
    ) -> Result<storage::Page, String> {
        let mut db = database(self.directory)?;
        let tx = db.transaction().map_err(err)?;
        let where_sql = r"WHERE project=?1 AND (kind=?2 OR ?2='history') AND (?3 IS NULL OR parent=?3)
            AND (name LIKE ?4 ESCAPE '\' OR url LIKE ?4 ESCAPE '\')";
        let total = tx
            .query_row(
                &format!("SELECT count(*) FROM documents {where_sql}"),
                params![self.id, kind, parent, filter],
                |r| r.get(0),
            )
            .map_err(err)?;
        let mut stmt = tx
            .prepare(&format!(
                "SELECT id,parent,name,method,url,updated FROM documents
            {where_sql} ORDER BY updated DESC,id LIMIT 100 OFFSET ?5"
            ))
            .map_err(err)?;
        let items = stmt
            .query_map(
                params![self.id, kind, parent, filter, i64::from(page) * 100],
                |r| {
                    Ok(storage::Document {
                        id: r.get(0)?,
                        kind: kind.to_owned(),
                        parent: r.get(1)?,
                        name: r.get(2)?,
                        method: r.get(3)?,
                        url: r.get(4)?,
                        updated: r.get(5)?,
                        payload: Value::Null,
                    })
                },
            )
            .map_err(err)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(err)?;
        Ok(storage::Page { items, total })
    }

    pub fn delete(&self, id: Option<&str>) -> Result<(), String> {
        database(self.directory)?
            .execute(
                "DELETE FROM documents WHERE project=?1 AND (?2 IS NULL OR id=?2)",
                params![self.id, id],
            )
            .map_err(err)?;
        Ok(())
    }
}

struct Locations {
    base: PathBuf,
    default: PathBuf,
}

struct Saved {
    custom: Option<PathBuf>,
    active: PathBuf,
    store_id: String,
}

impl Locations {
    fn for_app(app: &AppHandle) -> Result<Self, String> {
        Self::new(root(app)?, &std::env::current_exe().map_err(err)?)
    }

    fn new(base: PathBuf, exe: &Path) -> Result<Self, String> {
        Ok(Self {
            base,
            default: PathBuf::from(copy::visible_path(&copy::application_directory(exe)?))
                .join("agent_dock")
                .join("posttool")
                .join("history"),
        })
    }

    fn registry(&self) -> Result<Connection, String> {
        fs::create_dir_all(&self.base).map_err(err)?;
        let db = Connection::open(self.base.join("history-location.sqlite3")).map_err(err)?;
        db.busy_timeout(Duration::from_secs(60)).map_err(err)?;
        db.execute_batch(
            "CREATE TABLE IF NOT EXISTS location(id INTEGER PRIMARY KEY CHECK(id=1),
            custom TEXT, active TEXT NOT NULL, store_id TEXT NOT NULL)",
        )
        .map_err(err)?;
        Ok(db)
    }

    fn describe(&self, custom: Option<&Path>) -> HistoryLocation {
        HistoryLocation {
            directory: copy::visible_path(custom.unwrap_or(&self.default)),
            default_directory: copy::visible_path(&self.default),
            custom: custom.is_some(),
        }
    }

    fn saved(&self, db: &Connection) -> Result<Option<Saved>, String> {
        db.query_row(
            "SELECT custom,active,store_id FROM location WHERE id=1",
            [],
            |r| {
                Ok(Saved {
                    custom: r.get::<_, Option<String>>(0)?.map(PathBuf::from),
                    active: PathBuf::from(r.get::<_, String>(1)?),
                    store_id: r.get(2)?,
                })
            },
        )
        .optional()
        .map_err(err)
    }

    fn inspect(&self) -> Result<HistoryLocation, String> {
        let saved = self.saved(&self.registry()?)?;
        Ok(self.describe(saved.as_ref().and_then(|s| s.custom.as_deref())))
    }

    // Holding a read transaction on the location registry pins the directory for
    // the entire operation, including a long import or a delayed native history write.
    fn with_project<T>(
        &self,
        id: Option<&str>,
        f: impl FnOnce(Project<'_>) -> Result<T, String>,
    ) -> Result<T, String> {
        let project = projects::scope_id(id)?;
        let legacy = projects::directory(&self.base, id)?;
        loop {
            let mut registry = self.registry()?;
            let read = registry.transaction().map_err(err)?;
            if let Some(saved) = self.saved(&read)? {
                let desired = saved.custom.as_deref().unwrap_or(&self.default);
                if same_directory(desired, &saved.active) {
                    if !saved.active.join(DATABASE).is_file() {
                        return Err("当前历史数据库不可用，请连接原存储设备或在历史存储设置中选择已有历史目录。".into());
                    }
                    let actual = identity(&saved.active)?;
                    if actual.id != saved.store_id {
                        return Err("该目录中的历史库已被替换，请选择原历史库所在的目录。".into());
                    }
                    let store = Project {
                        directory: &saved.active,
                        id: &project,
                        key: actual.key,
                    };
                    drain_legacy(&legacy, store)?;
                    return f(store);
                }
            }
            drop(read);
            self.change(&mut registry, None)?;
        }
    }

    // None initializes the portable default (or follows the .exe after a move).
    // Some(None) explicitly restores the default; Some(Some(path)) selects a directory.
    fn change(
        &self,
        registry: &mut Connection,
        requested: Option<Option<&Path>>,
    ) -> Result<HistoryLocation, String> {
        let tx = registry
            .transaction_with_behavior(TransactionBehavior::Exclusive)
            .map_err(err)?;
        let saved = self.saved(&tx)?;
        let custom = requested.unwrap_or_else(|| saved.as_ref().and_then(|s| s.custom.as_deref()));
        if custom.is_some_and(|p| !p.is_absolute()) {
            return Err("请选择绝对路径的历史存储目录。".into());
        }
        let custom = custom.filter(|p| !same_directory(p, &self.default));
        let selected = custom.unwrap_or(&self.default);
        let old = saved
            .as_ref()
            .map(|s| s.active.as_path())
            .filter(|p| !same_directory(p, selected));
        let existing = selected.join(DATABASE).is_file();
        let recovery_error = "原历史库不可用，请连接原存储设备或选择移动后的同一历史库。";
        let source_missing = saved
            .as_ref()
            .is_some_and(|s| !s.active.join(DATABASE).is_file());
        if source_missing && !existing {
            return Err(recovery_error.into());
        }
        let target = identity(selected)
            .map_err(|e| format!("无法使用历史目录 {}：{e}", copy::visible_path(selected)))?;
        if let Some(saved) = saved.as_ref() {
            if (source_missing || old.is_none()) && saved.store_id != target.id {
                return Err(recovery_error.into());
            }
        }
        tx.execute(
            "ATTACH DATABASE ?1 AS destination",
            [selected.join(DATABASE).to_str().ok_or("历史路径无效")?],
        )
        .map_err(err)?;
        if existing && (old.is_some() || saved.is_none()) {
            // Authenticate existing target rows before mixing databases. One
            // corrupt record rolls back the entire switch, including the pointer.
            let mut stmt = tx
                .prepare("SELECT nonce,payload FROM destination.documents")
                .map_err(err)?;
            let mut rows = stmt.query([]).map_err(err)?;
            while let Some(row) = rows.next().map_err(err)? {
                secret_box::open(
                    &target.key,
                    &row.get::<_, Vec<u8>>(0).map_err(err)?,
                    &row.get::<_, Vec<u8>>(1).map_err(err)?,
                )
                .map_err(|_| "目标历史库含有无法解密的记录，请检查数据库和密钥后重试。")?;
            }
        }
        if let Some(old) = old.filter(|p| p.join(DATABASE).is_file()) {
            let source = identity(old)?;
            if !saved.as_ref().is_some_and(|s| s.store_id == source.id) {
                return Err("原目录中的历史库已被替换，请还原后再迁移。".into());
            }
            if same_directory(&old.join(DATABASE), &selected.join(DATABASE)) {
                return Err("两个目录指向同一个数据库文件，请选择独立目录。".into());
            }
            tx.execute(
                "ATTACH DATABASE ?1 AS previous",
                [old.join(DATABASE).to_str().ok_or("原历史路径无效")?],
            )
            .map_err(err)?;
            let mut stmt = tx.prepare("SELECT project,id,kind,parent,name,method,url,updated,payload,nonce FROM previous.documents").map_err(err)?;
            transfer_rows(
                stmt.query([]).map_err(err)?,
                &source.key,
                &tx,
                "destination.documents",
                &target.key,
            )?;
            drop(stmt);
            tx.execute("DELETE FROM previous.documents", [])
                .map_err(err)?;
        }
        // Include untouched pre-upgrade projects in an explicit relocation as well.
        let projects = projects::list(&self.base)?;
        let mut upgraded = Vec::new();
        for project in &projects {
            let legacy = projects::directory(&self.base, Some(&project.id))?;
            if let Some(db) = legacy_source(&legacy)? {
                db.execute_batch("BEGIN IMMEDIATE").map_err(err)?;
                copy_legacy(
                    &db,
                    &legacy,
                    &project.id,
                    &tx,
                    "destination.documents",
                    &target.key,
                )?;
                db.execute(&format!("DELETE FROM documents WHERE {HISTORY_KINDS}"), [])
                    .map_err(err)?;
                upgraded.push(db);
            }
        }
        tx.execute("INSERT INTO location VALUES(1,?1,?2,?3) ON CONFLICT(id) DO UPDATE SET custom=excluded.custom,active=excluded.active,store_id=excluded.store_id",
            params![custom.map(copy::visible_path),copy::visible_path(selected),target.id]).map_err(err)?;
        tx.commit().map_err(err)?;
        // Rollback-on-drop protects originals until the pointer and every
        // target row are durable. Any interrupted cleanup retries on access.
        for db in upgraded {
            if db.execute_batch("COMMIT").is_err() {
                eprintln!("PostTool 将在下次打开项目历史时完成旧库清理。");
            }
        }
        Ok(self.describe(custom))
    }
}

fn same_directory(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

fn legacy_source(dir: &Path) -> Result<Option<Connection>, String> {
    let file = dir.join("posttool.db");
    if !file.try_exists().map_err(err)? {
        return Ok(None);
    }
    let db = Connection::open_with_flags(file, OpenFlags::SQLITE_OPEN_READ_WRITE).map_err(err)?;
    db.busy_timeout(Duration::from_secs(10)).map_err(err)?;
    let rows: bool = db
        .query_row(
            &format!("SELECT EXISTS(SELECT 1 FROM documents WHERE {HISTORY_KINDS})"),
            [],
            |r| r.get(0),
        )
        .map_err(err)?;
    Ok(rows.then_some(db))
}

fn copy_legacy(
    source: &Connection,
    dir: &Path,
    project: &str,
    dest: &Connection,
    table: &str,
    key: &[u8; 32],
) -> Result<(), String> {
    let old_key = storage::existing_key(dir, "key")
        .map_err(|e| format!("无法打开旧项目的历史加密密钥：{e}"))?;
    let mut stmt = source.prepare(&format!("SELECT ?1,id,kind,parent,name,method,url,updated,payload,nonce FROM documents WHERE {HISTORY_KINDS}")).map_err(err)?;
    let rows = stmt.query([project]).map_err(err)?;
    transfer_rows(rows, &old_key, dest, table, key)
}

// The legacy project DB uses WAL and contains other documents. Commit the new
// copy first, then remove originals under their own write transaction. A crash
// between these commits is safe to retry by project and history ID.
fn drain_legacy(legacy: &Path, store: Project<'_>) -> Result<(), String> {
    let Some(mut old) = legacy_source(legacy)? else {
        return Ok(());
    };
    let source = old
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    let mut new = database(store.directory)?;
    let dest = new
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(err)?;
    copy_legacy(&source, legacy, store.id, &dest, "documents", &store.key)?;
    dest.commit().map_err(err)?;
    source
        .execute(&format!("DELETE FROM documents WHERE {HISTORY_KINDS}"), [])
        .map_err(err)?;
    source.commit().map_err(err)
}

fn transfer_rows(
    mut rows: rusqlite::Rows<'_>,
    source_key: &[u8; 32],
    dest: &Connection,
    table: &str,
    dest_key: &[u8; 32],
) -> Result<(), String> {
    let mut insert = dest
        .prepare(&format!(
            "INSERT INTO {table}(project,id,kind,parent,name,method,url,updated,payload,nonce)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10) ON CONFLICT(project,id) DO NOTHING"
        ))
        .map_err(err)?;
    let mut existing = dest
        .prepare(&format!(
            "SELECT payload,nonce FROM {table} WHERE project=?1 AND id=?2"
        ))
        .map_err(err)?;
    let mut enrich = dest
        .prepare(&format!(
            "UPDATE {table} SET payload=?3,nonce=?4 WHERE project=?1 AND id=?2"
        ))
        .map_err(err)?;
    while let Some(row) = rows.next().map_err(err)? {
        let project: String = row.get(0).map_err(err)?;
        let id: String = row.get(1).map_err(err)?;
        let kind: String = row.get(2).map_err(err)?;
        let plain = secret_box::open(
            source_key,
            &row.get::<_, Vec<u8>>(9).map_err(err)?,
            &row.get::<_, Vec<u8>>(8).map_err(err)?,
        )?;
        let (nonce, payload) = secret_box::seal(dest_key, &plain)?;
        let added = insert
            .execute(params![
                project,
                id,
                kind,
                row.get::<_, String>(3).map_err(err)?,
                row.get::<_, String>(4).map_err(err)?,
                row.get::<_, String>(5).map_err(err)?,
                row.get::<_, String>(6).map_err(err)?,
                row.get::<_, i64>(7).map_err(err)?,
                payload,
                nonce
            ])
            .map_err(err)?;
        if added == 0
            && kind == "imported_history"
            && serde_json::from_slice::<Value>(&plain).map_err(err)?["request"]["bodyMode"]
                != "none"
        {
            let (old, iv): (Vec<u8>, Vec<u8>) = existing
                .query_row(params![project, id], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(err)?;
            let current: Value =
                serde_json::from_slice(&secret_box::open(dest_key, &iv, &old)?).map_err(err)?;
            if current["request"]["bodyMode"] == "none" {
                enrich
                    .execute(params![project, id, payload, nonce])
                    .map_err(err)?;
            }
        }
    }
    Ok(())
}

pub(super) fn with_project<T>(
    app: &AppHandle,
    id: Option<&str>,
    f: impl FnOnce(Project<'_>) -> Result<T, String>,
) -> Result<T, String> {
    Locations::for_app(app)?.with_project(id, f)
}

#[tauri::command]
pub async fn posttool_history_location(app: AppHandle) -> Result<HistoryLocation, String> {
    tauri::async_runtime::spawn_blocking(move || Locations::for_app(&app)?.inspect())
        .await
        .map_err(err)?
}

#[tauri::command]
pub async fn posttool_history_set_location(
    app: AppHandle,
    path: Option<String>,
) -> Result<HistoryLocation, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let loc = Locations::for_app(&app)?;
        loc.change(&mut loc.registry()?, Some(path.as_deref().map(Path::new)))
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use uuid::Uuid;

    fn fixture(tmp: &Path) -> Locations {
        Locations::new(tmp.join("app-data"), &tmp.join("portable/renamed-dock.exe")).unwrap()
    }

    fn doc(id: &str, kind: &str, value: &str) -> storage::Document {
        storage::Document {
            id: id.into(),
            kind: kind.into(),
            parent: String::new(),
            name: "send".into(),
            method: "POST".into(),
            url: "https://example.test/send".into(),
            updated: chrono::Utc::now().timestamp_millis(),
            payload: json!({"request":{"bodyMode":"text","body":value}}),
        }
    }

    fn legacy(dir: &Path, d: &storage::Document) {
        let db = storage::connect(dir).unwrap();
        let key = storage::key(dir).unwrap();
        let (iv, data) = secret_box::seal(&key, &serde_json::to_vec(&d.payload).unwrap()).unwrap();
        db.execute(
            "INSERT INTO documents VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)",
            params![d.id, d.kind, d.parent, d.name, d.method, d.url, d.updated, data, iv],
        )
        .unwrap();
    }

    fn set(loc: &Locations, path: Option<&Path>) -> Result<HistoryLocation, String> {
        loc.change(&mut loc.registry()?, Some(path))
    }

    #[test]
    fn upgrades_every_project_and_moves_native_and_imported_history_together() {
        let tmp = tempfile::tempdir().unwrap();
        let loc = fixture(tmp.path());
        let info = loc.inspect().unwrap();
        assert!(!info.custom);
        assert_eq!(
            Path::new(&info.directory),
            tmp.path().join("portable/agent_dock/posttool/history")
        );
        assert!(!loc.default.exists());
        projects::list(&loc.base).unwrap();
        let named = Uuid::new_v4().to_string();
        storage::connect(&loc.base)
            .unwrap()
            .execute(
                "INSERT INTO projects VALUES(?1,'another project')",
                [&named],
            )
            .unwrap();
        let other = projects::directory(&loc.base, Some(&named)).unwrap();
        let id = Uuid::new_v4().to_string();
        legacy(&loc.base, &doc(&id, "history", "default project payload"));
        legacy(
            &other,
            &doc(&id, "imported_history", "named project payload"),
        );
        let saved_request = Uuid::new_v4().to_string();
        legacy(&other, &doc(&saved_request, "request", "ordinary request"));

        loc.with_project(None, |s| {
            assert_eq!(s.get(&id)?["request"]["body"], "default project payload");
            assert_eq!(s.list("history", None, "%", 0)?.total, 1);
            Ok(())
        })
        .unwrap();
        for path in [&loc.base, &other] {
            let count: i64 = storage::connect(path)
                .unwrap()
                .query_row(
                    &format!("SELECT COUNT(*) FROM documents WHERE {HISTORY_KINDS}"),
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(count, 0);
        }
        let custom = tmp.path().join("my history");
        fs::create_dir(&custom).unwrap();
        fs::write(custom.join("notes.txt"), "unrelated").unwrap();
        let info = set(&loc, Some(&custom)).unwrap();
        assert!(info.custom);
        assert_eq!(Path::new(&info.directory), custom);
        let restarted = fixture(tmp.path());
        assert_eq!(restarted.inspect().unwrap().directory, info.directory);
        restarted
            .with_project(Some(&named), |s| {
                assert_eq!(s.get(&id)?["request"]["body"], "named project payload");
                let sent = doc(&Uuid::new_v4().to_string(), "history", "local send");
                s.put(&sent, &serde_json::to_vec(&sent.payload).unwrap())?;
                assert_eq!(s.list("history", None, "%example.test%", 0)?.total, 2);
                let imported = doc(&id, "imported_history", "named project payload");
                assert_eq!(
                    storage::import_history_documents(s, |save| save(imported))?,
                    (0, 0)
                );
                s.delete(Some(&id))?;
                assert_eq!(s.list("history", None, "%", 0)?.total, 1);
                Ok(())
            })
            .unwrap();
        let old_count: usize = database(&loc.default)
            .unwrap()
            .query_row("SELECT COUNT(*) FROM documents", [], |r| r.get(0))
            .unwrap();
        assert_eq!(old_count, 0);
        assert_eq!(
            fs::read_to_string(custom.join("notes.txt")).unwrap(),
            "unrelated"
        );
        assert!(!set(&restarted, None).unwrap().custom);
        restarted
            .with_project(Some(&named), |s| {
                assert!(s.get(&id).is_err());
                assert_eq!(s.list("history", None, "%", 0)?.total, 1);
                s.delete(None)?;
                assert_eq!(s.list("history", None, "%", 0)?.total, 0);
                Ok(())
            })
            .unwrap();
        restarted
            .with_project(None, |s| {
                assert_eq!(s.get(&id)?["request"]["body"], "default project payload");
                Ok(())
            })
            .unwrap();
        let db = storage::connect(&other).unwrap();
        let data: Vec<u8> = db
            .query_row(
                "SELECT payload FROM documents WHERE id=?1",
                [saved_request],
                |r| r.get(0),
            )
            .unwrap();
        assert!(serde_json::from_slice::<Value>(&data).is_err());
    }

    #[test]
    fn failures_keep_the_old_directory_and_its_data_and_allow_custom_first_use() {
        let tmp = tempfile::tempdir().unwrap();
        let loc = fixture(tmp.path());
        fs::create_dir_all(loc.default.parent().unwrap()).unwrap();
        fs::write(&loc.default, "path occupied by a file").unwrap();
        let id = Uuid::new_v4().to_string();
        let custom = tmp.path().join("writable");
        set(&loc, Some(&custom)).unwrap();
        let row = doc(&id, "history", "survives");
        loc.with_project(None, |s| {
            s.put(&row, &serde_json::to_vec(&row.payload).unwrap())
        })
        .unwrap();
        assert!(set(&loc, None).is_err());
        let collision = tmp.path().join("other app");
        fs::create_dir(&collision).unwrap();
        let foreign = Connection::open(collision.join(DATABASE)).unwrap();
        foreign
            .execute("CREATE TABLE personal(data TEXT)", [])
            .unwrap();
        drop(foreign);
        assert!(set(&loc, Some(&collision)).is_err());
        assert_eq!(Path::new(&loc.inspect().unwrap().directory), custom);
        loc.with_project(None, |s| {
            assert_eq!(s.get(&id)?["request"]["body"], "survives");
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn moving_the_executable_keeps_the_portable_default_and_waits_for_pending_writes() {
        use std::sync::mpsc;
        let tmp = tempfile::tempdir().unwrap();
        let loc = fixture(tmp.path());
        let id = Uuid::new_v4().to_string();
        let row = doc(&id, "history", "in flight");
        let (pinned, started) = mpsc::channel();
        let (release, resume) = mpsc::channel();
        let (switched, finished) = mpsc::channel();
        let custom = tmp.path().join("second");
        std::thread::scope(|scope| {
            scope.spawn(|| {
                loc.with_project(None, move |s| {
                    pinned.send(()).unwrap();
                    resume.recv().unwrap();
                    s.put(&row, &serde_json::to_vec(&row.payload).unwrap())
                })
                .unwrap()
            });
            started.recv().unwrap();
            scope.spawn(|| {
                set(&loc, Some(&custom)).unwrap();
                switched.send(()).unwrap();
            });
            assert!(finished.recv_timeout(Duration::from_millis(100)).is_err());
            release.send(()).unwrap();
            finished.recv_timeout(Duration::from_secs(10)).unwrap();
        });
        set(&loc, None).unwrap();
        let moved = Locations::new(loc.base.clone(), &tmp.path().join("new app/dock.exe")).unwrap();
        moved
            .with_project(None, |s| {
                assert_eq!(s.directory, moved.default);
                assert_eq!(s.get(&id)?["request"]["body"], "in flight");
                Ok(())
            })
            .unwrap();
        assert_ne!(moved.default, loc.default);
    }

    #[test]
    fn offline_store_can_only_be_reconnected_to_its_own_database() {
        let tmp = tempfile::tempdir().unwrap();
        let loc = fixture(tmp.path());
        let row = doc(&Uuid::new_v4().to_string(), "history", "original data");
        let write = |s: Project| s.put(&row, &serde_json::to_vec(&row.payload).unwrap());
        loc.with_project(None, write).unwrap();
        let moved = tmp.path().join("moved history");
        fs::rename(&loc.default, &moved).unwrap();
        let unrelated = tmp.path().join("different valid store");
        write(Project::default_project(&unrelated)).unwrap();
        assert!(set(&loc, Some(&unrelated)).is_err());
        assert!(!loc.inspect().unwrap().custom);
        assert!(!loc.default.exists());
        set(&loc, Some(&moved)).unwrap();
        loc.with_project(None, |s| {
            assert_eq!(s.get(&row.id)?, row.payload);
            Ok(())
        })
        .unwrap();
    }

    #[test]
    fn wrong_target_key_or_damaged_target_row_preserves_source_and_destination() {
        let tmp = tempfile::tempdir().unwrap();
        let loc = fixture(tmp.path());
        let incoming = doc(&Uuid::new_v4().to_string(), "history", "incoming");
        loc.with_project(None, |s| {
            s.put(&incoming, &serde_json::to_vec(&incoming.payload).unwrap())
        })
        .unwrap();
        let other = tmp.path().join("existing history");
        let target = Project::default_project(&other);
        let existing = doc(&Uuid::new_v4().to_string(), "history", "existing");
        target
            .put(&existing, &serde_json::to_vec(&existing.payload).unwrap())
            .unwrap();
        let mut keys = Vec::new();
        for file in [format!("{KEY}.json"), format!("{KEY}.bin")] {
            if loc.default.join(&file).is_file() {
                let path = other.join(&file);
                keys.push((path.clone(), fs::read(&path).unwrap()));
                fs::copy(loc.default.join(&file), path).unwrap();
            }
        }
        assert!(set(&loc, Some(&other)).is_err());
        for (path, bytes) in keys {
            fs::write(path, bytes).unwrap();
        }
        assert_eq!(target.get(&existing.id).unwrap(), existing.payload);
        database(&other)
            .unwrap()
            .execute(
                "UPDATE documents SET payload=X'00' WHERE id=?1",
                [&existing.id],
            )
            .unwrap();
        assert!(set(&loc, Some(&other)).is_err());
        assert_eq!(target.list("history", None, "%", 0).unwrap().total, 1);
        assert!(target.get(&incoming.id).is_err());
        assert!(!loc.inspect().unwrap().custom);
        loc.with_project(None, |s| {
            assert_eq!(s.get(&incoming.id)?, incoming.payload);
            Ok(())
        })
        .unwrap();
    }
}
