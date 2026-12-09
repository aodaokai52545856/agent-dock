use super::*;
use crate::secret_box;
use rusqlite::{params, Connection, OptionalExtension};
use serde_json::Value;

#[derive(Deserialize, Serialize)]
struct KeyFile {
    protect: String,
    wrapped: Option<String>,
}
pub(super) fn connect(dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(dir).map_err(err)?;
    let db = Connection::open(dir.join("posttool.db")).map_err(err)?;
    db.busy_timeout(Duration::from_secs(5)).map_err(err)?;
    db.execute_batch("PRAGMA journal_mode=WAL; CREATE TABLE IF NOT EXISTS documents(id TEXT PRIMARY KEY,kind TEXT NOT NULL,parent TEXT NOT NULL,name TEXT NOT NULL,method TEXT NOT NULL,url TEXT NOT NULL,updated INTEGER NOT NULL,payload BLOB NOT NULL,nonce BLOB NOT NULL); CREATE INDEX IF NOT EXISTS document_kind_updated ON documents(kind,updated DESC); CREATE INDEX IF NOT EXISTS document_parent ON documents(parent);").map_err(err)?;
    Ok(db)
}
// Serialize key creation with all writes, avoiding two concurrent first-use keys.
pub(super) static STORE_LOCK: Mutex<()> = Mutex::new(());
pub(super) fn key(dir: &Path) -> Result<[u8; 32], String> {
    named_key(dir, "key")
}
pub(super) fn existing_key(dir: &Path, name: &str) -> Result<[u8; 32], String> {
    let file: KeyFile =
        serde_json::from_slice(&std::fs::read(dir.join(format!("{name}.json"))).map_err(err)?)
            .map_err(err)?;
    let wrapped = file.wrapped.map(|s| secret_box::decode(&s)).transpose()?;
    secret_box::unwrap_master(
        &file.protect,
        wrapped.as_deref(),
        &dir.join(format!("{name}.bin")),
    )
}
pub(super) fn named_key(dir: &Path, name: &str) -> Result<[u8; 32], String> {
    let path = dir.join(format!("{name}.json"));
    if path.exists() {
        return existing_key(dir, name);
    }
    #[cfg(windows)]
    let master = secret_box::random_master()?;
    #[cfg(not(windows))]
    let master = secret_box::ensure_master_file(&dir.join(format!("{name}.bin")))?;
    let (protect, wrapped) = secret_box::wrap_master(&master)?;
    let file = KeyFile {
        protect,
        wrapped: wrapped.map(|b| secret_box::encode(&b)),
    };
    let mut tmp = tempfile::NamedTempFile::new_in(dir).map_err(err)?;
    serde_json::to_writer(tmp.as_file_mut(), &file).map_err(err)?;
    tmp.as_file().sync_all().map_err(err)?;
    match tmp.persist_noclobber(&path) {
        Ok(_) => {}
        Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => {
            return existing_key(dir, name)
        }
        Err(e) => return Err(err(e)),
    }
    Ok(master)
}
#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Document {
    pub id: String,
    pub kind: String,
    pub parent: String,
    pub name: String,
    pub method: String,
    pub url: String,
    pub updated: i64,
    #[serde(default)]
    pub payload: Value,
}
#[derive(Serialize)]
pub struct Page {
    pub(super) items: Vec<Document>,
    pub(super) total: i64,
}

