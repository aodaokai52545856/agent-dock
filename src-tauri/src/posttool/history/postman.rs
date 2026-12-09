use super::{chromium, BatchVisitor, HistoryBatch, HistoryPair, HistoryRow, Provider};
use serde_json::Value;
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs,
    path::{Path, PathBuf},
};

const FILE_DB: &str = "file__0.indexeddb.leveldb";
#[path = "postman_json.rs"]
mod json_file;

pub(super) fn read(
    path: Option<&Path>,
    include_body: bool,
    group: Option<&str>,
    visit: &mut BatchVisitor<'_>,
) -> Result<(), String> {
    if let Some(file) = path.filter(|p| p.is_file()) {
        return json_file::read(file, include_body, group, visit);
    }
    let databases = databases(path)?;
    if databases.is_empty() {
        return Err(
            "未找到 Postman 本地历史库。请选择 Postman 数据目录、IndexedDB 目录或历史 JSON 文件。"
                .into(),
        );
    }
    let mut seen = HashSet::new();
    let mut has_history_store = false;
    for db in databases {
        let mut metadata = Metadata::default();
        chromium::read_snapshot(
            &db,
            Provider::Postman,
            include_body,
            group,
            include_str!("read_history.js"),
            &mut |page| {
                if page.store == "history" {
                    has_history_store = true;
                    let mut batch = HistoryBatch {
                        rows: Vec::new(),
                        skipped: page.skipped,
                    };
                    for record in page.rows {
                        add_request(&mut batch, &record, &metadata, include_body, group);
                    }
                    batch
                        .rows
                        .retain(|row| seen.insert((row.group.clone(), row.id.clone())));
                    visit(batch)?;
                } else {
                    for value in page.rows {
                        metadata.add(&page.store, value);
                    }
                }
                Ok(())
            },
        )?;
    }
    if !has_history_store {
        return Err(
            "所选 Postman 数据目录中没有可读取的本地历史表。可另选桌面分区或历史 JSON 文件。"
                .into(),
        );
    }
    Ok(())
}

pub(super) fn databases(path: Option<&Path>) -> Result<BTreeSet<PathBuf>, String> {
    let roots = path.map_or_else(default_roots, |p| vec![p.to_owned()]);
    let mut found = BTreeSet::new();
    for root in roots {
        locate(&root, &mut found)?;
    }
    Ok(found)
}

fn default_roots() -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(config) = dirs::config_dir() {
        roots.push(config.join("Postman"));
        roots.push(config.join("PostmanCanary"));
    }
    #[cfg(target_os = "linux")]
    if let Some(home) = dirs::home_dir() {
        roots.push(home.join("snap/postman/current/.config/Postman"));
        roots.push(home.join(".var/app/com.getpostman.Postman/config/Postman"));
    }
    roots
}

// Electron has used both a single profile and one persistent partition per user.
// Only inspect the IndexedDB paths for the confirmed desktop origin.
fn locate(root: &Path, found: &mut BTreeSet<PathBuf>) -> Result<(), String> {
    if !root.is_dir() {
        return Ok(());
    }
    if root.file_name().is_some_and(|name| name == FILE_DB) {
        found.insert(root.to_owned());
        return Ok(());
    }
    for candidate in [root.join(FILE_DB), root.join("IndexedDB").join(FILE_DB)] {
        if candidate.is_dir() {
            found.insert(candidate);
        }
    }
    let partitions = if root.file_name().is_some_and(|name| name == "Partitions") {
        root.to_owned()
    } else {
        root.join("Partitions")
    };
    if partitions.is_dir() {
        for entry in fs::read_dir(partitions).map_err(|_| "无法读取 Postman 分区目录")? {
            let entry = entry.map_err(|_| "无法读取 Postman 分区目录")?;
            if entry.file_type().is_ok_and(|t| t.is_dir()) {
                let db = entry.path().join("IndexedDB").join(FILE_DB);
                if db.is_dir() {
                    found.insert(db);
                }
            }
        }
    }
    Ok(())
}

#[derive(Default)]
struct Metadata {
    responses: HashMap<String, Value>,
    workspaces: HashMap<String, String>,
}

impl Metadata {
    fn add(&mut self, store: &str, mut value: Value) {
        if store == "workspace" {
            if let (Some(id), Some(name)) = (identifier(&value["id"]), value["name"].as_str()) {
                self.workspaces.insert(id, name.to_owned());
            }
        } else if let Some(id) = identifier(&value["history"]) {
            if let Some(fields) = value.as_object_mut() {
                fields.retain(|k, _| {
                    matches!(
                        k.as_str(),
                        "responseCode" | "code" | "responseTime" | "time"
                    )
                });
                self.responses.insert(id, value);
            }
        }
    }
}

