use super::{chromium, HistoryBatch, HistoryRow};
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
struct CachedProject {
    #[serde(default)]
    name: String,
}

fn project_names(db: &Path) -> Option<HashMap<String, CachedProject>> {
    const MAX_BYTES: u64 = 8 * 1024 * 1024;
    let profile = db.parent()?.parent()?;
    let file = File::open(profile.join(PROJECTS)).ok()?;
    if file.metadata().ok()?.len() > MAX_BYTES {
        return None;
    }
    serde_json::from_reader(BufReader::new(file.take(MAX_BYTES + 1))).ok()
}

#[derive(Deserialize)]
struct Projected {
    #[serde(rename = "RequestHistory")]
    rows: Vec<Value>,
    #[serde(default)]
    skipped: usize,
}

fn batch(
    projected: Value,
    projects: &HashMap<String, CachedProject>,
) -> Result<HistoryBatch, String> {
    let data: Projected = serde_json::from_value(projected)
        .map_err(|_| "无法识别 Apifox 请求历史的数据结构。".to_string())?;
    let mut batch = HistoryBatch {
        rows: Vec::with_capacity(data.rows.len()),
        skipped: data.skipped,
    };
    for value in data.rows {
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
    Ok(batch)
}

pub(super) fn read(path: Option<&Path>, include_body: bool) -> Result<HistoryBatch, String> {
    let db = match path {
        Some(path) => find_leveldb(path).ok_or(
            "请选择 Apifox 用户数据目录、IndexedDB 目录或其中的 file__0.indexeddb.leveldb。",
        )?,
        None => {
            default_leveldb().ok_or("没有找到本机 Apifox 桌面请求历史，可手动选择用户数据目录。")?
        }
    };
    let projected = chromium::read_apifox(&db, include_body)?;
    batch(projected, &project_names(&db).unwrap_or_default())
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
        let data = json!({
            "RequestHistory": [
                {"id":"7", "group":"3", "method":"GET", "url":"https://example.test/", "sentAt":1700000000000i64},
                {"id":"8", "method":"GET"}
            ],
            "skipped": 2
        });
        let rows = batch(data, &projects).unwrap();
        assert_eq!(rows.rows.len(), 1);
        assert_eq!(rows.rows[0].group_name, "Demo");
        assert_eq!(rows.skipped, 3);
    }

    #[test]
    #[ignore = "requires a populated local Apifox desktop profile and a Chromium reader"]
    fn reads_local_apifox_history() {
        use super::super::{import, storage, Provider};

        let batch = read(None, false).unwrap();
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
        let first = import(target.path(), Provider::Apifox, batch, &group, false).unwrap();
        assert!(first.imported > 0);
        let again = import(
            target.path(),
            Provider::Apifox,
            read(None, false).unwrap(),
            &group,
            false,
        )
        .unwrap();
        assert_eq!(again.imported, 0);
        assert_eq!(again.duplicates, first.imported);

        let db = storage::connect(target.path()).unwrap();
        let (id, ciphertext, nonce): (String, Vec<u8>, Vec<u8>) = db.query_row(
            "SELECT id,payload,nonce FROM documents WHERE kind='imported_history' AND updated=?1 AND method=?2 AND url=?3 LIMIT 1",
            rusqlite::params![sent_at, method, url],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        ).unwrap();
        assert_eq!(nonce.len(), 12);
        assert!(serde_json::from_slice::<Value>(&ciphertext).is_err());
        let restored = storage::get_document(target.path(), &id).unwrap();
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
        assert!(request["body"] == "" && request["bodyMode"] == "none");
        println!(
            "Apifox temporary import: {source_count} rows in {project_count} projects, {} imported, {} duplicates on retry, {} skipped",
            first.imported, again.duplicates, first.skipped
        );
    }
}
