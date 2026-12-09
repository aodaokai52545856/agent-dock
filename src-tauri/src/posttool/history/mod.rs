//! Import sent requests into one PostTool project. Source stores are read-only.
mod apifox;
mod chromium;
pub mod collections;
mod postman;

use super::{history_store, storage};
use serde::{Deserialize, Serialize};
use serde_json::json;
use sha2::{Digest, Sha256};
use std::{collections::BTreeMap, path::Path};
use tauri::AppHandle;
use uuid::Uuid;

#[derive(Default)]
struct HistoryBatch {
    rows: Vec<HistoryRow>,
    skipped: usize,
}

type BatchVisitor<'a> = dyn FnMut(HistoryBatch) -> Result<(), String> + 'a;

#[derive(Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct HistoryRow {
    id: String,
    group: String,
    group_name: String,
    name: String,
    method: String,
    url: String,
    sent_at: i64,
    status: Option<u16>,
    elapsed_ms: Option<u64>,
    headers: Vec<HistoryPair>,
    params: Vec<HistoryPair>,
    body_mode: String,
    body: String,
    fields: Vec<HistoryPair>,
}

#[derive(Serialize, Deserialize)]
struct HistoryPair {
    key: String,
    value: String,
    enabled: bool,
}

#[derive(Clone, Copy, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Apifox,
    Postman,
}

impl Provider {
    fn name(self) -> &'static str {
        match self {
            Self::Apifox => "Apifox",
            Self::Postman => "Postman",
        }
    }
    fn read(
        self,
        path: Option<&Path>,
        include_body: bool,
        group: Option<&str>,
        visit: &mut BatchVisitor<'_>,
    ) -> Result<(), String> {
        match self {
            Self::Apifox => apifox::read(path, include_body, group, visit),
            Self::Postman => postman::read(path, include_body, group, visit),
        }
    }
}

#[derive(Serialize)]
pub struct SourceGroup {
    id: String,
    name: String,
    count: usize,
}
#[derive(Serialize)]
pub struct Preview {
    groups: Vec<SourceGroup>,
    skipped: usize,
}

fn preview(provider: Provider, path: Option<&Path>) -> Result<Preview, String> {
    let mut groups = BTreeMap::new();
    let mut skipped = 0usize;
    provider.read(path, false, None, &mut |batch| {
        skipped = skipped.saturating_add(batch.skipped);
        for row in batch.rows {
            let group = groups
                .entry(row.group.clone())
                .or_insert_with(|| SourceGroup {
                    name: if row.group_name.is_empty() {
                        if row.group.is_empty() {
                            "未标注来源项目".into()
                        } else {
                            row.group.clone()
                        }
                    } else {
                        row.group_name
                    },
                    id: row.group,
                    count: 0,
                });
            group.count += 1;
        }
        Ok(())
    })?;
    let mut groups: Vec<_> = groups.into_values().collect();
    groups.sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
    Ok(Preview { groups, skipped })
}

#[tauri::command]
pub async fn posttool_history_preview(
    provider: Provider,
    path: Option<String>,
) -> Result<Preview, String> {
    tauri::async_runtime::spawn_blocking(move || preview(provider, path.as_deref().map(Path::new)))
        .await
        .map_err(super::err)?
}

fn sensitive(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    [
        "auth",
        "cookie",
        "token",
        "secret",
        "key",
        "password",
        "passwd",
        "credential",
        "signature",
    ]
    .iter()
    .any(|part| key.contains(part))
}

fn redact(pairs: &mut [HistoryPair]) {
    for p in pairs.iter_mut().filter(|p| sensitive(&p.key)) {
        p.value = "[redacted]".into();
    }
}

// Postman can retain an environment variable in the sent request configuration.
// Keep it editable so PostTool can resolve it against the selected environment on send.
fn editable_target(raw: &str) -> Option<(String, Vec<HistoryPair>)> {
    if raw.chars().any(char::is_control) {
        return None;
    }
    let raw = raw.split('#').next()?;
    let (base, query) = raw.split_once('?').unwrap_or((raw, ""));
    let mut parser = reqwest::Url::parse("https://posttool.invalid/").ok()?;
    let target = if base.contains("{{") && base.contains("}}") {
        if let Some(rest) = base.strip_prefix("{{") {
            let (var, suffix) = rest.split_once("}}")?;
            if var.trim().is_empty() || !(suffix.is_empty() || suffix.starts_with('/')) {
                return None;
            }
            base.to_owned()
        } else {
            let (scheme, rest) = base.split_once("://")?;
            if !matches!(scheme.to_ascii_lowercase().as_str(), "http" | "https") {
                return None;
            }
            let (authority, path) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
            format!("{scheme}://{}{path}", authority.rsplit('@').next()?)
        }
    } else {
        parser = reqwest::Url::parse(base).ok()?;
        if !matches!(parser.scheme(), "http" | "https") {
            return None;
        }
        parser.set_username("").ok()?;
        parser.set_password(None).ok()?;
        parser.to_string()
    };
    parser.set_query(Some(query));
    let params = parser
        .query_pairs()
        .map(|(k, v)| HistoryPair {
            key: k.into_owned(),
            value: v.into_owned(),
            enabled: true,
        })
        .collect();
    Some((target, params))
}

