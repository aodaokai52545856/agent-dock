use super::{chromium, BatchVisitor, HistoryBatch, HistoryRow, Provider};
use serde::Deserialize;
use serde_json::Value;
use std::{
    collections::HashMap,
    fs::File,
    io::{BufReader, Read},
    path::{Path, PathBuf},
};

const LEVELDB: &str = "file__0.indexeddb.leveldb";
const PROJECTS: &str = "data-storage-project.json";

fn find_leveldb(path: &Path) -> Option<PathBuf> {
    let dir = if path.is_dir() {
        path
    } else if path.is_file() {
        let parent = path.parent()?;
        if parent.file_name()? != LEVELDB && path.file_name()? != PROJECTS {
            return None;
        }
        parent
    } else {
        return None;
    };
    [
        dir.to_owned(),
        dir.join(LEVELDB),
        dir.join("IndexedDB").join(LEVELDB),
    ]
    .into_iter()
    .find(|db| db.file_name().is_some_and(|n| n == LEVELDB) && db.join("CURRENT").is_file())
}

fn default_leveldb() -> Option<PathBuf> {
    let config = dirs::config_dir()?;
    ["apifox", "Apifox"]
        .iter()
        .find_map(|app| find_leveldb(&config.join(app)))
}

#[derive(Deserialize)]
pub(super) struct CachedProject {
    #[serde(default)]
    pub name: String,
}

pub(super) fn project_names(db: &Path) -> Option<HashMap<String, CachedProject>> {
    const MAX_BYTES: u64 = 8 * 1024 * 1024;
    let profile = db.parent()?.parent()?;
    let file = File::open(profile.join(PROJECTS)).ok()?;
    if file.metadata().ok()?.len() > MAX_BYTES {
        return None;
    }
    serde_json::from_reader(BufReader::new(file.take(MAX_BYTES + 1))).ok()
}

fn batch(
    rows: Vec<Value>,
    skipped: usize,
    projects: &HashMap<String, CachedProject>,
) -> HistoryBatch {
    let mut batch = HistoryBatch {
        rows: Vec::with_capacity(rows.len()),
        skipped,
    };
    for value in rows {
        let Ok(mut row) = serde_json::from_value::<HistoryRow>(value) else {
            batch.skipped += 1;
            continue;
        };
        if row.id.is_empty() || row.sent_at <= 0 || row.url.is_empty() || row.method.is_empty() {
            batch.skipped += 1;
            continue;
        }
        if let Some(project) = projects.get(&row.group) {
            row.group_name.clone_from(&project.name);
        }
        batch.rows.push(row);
    }
    batch
}

pub(super) fn database(path: Option<&Path>) -> Result<PathBuf, String> {
    match path {
        Some(path) => find_leveldb(path).ok_or_else(|| {
            "请选择 Apifox 用户数据目录、IndexedDB 目录或其中的 file__0.indexeddb.leveldb。".into()
        }),
        None => default_leveldb()
            .ok_or_else(|| "没有找到本机 Apifox 数据库，可手动选择用户数据目录。".into()),
    }
}