// One decrypted document at a time: collection handoff does not load every body into IPC/RAM.
pub(super) fn visit_collection_documents(
    dir: &Path,
    id: &str,
    visitor: &mut dyn FnMut(Document) -> Result<(), String>,
) -> Result<(), String> {
    validate_id(id)?;
    let db = connect(dir)?;
    let exists: bool = db.query_row(
        "SELECT EXISTS(SELECT 1 FROM documents WHERE id=?1 AND kind IN ('collection','folder'))",
        [id], |r| r.get(0),
    ).map_err(err)?;
    if !exists {
        return Err("集合或文件夹不存在，请刷新后重试".into());
    }
    let master = {
        let _lock = STORE_LOCK.lock().unwrap();
        key(dir)?
    };
    let mut stmt = db.prepare(
        "WITH RECURSIVE subtree(id) AS (
            SELECT id FROM documents WHERE id=?1
            UNION SELECT d.id FROM documents d JOIN subtree t ON d.parent=t.id WHERE d.kind IN ('folder','request')
        ), ancestors(id) AS (
            SELECT parent FROM documents WHERE id=?1
            UNION SELECT d.parent FROM documents d JOIN ancestors a ON d.id=a.id WHERE d.parent<>''
        ) SELECT id,kind,parent,name,method,url,updated,payload,nonce FROM documents
          WHERE id IN (SELECT id FROM subtree) OR id IN (SELECT id FROM ancestors)
          ORDER BY CASE kind WHEN 'collection' THEN 0 WHEN 'folder' THEN 1 ELSE 2 END,name,id"
    ).map_err(err)?;
    let mut rows = stmt.query([id]).map_err(err)?;
    let mut count = 0;
    while let Some(row) = rows.next().map_err(err)? {
        count += 1;
        if count > 20_000 {
            return Err("集合超过 20,000 项，请按子文件夹分别复制".into());
        }
        let encrypted: Vec<u8> = row.get(7).map_err(err)?;
        let nonce: Vec<u8> = row.get(8).map_err(err)?;
        let payload =
            serde_json::from_slice(&secret_box::open(&master, &nonce, &encrypted)?).map_err(err)?;
        visitor(Document {
            id: row.get(0).map_err(err)?,
            kind: row.get(1).map_err(err)?,
            parent: row.get(2).map_err(err)?,
            name: row.get(3).map_err(err)?,
            method: row.get(4).map_err(err)?,
            url: row.get(5).map_err(err)?,
            updated: row.get(6).map_err(err)?,
            payload,
        })?;
    }
    Ok(())
}

#[tauri::command]
pub async fn posttool_document_list(
    app: AppHandle,
    project_id: Option<String>,
    kind: String,
    parent: Option<String>,
    search: String,
    page: u32,
) -> Result<Page, String> {
    tauri::async_runtime::spawn_blocking(move || {
        let filter = format!("%{}%", search.replace('\\',"\\\\").replace('%',"\\%").replace('_',"\\_"));
        if matches!(kind.as_str(), "history" | "imported_history") {
            return history_store::with_project(&app, project_id.as_deref(), |store| {
                store.list(&kind, parent.as_deref(), &filter, page)
            });
        }
        let dir = projects::project_dir(&app, project_id.as_deref())?;
        let db=connect(&dir)?;
        let where_sql="WHERE (kind=?1 OR (?1='history' AND kind='imported_history')) AND (?2 IS NULL OR parent=?2) AND (name LIKE ?3 ESCAPE '\\' OR url LIKE ?3 ESCAPE '\\')";
        let total=db.query_row(&format!("SELECT count(*) FROM documents {where_sql}"), params![kind,parent,filter], |r|r.get(0)).map_err(err)?;
        let mut stmt=db.prepare(&format!("SELECT id,?1,parent,name,method,url,updated FROM documents {where_sql} ORDER BY updated DESC,id LIMIT 100 OFFSET ?4")).map_err(err)?;
        let rows=stmt.query_map(params![kind,parent,filter,(page as i64).min(100_000)*100], |r| Ok(Document {id:r.get(0)?,kind:r.get(1)?,parent:r.get(2)?,name:r.get(3)?,method:r.get(4)?,url:r.get(5)?,updated:r.get(6)?,payload:Value::Null})).map_err(err)?;
        Ok(Page{items:rows.collect::<Result<Vec<_>,_>>().map_err(err)?,total})
    }).await.map_err(err)?
}
#[tauri::command]
pub async fn posttool_document_get(
    app: AppHandle,
    project_id: Option<String>,
    id: String,
    kind: Option<String>,
) -> Result<Value, String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !matches!(kind.as_deref(), Some("history" | "imported_history")) {
            let dir = projects::project_dir(&app, project_id.as_deref())?;
            if let Some(value) = ordinary_document(&dir, &id)? {
                return Ok(value);
            }
            if kind.is_some() {
                return Err("文档不存在".into());
            }
        }
        history_store::with_project(&app, project_id.as_deref(), |store| store.get(&id))
    })
    .await
    .map_err(err)?
}