fn document(
    provider: Provider,
    mut row: HistoryRow,
    include_body: bool,
) -> Option<storage::Document> {
    if row.id.is_empty()
        || row.sent_at <= 0
        || reqwest::Method::from_bytes(row.method.as_bytes()).is_err()
        || row.method.len() > 32
        || row.url.len() > 8192
        || row.headers.len() > 512
        || row.params.len() > 512
        || row.fields.len() > 512
    {
        return None;
    }
    let (display_url, wire_pairs) = editable_target(&row.url)?;
    // A source may store both queryParams and their wire representation in the URL.
    if !wire_pairs.is_empty() {
        if wire_pairs.len() > 512 {
            return None;
        }
        row.params
            .retain(|p| !p.enabled || !wire_pairs.iter().any(|wire| wire.key == p.key));
        row.params.splice(..0, wire_pairs);
    }
    if row.params.len() > 512 {
        return None;
    }
    redact(&mut row.params);
    row.headers.retain(|p| {
        !matches!(
            p.key.to_ascii_lowercase().as_str(),
            "host" | "content-length" | "connection" | "transfer-encoding"
        ) && !(row.body_mode == "multipart" && p.key.eq_ignore_ascii_case("content-type"))
    });
    redact(&mut row.headers);
    if !include_body
        || !matches!(
            row.body_mode.as_str(),
            "text" | "json" | "xml" | "html" | "urlencoded" | "multipart"
        )
    {
        row.body_mode = "none".into();
        row.body.clear();
        row.fields.clear();
    }
    redact(&mut row.fields);
    // Native IDs are only unique within their app/workspace. The same sent record gets
    // the same UUID on a later import, including when imported from a backup copy.
    let identity = serde_json::to_vec(&(provider.name(), &row.group, &row.id)).ok()?;
    let hash = Sha256::digest(identity);
    let id = Uuid::from_bytes(hash[..16].try_into().ok()?).to_string();
    // The index is plaintext. Keep query strings and credentials in the encrypted payload.
    let name = if row.name.trim().is_empty() || row.name.contains("://") || row.name.contains('?') {
        display_url.clone()
    } else {
        row.name
    };
    let name: String = name.chars().take(250).collect();
    let method = row.method.to_ascii_uppercase();
    let payload = json!({
        "source": provider.name(), "sourceGroup": row.group, "sourceGroupName": row.group_name,
        "sentAt": row.sent_at, "status": row.status, "elapsedMs": row.elapsed_ms,
        "request": { "id": id, "name": name, "parent": "", "method": method, "url": display_url,
            "headers": row.headers, "params": row.params, "bodyMode": row.body_mode, "body": row.body,
            "fields": row.fields, "auth": {"type":"none"} }
    });
    Some(storage::Document {
        id,
        kind: "imported_history".into(),
        parent: String::new(),
        name,
        method,
        url: display_url,
        updated: row.sent_at,
        payload,
    })
}

#[derive(Serialize, Default)]
pub struct ImportReport {
    imported: usize,
    enriched: usize,
    duplicates: usize,
    skipped: usize,
}