pub(super) fn read(
    path: Option<&Path>,
    include_body: bool,
    group: Option<&str>,
    visit: &mut BatchVisitor<'_>,
) -> Result<(), String> {
    let db = database(path)?;
    let projects = project_names(&db).unwrap_or_default();
    chromium::read_snapshot(
        &db,
        Provider::Apifox,
        include_body,
        group,
        include_str!("read_history.js"),
        &mut |page| {
            if page.store != "RequestHistory" {
                return Err("无法识别 Apifox 请求历史的数据结构。".into());
            }
            visit(batch(page.rows, page.skipped, &projects))
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::{collections::HashSet, fs};

    #[test]
    fn finds_profile_store_and_metadata_without_using_test_reports() {
        let profile = tempfile::tempdir().unwrap();
        let indexed = profile.path().join("IndexedDB");
        let db = indexed.join(LEVELDB);
        fs::create_dir_all(&db).unwrap();
        fs::write(db.join("CURRENT"), "MANIFEST-000001\n").unwrap();
        let cache = profile.path().join(PROJECTS);
        fs::write(&cache, r#"{"12":{"name":"Sample","other":"ignored"}}"#).unwrap();
        for path in [profile.path(), &indexed, &db, &db.join("CURRENT"), &cache] {
            assert_eq!(find_leveldb(path).as_deref(), Some(db.as_path()));
        }
        let reports = profile.path().join("apifox-data/project-12/apiTestReport");
        fs::create_dir_all(&reports).unwrap();
        assert!(find_leveldb(&reports).is_none());
        assert_eq!(project_names(&db).unwrap()["12"].name, "Sample");
    }

    #[test]
    fn associates_cached_projects_and_counts_unusable_snapshots() {
        let projects = HashMap::from([(
            "3".into(),
            CachedProject {
                name: "Demo".into(),
            },
        )]);
        let rows = batch(
            vec![
                json!({"id":"7", "group":"3", "method":"GET", "url":"https://example.test/", "sentAt":1700000000000i64}),
                json!({"id":"8", "method":"GET"}),
            ],
            2,
            &projects,
        );
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.rows[0].group_name, "Demo");
        assert_eq!(rows.skipped, 3);
    }

    #[test]
    #[ignore = "requires a populated local Apifox desktop profile and a Chromium reader"]
    fn reads_local_apifox_history() {
        use super::super::{history_store, import, Provider};

        let batch = super::super::read_all(Provider::Apifox, None, false).unwrap();
        assert!(!batch.rows.is_empty());
        assert!(batch
            .rows
            .iter()
            .all(|r| r.body.is_empty() && r.fields.is_empty()));
        let source_count = batch.rows.len();
        let project_count = batch
            .rows
            .iter()
            .map(|r| &r.group)
            .collect::<HashSet<_>>()
            .len();
        let sample = batch
            .rows
            .iter()
            .find(|r| r.status.is_some() && !r.params.is_empty())
            .unwrap_or(&batch.rows[0]);
        let group = sample.group.clone();
        let (method, url) = (sample.method.clone(), sample.url.clone());
        let (sent_at, status, elapsed) = (sample.sent_at, sample.status, sample.elapsed_ms);
        let (headers, params) = (sample.headers.len(), sample.params.len());

        // All writes, including the wrapped project key, are confined to this temporary project.
        let target = tempfile::Builder::new()
            .prefix("posttool-apifox-e2e-")
            .tempdir()
            .unwrap();
        let expected = batch.rows.iter().filter(|r| r.group == group).count();
        let store = history_store::Project::default_project(target.path());
        let first = import(store, Provider::Apifox, None, &group, true).unwrap();
        assert_eq!(first.imported, expected);
        let again = import(store, Provider::Apifox, None, &group, true).unwrap();
        assert_eq!(again.imported, 0);
        assert_eq!(again.duplicates, first.imported);

        let db = history_store::database(target.path()).unwrap();
        let (id, ciphertext, nonce): (String, Vec<u8>, Vec<u8>) = db.query_row(
            "SELECT id,payload,nonce FROM documents WHERE kind='imported_history' AND updated=?1 AND method=?2 AND url=?3 LIMIT 1",
            rusqlite::params![sent_at, method, url],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(nonce.len(), 12);
        assert!(serde_json::from_slice::<Value>(&ciphertext).is_err());
        let restored = store.get(&id).unwrap();
        // Keep failure output free of the actual method, URL, parameters and credentials.
        assert!(restored["source"] == "Apifox" && restored["sourceGroup"] == group);
        assert!(restored["sentAt"].as_i64() == Some(sent_at));
        assert!(restored["status"].as_u64() == status.map(u64::from));
        assert!(restored["elapsedMs"].as_u64() == elapsed);
        let request = &restored["request"];
        assert!(request["method"] == method && request["url"] == url);
        assert!(request["headers"]
            .as_array()
            .is_some_and(|p| p.len() == headers));
        assert!(request["params"]
            .as_array()
            .is_some_and(|p| p.len() == params));
        let mut ids = db
            .prepare("SELECT id FROM documents WHERE kind='imported_history'")
            .unwrap();
        let mut bodies = 0;
        let mut body_bytes = 0;
        for id in ids.query_map([], |r| r.get::<_, String>(0)).unwrap() {
            let doc = store.get(&id.unwrap()).unwrap();
            if doc["request"]["bodyMode"] != "none" {
                bodies += 1;
                body_bytes += doc["request"]["body"].as_str().unwrap_or_default().len();
            }
        }
        println!(
            "Apifox temporary import: {source_count} rows in {project_count} projects, {} imported, {bodies} with bodies ({body_bytes} raw text bytes), {} duplicates on retry, {} skipped",
            first.imported, again.duplicates, first.skipped
        );
    }
}