fn add_request(
    batch: &mut HistoryBatch,
    record: &Value,
    metadata: &Metadata,
    include_body: bool,
    group: Option<&str>,
) {
    let workspace = identifier(&record["workspace"]).unwrap_or_else(|| "local".into());
    if group.is_some_and(|g| g != workspace) {
        return;
    }
    match parse_row(record, metadata, workspace, include_body) {
        Some(row) => batch.rows.push(row),
        None => batch.skipped += 1,
    }
}

fn identifier(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.is_empty() && s.len() <= 512 => Some(s.clone()),
        Value::Number(n) => Some(n.to_string()),
        Value::Object(o) => o
            .get("id")?
            .as_str()
            .filter(|s| !s.is_empty() && s.len() <= 512)
            .map(str::to_owned),
        _ => None,
    }
}

fn timestamp(value: &Value) -> Option<i64> {
    if let Some(text) = value.as_str() {
        if let Ok(t) = chrono::DateTime::parse_from_rfc3339(text) {
            return Some(t.timestamp_millis());
        }
    }
    let n = value.as_i64().or_else(|| value.as_str()?.parse().ok())?;
    (n > 0).then(|| if n < 10_000_000_000 { n * 1000 } else { n })
}

fn pairs(value: &Value) -> Option<Vec<HistoryPair>> {
    let Some(items) = value.as_array() else {
        return Some(Vec::new());
    };
    if items.len() > 512 {
        return None;
    }
    let mut result = Vec::new();
    for item in items {
        let Some(key) = item["key"].as_str().filter(|s| !s.is_empty()) else {
            continue;
        };
        if item["type"] == "file" {
            return None;
        }
        let value = match &item["value"] {
            Value::String(s) => s.clone(),
            Value::Number(n) => n.to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Null => String::new(),
            _ => return None,
        };
        result.push(HistoryPair {
            key: key.into(),
            value,
            enabled: item["disabled"] != true && item["enabled"] != false,
        });
    }
    Some(result)
}

fn headers(request: &Value) -> Option<Vec<HistoryPair>> {
    for key in ["headerData", "header", "headers"] {
        if request[key].is_array() {
            return pairs(&request[key]);
        }
    }
    let mut values = Vec::new();
    for line in request["headers"]
        .as_str()
        .unwrap_or_default()
        .lines()
        .filter(|s| !s.trim().is_empty())
    {
        if values.len() == 512 {
            return None;
        }
        let (key, value) = line.split_once(':')?;
        values.push(HistoryPair {
            key: key.trim().into(),
            value: value.trim().into(),
            enabled: true,
        });
    }
    Some(values)
}

fn parse_row(
    record: &Value,
    metadata: &Metadata,
    group: String,
    include_body: bool,
) -> Option<HistoryRow> {
    let id = identifier(&record["id"])?;
    let req = record
        .get("request")
        .filter(|v| v.is_object())
        .unwrap_or(record);
    let url = req["url"]
        .as_str()
        .or_else(|| req["url"]["raw"].as_str())?
        .trim();
    let method = req["method"].as_str()?.trim();
    if url.is_empty()
        || url.len() > 8192
        || url.chars().any(char::is_control)
        || url
            .split(['?', '#'])
            .next()?
            .split_once("://")
            .is_some_and(|(scheme, _)| {
                !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https")
            })
        || method.len() > 32
        || reqwest::Method::from_bytes(method.as_bytes()).is_err()
    {
        return None;
    }
    let sent_at = timestamp(&record["createdAt"]).or_else(|| timestamp(&record["timestamp"]))?;
    let group_name = metadata
        .workspaces
        .get(&group)
        .map(String::as_str)
        .or_else(|| record["workspace"]["name"].as_str())
        .unwrap_or(if group == "local" {
            "Postman 本地工作区"
        } else {
            &group
        })
        .to_owned();
    let response = metadata.responses.get(&id).unwrap_or(&record["response"]);
    let status = [
        &response["responseCode"],
        &response["code"],
        &record["responseCode"],
    ]
    .into_iter()
    .find_map(|value| {
        let code = value.get("code").unwrap_or(value);
        let code = code.as_u64().or_else(|| code.as_str()?.parse().ok())?;
        (100..=599).contains(&code).then_some(code as u16)
    });
    let elapsed_ms = [
        &response["responseTime"],
        &response["time"],
        &record["responseTime"],
    ]
    .into_iter()
    .find_map(|v| v.as_u64().or_else(|| v.as_str()?.parse().ok()));
    // The shared importer merges these with the wire URL without duplicating
    // enabled params; retain disabled entries so the editor can still show them.
    let params = pairs(req.get("queryParams").unwrap_or(&req["url"]["query"]))?;
    let mut row = HistoryRow {
        id,
        group,
        group_name,
        method: method.to_ascii_uppercase(),
        url: url.into(),
        name: record["name"]
            .as_str()
            .or_else(|| req["name"].as_str())
            .unwrap_or_default()
            .into(),
        sent_at,
        status,
        elapsed_ms,
        headers: headers(req)?,
        params,
        body_mode: "none".into(),
        ..Default::default()
    };
    if include_body {
        fill_body(req, &mut row)?;
    }
    Some(row)
}