fn ordinary_document(dir: &Path, id: &str) -> Result<Option<Value>, String> {
    let _lock = STORE_LOCK.lock().unwrap();
    let db = connect(dir)?;
    let stored: Option<(Vec<u8>, Vec<u8>)> = db
        .query_row(
            "SELECT payload,nonce FROM documents WHERE id=?1 AND kind NOT IN ('history','imported_history')",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional().map_err(err)?;
    stored
        .map(|(payload, nonce)| {
            serde_json::from_slice(&secret_box::open(&key(dir)?, &nonce, &payload)?).map_err(err)
        })
        .transpose()
}

#[tauri::command]
pub async fn posttool_document_put(
    app: AppHandle,
    project_id: Option<String>,
    document: Document,
) -> Result<(), String> {
    validate_id(&document.id)?;
    if !matches!(
        document.kind.as_str(),
        "request" | "collection" | "folder" | "environment" | "globals" | "history" | "draft"
    ) {
        return Err("文档类型无效".into());
    }
    let bytes = serde_json::to_vec(&document.payload).map_err(err)?;
    if bytes.len() > 2 * 1024 * 1024 || document.name.len() > 1024 || document.url.len() > 8192 {
        return Err("文档超过大小上限".into());
    }
    tauri::async_runtime::spawn_blocking(move || {
        if document.kind == "history" {
            return history_store::with_project(&app, project_id.as_deref(), |store| store.put(&document, &bytes));
        }
        let dir = projects::project_dir(&app, project_id.as_deref())?;
        let _lock=STORE_LOCK.lock().unwrap(); let mut db=connect(&dir)?;
        let (nonce,payload)=secret_box::seal(&key(&dir)?,&bytes)?;
        let tx=db.transaction().map_err(err)?;
        tx.execute("INSERT INTO documents(id,kind,parent,name,method,url,updated,payload,nonce) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9) ON CONFLICT(id) DO UPDATE SET parent=excluded.parent,name=excluded.name,method=excluded.method,url=excluded.url,updated=excluded.updated,payload=excluded.payload,nonce=excluded.nonce",params![document.id,document.kind,document.parent,document.name,document.method,document.url,chrono::Utc::now().timestamp_millis(),payload,nonce]).map_err(err)?;
        tx.commit().map_err(err)
    }).await.map_err(err)?
}

pub(super) fn import_documents(dir: &Path, documents: Vec<Document>) -> Result<(), String> {
    if documents.len() > 10_000 {
        return Err("单次导入最多 10,000 项".into());
    }
    let _lock = STORE_LOCK.lock().unwrap();
    let mut db = connect(dir)?;
    let master = key(dir)?;
    let tx = db.transaction().map_err(err)?;
    let mut total = 0;
    let insert = "INSERT INTO documents(id,kind,parent,name,method,url,updated,payload,nonce) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9)";
    for d in documents {
        validate_id(&d.id)?;
        let allowed = matches!(
            d.kind.as_str(),
            "request" | "collection" | "folder" | "environment" | "globals"
        );
        if !allowed {
            return Err("导入文档类型无效".into());
        }
        let plain = serde_json::to_vec(&d.payload).map_err(err)?;
        total += plain.len();
        if plain.len() > 2 * 1024 * 1024
            || total > 16 * 1024 * 1024
            || d.name.len() > 1024
            || d.url.len() > 8192
        {
            return Err("导入文档超过大小上限".into());
        }
        let (nonce, payload) = secret_box::seal(&master, &plain)?;
        let updated = chrono::Utc::now().timestamp_millis();
        tx.execute(
            insert,
            params![d.id, d.kind, d.parent, d.name, d.method, d.url, updated, payload, nonce],
        )
        .map_err(err)?;
    }
    tx.commit().map_err(err)
}

pub(super) fn import_history_documents(
    store: history_store::Project<'_>,
    read: impl FnOnce(&mut dyn FnMut(Document) -> Result<(), String>) -> Result<(), String>,
) -> Result<(usize, usize), String> {
    let mut db = history_store::database(store.directory)?;
    let master = store.key;
    // A connection-private, file-backed table keeps only encrypted payloads. Reading
    // a big source neither locks the project's documents nor exposes a partial import.
    db.execute_batch(
        "PRAGMA temp_store=FILE;
        CREATE TEMP TABLE pending_history(id TEXT, name TEXT, method TEXT, url TEXT,
            updated INTEGER, payload BLOB, nonce BLOB, has_body INTEGER)",
    )
    .map_err(err)?;
    let stage = db.transaction().map_err(err)?;
    {
        let mut insert = stage
            .prepare("INSERT INTO pending_history VALUES(?1,?2,?3,?4,?5,?6,?7,?8)")
            .map_err(err)?;
        read(&mut |d| {
            validate_id(&d.id)?;
            if d.kind != "imported_history"
                || d.updated <= 0
                || d.name.len() > 1024
                || d.url.len() > 8192
            {
                return Err("历史记录的索引信息无效".into());
            }
            let (nonce, payload) =
                secret_box::seal(&master, &serde_json::to_vec(&d.payload).map_err(err)?)?;
            insert
                .execute(params![
                    d.id,
                    d.name,
                    d.method,
                    d.url,
                    d.updated,
                    payload,
                    nonce,
                    d.payload["request"]["bodyMode"] != "none"
                ])
                .map_err(err)?;
            Ok(())
        })?;
    }
    stage.commit().map_err(err)?;

    let tx = db
        .transaction_with_behavior(rusqlite::TransactionBehavior::Immediate)
        .map_err(err)?;
    let mut inserted = 0;
    let mut enriched = 0;
    {
        let mut entries = tx
            .prepare("SELECT rowid,id,has_body FROM pending_history ORDER BY rowid")
            .map_err(err)?;
        let mut rows = entries.query([]).map_err(err)?;
        let mut insert = tx.prepare("INSERT INTO documents(project,id,kind,parent,name,method,url,updated,payload,nonce)
            SELECT ?2,id,'imported_history','',name,method,url,updated,payload,nonce FROM pending_history
            WHERE rowid=?1 ON CONFLICT(project,id) DO NOTHING").map_err(err)?;
        while let Some(row) = rows.next().map_err(err)? {
            let rowid: i64 = row.get(0).map_err(err)?;
            let added = insert.execute(params![rowid, store.id]).map_err(err)?;
            inserted += added;
            if added > 0 || !row.get::<_, bool>(2).map_err(err)? {
                continue;
            }
            let id: String = row.get(1).map_err(err)?;
            let previous: Option<(Vec<u8>, Vec<u8>)> = tx
                .query_row(
                    "SELECT nonce,payload FROM documents WHERE id=?1 AND project=?2 AND kind='imported_history'",
                    params![id,store.id],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(err)?;
            if let Some((old_nonce, old_payload)) = previous {
                let old: Value =
                    serde_json::from_slice(&secret_box::open(&master, &old_nonce, &old_payload)?)
                        .map_err(err)?;
                if old["request"]["bodyMode"] == "none" {
                    enriched += tx
                        .execute(
                            "UPDATE documents SET (nonce,payload)=(SELECT nonce,payload FROM pending_history WHERE rowid=?1) WHERE id=?2 AND project=?3",
                            params![rowid, id,store.id],
                        )
                        .map_err(err)?;
                }
            }
        }
    }
    tx.commit().map_err(err)?;
    Ok((inserted, enriched))
}
#[tauri::command]
pub async fn posttool_document_import(
    app: AppHandle,
    project_id: Option<String>,
    documents: Vec<Document>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        let dir = projects::project_dir(&app, project_id.as_deref())?;
        import_documents(&dir, documents)
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn yaml_import_rejects_alias_expansion_before_parsing() {
        let json = parse_definition("openapi: 3.1.0\ninfo:\n  title: Demo\npaths: {}\n").unwrap();
        assert!(json.contains("Demo"));
        assert!(parse_definition("a: &huge [1,2,3]\nb: *huge\n").is_err());
        assert!(parse_definition("example: '*literal'\n").is_ok());
    }
    #[test]
    fn import_is_atomic_and_payload_is_encrypted() {
        let dir = tempfile::tempdir().unwrap();
        let id = uuid::Uuid::new_v4().to_string();
        let d = Document {
            id: id.clone(),
            kind: "request".into(),
            parent: "".into(),
            name: "request".into(),
            method: "GET".into(),
            url: "".into(),
            updated: 0,
            payload: serde_json::json!({"token":"secret-unique-value"}),
        };
        assert!(import_documents(dir.path(), vec![d.clone(), d.clone()]).is_err());
        let db = connect(dir.path()).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM documents", [], |r| r.get::<_, i64>(0))
                .unwrap(),
            0
        );
        import_documents(dir.path(), vec![d]).unwrap();
        let (payload, nonce): (Vec<u8>, Vec<u8>) = db
            .query_row(
                "SELECT payload,nonce FROM documents WHERE id=?1",
                [id],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .unwrap();
        assert!(!String::from_utf8_lossy(&payload).contains("secret-unique-value"));
        let master = key(dir.path()).unwrap();
        let plain = secret_box::open(&master, &nonce, &payload).unwrap();
        assert!(String::from_utf8(plain)
            .unwrap()
            .contains("secret-unique-value"));
    }
}
#[tauri::command]
pub async fn posttool_document_delete(
    app: AppHandle,
    project_id: Option<String>,
    id: String,
    kind: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        if !matches!(kind.as_deref(), Some("history" | "imported_history")) {
            let dir = projects::project_dir(&app, project_id.as_deref())?;
            let _lock=STORE_LOCK.lock().unwrap();
            let db=connect(&dir)?;
            let removed = db.execute("WITH RECURSIVE descendants(id) AS
                (SELECT id FROM documents WHERE id=?1 AND kind NOT IN ('history','imported_history')
                UNION SELECT d.id FROM documents d JOIN descendants p ON d.parent=p.id WHERE d.kind NOT IN ('history','imported_history'))
                DELETE FROM documents WHERE id IN (SELECT id FROM descendants)",[&id]).map_err(err)?;
            if removed > 0 || kind.is_some() { return Ok(()); }
        }
        history_store::with_project(&app,project_id.as_deref(),|store| store.delete(Some(&id)))
    }).await.map_err(err)?
}
#[tauri::command]
pub async fn posttool_history_clear(
    app: AppHandle,
    project_id: Option<String>,
) -> Result<(), String> {
    tauri::async_runtime::spawn_blocking(move || {
        history_store::with_project(&app, project_id.as_deref(), |store| store.delete(None))
    })
    .await
    .map_err(err)?
}
#[tauri::command]
pub async fn posttool_file_read(path: String) -> Result<String, String> {
    String::from_utf8(read_limited(&path, 16 * 1024 * 1024).await?)
        .map_err(|_| "文件必须为 UTF-8 文本".into())
}

pub(super) fn definition_value(text: &str) -> Result<Value, String> {
    if text.len() > 16 * 1024 * 1024 {
        return Err("定义文件超过 16 MiB".into());
    }
    // Refuse YAML anchors/aliases before constructing an expanded tree.
    for line in text.lines() {
        let mut quote = '\0';
        let mut escaped = false;
        let mut previous = ' ';
        let mut chars = line.chars().peekable();
        while let Some(c) = chars.next() {
            if escaped {
                escaped = false;
                continue;
            }
            if quote == '"' && c == '\\' {
                escaped = true;
                continue;
            }
            if quote != '\0' {
                if c == quote {
                    quote = '\0'
                }
                continue;
            }
            if c == '\'' || c == '"' {
                quote = c;
                continue;
            }
            if c == '#' && previous.is_whitespace() {
                break;
            }
            if matches!(c, '*' | '&')
                && (previous.is_whitespace() || matches!(previous, ':' | '[' | '{' | ','))
                && chars
                    .peek()
                    .is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_')
            {
                return Err("YAML 锚点/别名暂不支持，请展开引用或转换为 JSON 后导入".into());
            }
            previous = c;
        }
    }
    serde_yaml::from_str(text).map_err(err)
}

fn parse_definition(text: &str) -> Result<String, String> {
    let value = definition_value(text)?;
    let result = serde_json::to_string(&value).map_err(err)?;
    if result.len() > 16 * 1024 * 1024 {
        return Err("定义文件展开后超过 16 MiB".into());
    }
    Ok(result)
}
#[tauri::command]
pub async fn posttool_parse_definition(text: String) -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(move || parse_definition(&text))
        .await
        .map_err(err)?
}
#[tauri::command]
pub async fn posttool_file_write(path: String, text: String) -> Result<(), String> {
    if text.len() > 16 * 1024 * 1024 {
        return Err("导出超过 16 MiB 上限".into());
    }
    tokio::fs::write(path, text).await.map_err(err)
}