fn import_batches(
    store: history_store::Project<'_>,
    provider: Provider,
    group: &str,
    include_body: bool,
    read: impl FnOnce(&mut BatchVisitor<'_>) -> Result<(), String>,
) -> Result<ImportReport, String> {
    let mut report = ImportReport::default();
    let mut count = 0;
    (report.imported, report.enriched) = storage::import_history_documents(store, |save| {
        read(&mut |batch| {
            report.skipped = report.skipped.saturating_add(batch.skipped);
            for row in batch.rows.into_iter().filter(|row| row.group == group) {
                if let Some(doc) = document(provider, row, include_body) {
                    save(doc)?;
                    count += 1;
                } else {
                    report.skipped = report.skipped.saturating_add(1);
                }
            }
            Ok(())
        })
    })?;
    report.duplicates = count - report.imported - report.enriched;
    Ok(report)
}

fn import(
    store: history_store::Project<'_>,
    provider: Provider,
    path: Option<&Path>,
    group: &str,
    include_body: bool,
) -> Result<ImportReport, String> {
    import_batches(store, provider, group, include_body, |visit| {
        provider.read(path, include_body, Some(group), visit)
    })
}

#[tauri::command]
pub async fn posttool_history_import(
    app: AppHandle,
    project_id: Option<String>,
    provider: Provider,
    path: Option<String>,
    group: String,
    include_body: bool,
) -> Result<ImportReport, String> {
    tauri::async_runtime::spawn_blocking(move || {
        history_store::with_project(&app, project_id.as_deref(), |store| {
            import(
                store,
                provider,
                path.as_deref().map(Path::new),
                &group,
                include_body,
            )
        })
    })
    .await
    .map_err(super::err)?
}

#[cfg(test)]
fn read_all(
    provider: Provider,
    path: Option<&Path>,
    include_body: bool,
) -> Result<HistoryBatch, String> {
    let mut all = HistoryBatch::default();
    provider.read(path, include_body, None, &mut |page| {
        all.rows.extend(page.rows);
        all.skipped = all.skipped.saturating_add(page.skipped);
        Ok(())
    })?;
    Ok(all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row() -> HistoryRow {
        HistoryRow {
            id: "send-1".into(),
            group: "team-a".into(),
            group_name: "API".into(),
            method: "POST".into(),
            url: "https://name:pass@example.test/a?q=1&q=2&token=private".into(),
            sent_at: 1_700_000_000_000,
            status: Some(201),
            elapsed_ms: Some(48),
            body_mode: "json".into(),
            body: r#"{"saved":true}"#.into(),
            headers: vec![HistoryPair {
                key: "Cookie".into(),
                value: "private".into(),
                enabled: true,
            }],
            params: vec![HistoryPair {
                key: "q".into(),
                value: "2".into(),
                enabled: true,
            }],
            ..Default::default()
        }
    }

    #[test]
    fn imported_request_is_editable_and_sensitive_values_stay_out_of_the_index() {
        let doc = document(Provider::Postman, row(), false).unwrap();
        assert_eq!(doc.url, "https://example.test/a");
        assert_eq!(doc.name, doc.url);
        assert_eq!(doc.updated, 1_700_000_000_000);
        let request = &doc.payload["request"];
        assert_eq!(request["headers"][0]["value"], "[redacted]");
        assert_eq!(request["params"].as_array().unwrap().len(), 3);
        assert_eq!(request["params"][2]["value"], "[redacted]");
        assert_eq!(request["body"], "");
        assert_eq!(doc.payload["status"], 201);
        let mut template = row();
        template.url = "{{baseUrl}}/users/{{id}}?page=2".into();
        let doc = document(Provider::Postman, template, true).unwrap();
        assert_eq!(doc.url, "{{baseUrl}}/users/{{id}}");
        assert_eq!(doc.payload["request"]["bodyMode"], "json");
    }

    #[test]
    fn importing_again_can_add_a_missing_body_without_duplicating_a_send() {
        let dir = tempfile::tempdir().unwrap();
        let store = history_store::Project::default_project(dir.path());
        let batch = || HistoryBatch {
            rows: vec![row()],
            skipped: 0,
        };
        let run = |group: &str, body| {
            import_batches(
                store,
                Provider::Postman,
                group,
                body,
                |visit| visit(batch()),
            )
            .unwrap()
        };
        assert_eq!(run("team-b", true).imported, 0);
        assert_eq!(run("team-a", false).imported, 1);
        assert_eq!(run("team-a", false).duplicates, 1);
        assert_eq!(run("team-a", true).enriched, 1);
        assert_eq!(run("team-a", true).duplicates, 1);
        assert_eq!(run("team-a", false).duplicates, 1);
        let id = document(Provider::Postman, row(), false).unwrap().id;
        let saved = store.get(&id).unwrap();
        assert_eq!(saved["request"]["body"], row().body);
        assert_eq!(saved["sentAt"], row().sent_at);
    }

    #[test]
    fn interrupted_import_keeps_prior_history_and_discards_all_staged_pages() {
        let dir = tempfile::tempdir().unwrap();
        let store = history_store::Project::default_project(dir.path());
        let batch = |r| HistoryBatch {
            rows: vec![r],
            skipped: 0,
        };
        import_batches(store, Provider::Apifox, "team-a", false, |visit| {
            visit(batch(row()))
        })
        .unwrap();
        let result = import_batches(store, Provider::Apifox, "team-a", true, |visit| {
            visit(batch(row()))?;
            let mut second = row();
            second.id = "send-2".into();
            visit(batch(second))?;
            Err("source interrupted".into())
        });
        assert!(result.is_err());
        let db = history_store::database(dir.path()).unwrap();
        assert_eq!(
            db.query_row("SELECT count(*) FROM documents", [], |r| r
                .get::<_, usize>(0))
                .unwrap(),
            1
        );
        let id = document(Provider::Apifox, row(), false).unwrap().id;
        assert_eq!(store.get(&id).unwrap()["request"]["bodyMode"], "none");
    }
}