fn fill_body(request: &Value, row: &mut HistoryRow) -> Option<()> {
    let spec = &request["body"];
    let data = &request["data"];
    let mode = request["dataMode"]
        .as_str()
        .or_else(|| spec["mode"].as_str())
        .unwrap_or("");
    match mode {
        "params" | "formdata" | "urlencoded" => {
            let form = if data.is_array() { data } else { &spec[mode] };
            row.fields = pairs(form)?;
            if !row.fields.is_empty() {
                row.body_mode = if mode == "urlencoded" {
                    "urlencoded"
                } else {
                    "multipart"
                }
                .into();
            }
        }
        "none" => {}
        "" | "raw" => {
            let raw = request["rawModeData"]
                .as_str()
                .filter(|s| !s.is_empty())
                .or_else(|| spec["raw"].as_str())
                .or_else(|| data.as_str());
            if let Some(raw) = raw.filter(|s| !s.is_empty() || mode == "raw") {
                let media = request["rawModeDataType"]
                    .as_str()
                    .or_else(|| spec["options"]["raw"]["language"].as_str())
                    .or_else(|| {
                        row.headers
                            .iter()
                            .find(|p| p.enabled && p.key.eq_ignore_ascii_case("content-type"))
                            .map(|p| p.value.as_str())
                    })
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                row.body_mode = if media.contains("json") {
                    "json"
                } else if media.contains("html") {
                    "html"
                } else if media.contains("xml") {
                    "xml"
                } else {
                    "text"
                }
                .into();
                row.body = raw.into();
            }
        }
        _ => return None, // The recorded file/unsupported encoding cannot be reconstructed.
    }
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(data: &Value, body: bool) -> Result<HistoryBatch, String> {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("history.json");
        fs::write(&file, serde_json::to_vec(data).unwrap()).unwrap();
        super::super::read_all(Provider::Postman, Some(&file), body)
    }

    fn sent() -> Value {
        json!({
            "id":"send-1", "workspace":"work-1", "name":"Create", "method":"post",
            "url":"https://example.test/items?q=%2F&q=2", "queryParams":[{"key":"q","value":"/"}],
            "createdAt":"2024-01-01T00:00:00.000Z",
            "headerData":[{"key":"Content-Type","value":"application/json"},{"key":"X-Off","value":"1","enabled":false}],
            "dataMode":"raw","data":"{\"example\":true}"
        })
    }

    #[test]
    fn reads_named_stores_and_correlates_response_metadata() {
        let mut other = sent();
        other["id"] = json!("send-2");
        let source = json!({
            "history":[sent(), other],
            "history_responses":[{"history":"send-1","responseCode":{"code":201},"time":17,"text":"not imported"}],
            "workspace":[{"id":"work-1","name":"Demo"}],
            "collection_requests":[{"name":"saved but never sent"}]
        });
        let batch = parse(&source, true).unwrap();
        assert_eq!(batch.rows.len(), 2);
        let row = &batch.rows[0];
        assert_eq!(row.group, "work-1");
        assert_eq!(row.group_name, "Demo");
        assert_eq!(row.sent_at, 1704067200000);
        assert_eq!(row.body_mode, "json");
        assert_eq!(row.body, r#"{"example":true}"#);
        assert_eq!(row.method, "POST");
        assert_eq!(row.headers.len(), 2);
        assert!(!row.headers[1].enabled);
        assert_eq!(row.params[0].key, "q");
        assert!(row.url.ends_with("?q=%2F&q=2"));
        assert_eq!(row.status, Some(201));
        assert_eq!(row.elapsed_ms, Some(17));
        assert_eq!(batch.rows[1].status, None);
        assert_eq!(batch.rows[1].elapsed_ms, None);
        assert_ne!(row.id, batch.rows[1].id);
    }

    #[test]
    fn reads_history_export_and_skips_unsent_or_non_http_rows() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("history.json");
        let good = json!({
            "id":"h1", "method":"PATCH", "url":{"raw":"https://example.test"},
            "queryParams":[{"key":"id","value":"1"}], "timestamp":1704067200,
            "dataMode":"urlencoded", "data":[{"key":"a","value":"b","enabled":true}]
        });
        let source = json!({
            "requests":[good, {"id":"no-date","method":"GET","url":"https://example.test"},
                        {"id":"ws","method":"GET","url":"wss://example.test","timestamp":1704067200}],
            "responses":[]
        });
        fs::write(&file, serde_json::to_vec(&source).unwrap()).unwrap();
        let batch = super::super::read_all(Provider::Postman, Some(&file), true).unwrap();
        assert_eq!((batch.rows.len(), batch.skipped), (1, 2));
        let row = &batch.rows[0];
        assert_eq!(row.sent_at, 1704067200000);
        assert_eq!(row.fields[0].value, "b");
        assert_eq!(row.params[0].value, "1");
        let batch = super::super::read_all(Provider::Postman, Some(&file), false).unwrap();
        assert_eq!(batch.rows[0].body_mode, "none");
        assert!(batch.rows[0].body.is_empty() && batch.rows[0].fields.is_empty());
    }

    #[test]
    fn collections_are_not_history_and_binary_files_are_not_replayed() {
        assert!(parse(&json!({"info":{"name":"Collection"},"item":[]}), false).is_err());
        assert!(parse(
            &json!({"order":[],"requests":[sent()],"responses":[]}),
            false
        )
        .is_err());
        assert!(parse(&json!({"requests":[sent()]}), false).is_err());
        let legacy =
            json!({"history":{}, "requests":[sent()], "responses":[], "workspace":"local"});
        assert_eq!(parse(&legacy, false).unwrap().rows.len(), 1);
        let mut file_upload = sent();
        file_upload["dataMode"] = json!("params");
        file_upload["data"] = json!([{"key":"upload","type":"file","value":"example.dat"}]);
        let source = json!({"history":[file_upload]});
        assert_eq!(parse(&source, true).unwrap().skipped, 1);
        assert_eq!(parse(&source, false).unwrap().rows.len(), 1);
    }

    #[test]
    fn streams_large_json_backups_with_metadata_after_the_requests() {
        use std::io::{BufWriter, Write};

        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("history.json");
        let mut out = BufWriter::new(fs::File::create(&file).unwrap());
        out.write_all(b"\xef\xbb\xbf{\"history\":[").unwrap();
        let body_bytes = 17 * 1024 * 1024;
        for i in 0..10_001 {
            let mut record = sent();
            record["id"] = json!(i);
            if i == 0 {
                record["data"] = Value::String("x".repeat(body_bytes));
            } else {
                out.write_all(b",").unwrap();
            }
            serde_json::to_writer(&mut out, &record).unwrap();
        }
        out.write_all(br#"],"workspace":[{"id":"work-1","name":"Late name"}],"history_responses":[{"history":0,"code":201}]}"#).unwrap();
        drop(out);
        let mut count = 0;
        read(Some(&file), true, Some("work-1"), &mut |batch| {
            assert_eq!(batch.skipped, 0);
            for row in batch.rows {
                assert_eq!(row.group_name, "Late name");
                if count == 0 {
                    assert_eq!(row.status, Some(201));
                    assert_eq!(row.body.len(), body_bytes);
                }
                count += 1;
            }
            Ok(())
        })
        .unwrap();
        assert_eq!(count, 10_001);
    }

    #[test]
    fn discovers_main_and_partition_databases_only() {
        let profile = tempfile::tempdir().unwrap();
        let main = profile.path().join("IndexedDB").join(FILE_DB);
        let partition = profile
            .path()
            .join("Partitions/abc/IndexedDB")
            .join(FILE_DB);
        let unrelated = profile.path().join("Cache").join(FILE_DB);
        for path in [&main, &partition, &unrelated] {
            fs::create_dir_all(path).unwrap();
        }
        let mut found = BTreeSet::new();
        locate(profile.path(), &mut found).unwrap();
        locate(&partition, &mut found).unwrap();
        assert_eq!(found, [main, partition].into_iter().collect());
    }
}
