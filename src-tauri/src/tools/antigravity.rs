use super::{matches_cwd, resolve_binary, truncate_title, RenameKind, SessionRow, ToolId};
use crate::{platform, state::AppSettings};
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, SystemTime};
use tauri::Url;
use uuid::Uuid;

const CLI_APP_DATA: &str = "antigravity-cli";

fn data_root() -> Option<PathBuf> {
    Some(dirs::home_dir()?.join(".gemini").join(CLI_APP_DATA))
}

pub(crate) fn find_session_transcript(cwd: &str, id: &str) -> Option<PathBuf> {
    find_transcript_in(&data_root()?, cwd, id)
}

fn project_has_session(root: &Path, cwd: &str, id: &str) -> bool {
    canonical_id(id) && list_sessions_in(root, cwd).iter().any(|row| row.id == id)
}

fn find_transcript_in(root: &Path, cwd: &str, id: &str) -> Option<PathBuf> {
    if !project_has_session(root, cwd, id) {
        return None;
    }
    transcript_path(&root.join("brain").canonicalize().ok()?, id)
}

pub(crate) fn transcript_path(canonical_brain: &Path, id: &str) -> Option<PathBuf> {
    let session = canonical_brain.join(id);
    let logs = session.join(".system_generated").join("logs");
    ["transcript_full.jsonl", "transcript.jsonl"]
        .iter()
        .filter_map(|name| logs.join(name).canonicalize().ok())
        .find(|file| file.starts_with(&session) && file.is_file())
}

pub fn list_sessions(cwd: &str) -> Result<Vec<SessionRow>, String> {
    let Some(root) = data_root() else {
        return Ok(Vec::new());
    };
    Ok(list_sessions_in(&root, cwd))
}

pub fn delete_session(cwd: &str, id: &str, settings: &AppSettings) -> Result<(), String> {
    let root = data_root().ok_or("找不到 Antigravity 会话目录")?;
    let mut agy = Command::new(resolve_binary(ToolId::Antigravity, settings)?);
    platform::prepare_command(&mut agy);
    platform::apply_no_window(&mut agy);
    delete_session_in(&root, cwd, id, agy)
}

fn delete_session_in(root: &Path, cwd: &str, id: &str, mut agy: Command) -> Result<(), String> {
    // agy accepts prefixes and searches across projects. Dock only deletes an exact project row.
    if !project_has_session(root, cwd, id) {
        return Err("当前项目中找不到这个 Antigravity 会话，请刷新会话列表。".into());
    }
    let output = agy
        .args(["conversations", "clean", "--yes", id])
        .current_dir(cwd)
        .output()
        .map_err(|err| format!("无法启动 Antigravity CLI：{err}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        let detail = stderr
            .lines()
            .chain(stdout.lines())
            .find(|line| !line.trim().is_empty())
            .map(|line| truncate_title(line, 240))
            .unwrap_or_else(|| output.status.to_string());
        return Err(format!(
            "Antigravity 删除失败（{detail}）。请确认当前 CLI 支持 conversations clean。"
        ));
    }
    // clean exits successfully even when an active conversation or subagent was skipped.
    let conversations = root.join("conversations");
    for extension in ["db", "pb"] {
        let file = conversations.join(format!("{id}.{extension}"));
        if file
            .try_exists()
            .map_err(|err| format!("无法核实 Antigravity 删除结果：{err}"))?
        {
            return Err(
                "Antigravity 未删除该会话。请关闭占用它或其子会话的其他窗口后重试。".into(),
            );
        }
    }
    if project_has_session(root, cwd, id) {
        return Err("Antigravity 仍列有该会话，请在终端使用 /resume 查看。".into());
    }
    Ok(())
}

fn list_sessions_in(root: &Path, cwd: &str) -> Vec<SessionRow> {
    let cache = read_cache(&root.join("cache").join("conversation_metadata.json"));
    let files = fs::read_dir(root.join("conversations"));
    let files_available = files.is_ok();
    let mut pending: HashSet<String> = files
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            let id = name
                .strip_suffix(".db")
                .or_else(|| name.strip_suffix(".pb"))?;
            canonical_id(id).then(|| id.to_owned())
        })
        .collect();
    let database = read_summaries(&root.join("conversation_summaries.db"), &cache, cwd);
    let database_available = database.is_ok();
    let (mut rows, indexed) = database.unwrap_or_default();
    pending.retain(|id| !indexed.contains(id));
    for (id, entry) in cache.conversations {
        // agy clean can leave stale cache entries even when there is no summaries database.
        if (database_available || files_available) && !pending.contains(&id) {
            continue;
        }
        if hidden_entry(&entry) {
            pending.remove(&id);
            continue;
        }
        let Ok(summary) = CachedSummary::deserialize(&entry["summary"]) else {
            continue;
        };
        if summary.app_data_dir != CLI_APP_DATA {
            pending.remove(&id);
            continue;
        }
        let uris = summary.workspace_uris.unwrap_or_default();
        if !uris.is_empty() {
            pending.remove(&id);
            if let Some(row) = session_row(&id, &summary.title, &summary.updated_at, &uris, cwd) {
                rows.push(row);
            }
        }
    }
    if !pending.is_empty() {
        recover_input_history(&root.join("history.jsonl"), &pending, cwd, &mut rows);
    }
    rows.sort_unstable_by(|a, b| {
        b.updated_at
            .cmp(&a.updated_at)
            .then_with(|| a.id.cmp(&b.id))
    });
    rows
}

fn read_summaries(
    path: &Path,
    cache: &MetadataCache,
    cwd: &str,
) -> rusqlite::Result<(Vec<SessionRow>, HashSet<String>)> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(Duration::from_millis(150))?;
    let mut stmt = conn.prepare(
        "SELECT conversation_id, COALESCE(title, ''), COALESCE(last_modified_time, ''),
                COALESCE(workspace_uris, ''), app_data_dir = ?1 AND COALESCE(parent_conversation_id, '') = ''
         FROM conversation_summaries",
    )?;
    let mut results = stmt.query([CLI_APP_DATA])?;
    let mut rows = Vec::new();
    let mut indexed = HashSet::new();
    while let Some(result) = results.next()? {
        let (Ok(id), Ok(title), Ok(updated_at), Ok(uris)) = (
            result.get::<_, String>(0),
            result.get::<_, String>(1),
            result.get::<_, String>(2),
            result.get::<_, String>(3),
        ) else {
            continue;
        };
        if !result.get::<_, bool>(4).unwrap_or(false)
            || cache.conversations.get(&id).is_some_and(hidden_entry)
        {
            indexed.insert(id);
            continue;
        }
        let Ok(uris) = serde_json::from_str::<Vec<String>>(&uris) else {
            continue;
        };
        if uris.is_empty() {
            continue;
        }
        if let Some(row) = session_row(&id, &title, &updated_at, &uris, cwd) {
            rows.push(row);
        }
        indexed.insert(id);
    }
    Ok((rows, indexed))
}

#[derive(Default, Deserialize)]
struct MetadataCache {
    conversations: HashMap<String, Value>,
}

fn hidden_entry(entry: &Value) -> bool {
    entry["is_internal"] == true
        || entry["summary"]["Internal"] == true
        || entry["summary"]["Cloud"] == true
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct CachedSummary {
    #[serde(default)]
    title: String,
    #[serde(default)]
    updated_at: String,
    #[serde(rename = "WorkspaceURIs")]
    workspace_uris: Option<Vec<String>>,
    app_data_dir: String,
}

fn read_cache(path: &Path) -> MetadataCache {
    fs::read_to_string(path)
        .ok()
        .and_then(|text| serde_json::from_str(text.trim_start_matches('\u{feff}')).ok())
        .unwrap_or_default()
}

fn canonical_id(id: &str) -> bool {
    Uuid::parse_str(id).is_ok_and(|uuid| uuid.hyphenated().to_string() == id)
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct HistoryEntry {
    conversation_id: String,
    workspace: String,
    timestamp: i64,
}

struct InputHistory {
    path: PathBuf,
    length: u64,
    modified: SystemTime,
    entries: HashMap<String, HistoryEntry>,
}

// Read agy's input index only for unindexed conversation files. Cache the tiny
// per-ID metadata across project refreshes; never open the conversation bodies.
fn recover_input_history(
    path: &Path,
    pending: &HashSet<String>,
    cwd: &str,
    rows: &mut Vec<SessionRow>,
) {
    static LAST: Mutex<Option<InputHistory>> = Mutex::new(None);
    let Ok(file) = fs::File::open(path) else {
        return;
    };
    let Ok(metadata) = file.metadata() else {
        return;
    };
    let Ok(modified) = metadata.modified() else {
        return;
    };
    let mut cache = LAST.lock().unwrap_or_else(|err| err.into_inner());
    if !cache
        .as_ref()
        .is_some_and(|h| h.path == path && h.length == metadata.len() && h.modified == modified)
    {
        let mut entries = HashMap::new();
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        loop {
            line.clear();
            match reader.read_until(b'\n', &mut line) {
                Ok(0) => break,
                Err(_) => return,
                Ok(_) => {}
            }
            if let Ok(entry) = serde_json::from_slice::<HistoryEntry>(&line) {
                entries.insert(entry.conversation_id.clone(), entry);
            }
        }
        *cache = Some(InputHistory {
            path: path.to_owned(),
            length: metadata.len(),
            modified,
            entries,
        });
    }
    if let Some(history) = cache.as_ref() {
        for id in pending {
            if let Some(entry) = history
                .entries
                .get(id)
                .filter(|entry| matches_cwd(&entry.workspace, cwd))
            {
                rows.push(make_row(id, "", entry.timestamp, cwd));
            }
        }
    }
}

fn session_row(
    id: &str,
    title: &str,
    updated_at: &str,
    uris: &[String],
    cwd: &str,
) -> Option<SessionRow> {
    if !canonical_id(id) || !uris.iter().any(|uri| belongs_to_workspace(uri, cwd)) {
        return None;
    }
    let updated_at = chrono::DateTime::parse_from_rfc3339(updated_at)
        .or_else(|_| chrono::DateTime::parse_from_str(updated_at, "%Y-%m-%d %H:%M:%S%.f%:z"))
        .map(|time| time.timestamp_millis())
        .unwrap_or_default();
    Some(make_row(id, title, updated_at, cwd))
}

fn make_row(id: &str, title: &str, updated_at: i64, cwd: &str) -> SessionRow {
    let title = if title.trim().is_empty() {
        format!("Antigravity · {}", &id[..8])
    } else {
        truncate_title(title, 80)
    };
    SessionRow {
        profile_id: None,
        tool_id: ToolId::Antigravity,
        id: id.to_owned(),
        title,
        cwd: cwd.to_owned(),
        updated_at,
        rename_kind: RenameKind::Overlay,
        account: None,
    }
}

fn belongs_to_workspace(uri: &str, cwd: &str) -> bool {
    Url::parse(uri)
        .ok()
        .and_then(|url| url.to_file_path().ok())
        .and_then(|path| path.into_os_string().into_string().ok())
        .is_some_and(|path| matches_cwd(&path, cwd))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use tempfile::tempdir;

    const RECENT: &str = "12345678-1234-1234-1234-123456789abc";
    const OLDER: &str = "00000000-1234-1234-1234-123456789abc";
    const FOREIGN: &str = "55555555-1234-1234-1234-123456789abc";

    #[cfg(windows)]
    const WORKSPACE_URI: &str = "file:///D:/Projects/Dock%20Dev";
    #[cfg(windows)]
    const WORKSPACE: &str = r"d:\projects\dock dev\";
    #[cfg(not(windows))]
    const WORKSPACE_URI: &str = "file:///projects/dock%20dev";
    #[cfg(not(windows))]
    const WORKSPACE: &str = "/projects/dock dev";

    #[test]
    fn clean_uses_the_exact_project_id_and_checks_that_the_session_disappeared() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let cwd = root.to_str().unwrap();
        let conversations = root.join("conversations");
        fs::create_dir(&conversations).unwrap();
        let cache = root.join("cache");
        fs::create_dir(&cache).unwrap();
        let summary = |path: &Path| {
            json!({"summary": {
                "AppDataDir": CLI_APP_DATA, "WorkspaceURIs": [Url::from_directory_path(path).unwrap().as_str()]
            }})
        };
        // clean leaves this cache behind. Both .db and legacy .pb histories can be listed from it.
        fs::write(cache.join("conversation_metadata.json"), json!({"conversations": {
            (RECENT): summary(root), (OLDER): summary(root), (FOREIGN): summary(&root.join("other"))
        }}).to_string()).unwrap();
        for name in [
            format!("{RECENT}.db"),
            format!("{OLDER}.pb"),
            format!("{FOREIGN}.db"),
        ] {
            fs::write(conversations.join(name), []).unwrap();
        }

        #[cfg(windows)]
        let (name, script) = (
            "agy.cmd",
            r#"@echo off
if not "%1 %2 %3"=="conversations clean --yes" exit /b 7
if exist busy exit /b 0
move "conversations\%4.db" "%4.cleaned" >nul
"#,
        );
        #[cfg(not(windows))]
        let (name, script) = (
            "agy",
            r#"#!/bin/sh
[ "$1 $2 $3" = "conversations clean --yes" ] || exit 7
[ -f busy ] || mv "conversations/$4.db" "$4.cleaned"
"#,
        );
        let bin = root.join(name);
        fs::write(&bin, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(&bin, fs::Permissions::from_mode(0o700)).unwrap();
        }
        let delete = |id| delete_session_in(root, cwd, id, Command::new(&bin));
        for invalid in [FOREIGN, &RECENT[..8], "--older-than"] {
            assert!(delete(invalid).unwrap_err().contains("当前项目"));
        }
        let busy = root.join("busy");
        fs::write(&busy, []).unwrap();
        assert!(delete(RECENT).unwrap_err().contains("占用"));
        fs::remove_file(busy).unwrap();
        delete(RECENT).unwrap();
        assert!(conversations.join(format!("{FOREIGN}.db")).is_file());
        assert_eq!(
            list_sessions_in(root, cwd)
                .iter()
                .map(|row| row.id.as_str())
                .collect::<Vec<_>>(),
            [OLDER]
        );
    }

    #[test]
    fn transcript_lookup_uses_project_history_and_prefers_the_full_log() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        fs::create_dir(root.join("conversations")).unwrap();
        fs::write(root.join("conversations").join(format!("{RECENT}.db")), []).unwrap();
        fs::write(
            root.join("history.jsonl"),
            json!({
                "conversationId": RECENT, "workspace": WORKSPACE, "timestamp": 1
            })
            .to_string(),
        )
        .unwrap();
        let logs = root
            .join("brain")
            .join(RECENT)
            .join(".system_generated/logs");
        fs::create_dir_all(&logs).unwrap();
        for name in ["transcript.jsonl", "transcript_full.jsonl"] {
            let file = logs.join(name);
            fs::write(&file, []).unwrap();
            assert_eq!(
                find_transcript_in(root, WORKSPACE, RECENT),
                Some(file.canonicalize().unwrap())
            );
        }
        assert!(find_transcript_in(root, "/other-project", RECENT).is_none());
        assert!(find_transcript_in(root, WORKSPACE, "../brain").is_none());
    }

    #[test]
    fn reads_workspace_history_with_cli_cache_when_database_is_missing() {
        let dir = tempdir().unwrap();
        let cache_dir = dir.path().join("cache");
        fs::create_dir(&cache_dir).unwrap();
        let entry = |at: &str, uri: &str, source: &str, cloud| {
            json!({"summary": {
                "Title": "Local conversation", "UpdatedAt": at, "WorkspaceURIs": [uri],
                "AppDataDir": source, "Cloud": cloud
            }})
        };
        let recent = "2026-11-23T03:04:05Z";
        let older = "2026-11-20T03:04:05Z";
        let metadata = json!({"conversations": {
            (RECENT): entry(recent, WORKSPACE_URI, CLI_APP_DATA, false),
            (OLDER): entry(older, WORKSPACE_URI, CLI_APP_DATA, false),
            (FOREIGN): entry(recent, &format!("{WORKSPACE_URI}/another"), CLI_APP_DATA, false),
            "a2345678-1234-1234-1234-123456789abc": entry(recent, WORKSPACE_URI, "antigravity", false),
            "b2345678-1234-1234-1234-123456789abc": entry(recent, WORKSPACE_URI, CLI_APP_DATA, true),
            "c2345678-1234-1234-1234-123456789abc": {"is_internal": true, "summary": null},
            "invalid": entry(recent, WORKSPACE_URI, CLI_APP_DATA, false),
        }});
        fs::write(
            cache_dir.join("conversation_metadata.json"),
            metadata.to_string(),
        )
        .unwrap();

        let rows = list_sessions_in(dir.path(), WORKSPACE);
        assert_eq!(
            rows.iter().map(|row| row.id.as_str()).collect::<Vec<_>>(),
            [RECENT, OLDER]
        );
        assert_eq!(rows[0].title, "Local conversation");
        assert_eq!(rows[0].rename_kind, RenameKind::Overlay);
        assert!(rows[0].updated_at > rows[1].updated_at);
    }

    #[test]
    fn prefers_read_only_database_and_excludes_nested_sessions() {
        let dir = tempdir().unwrap();
        let cache_dir = dir.path().join("cache");
        fs::create_dir(&cache_dir).unwrap();
        let hidden_id = "aaaaaaaa-1234-1234-1234-123456789abc";
        let metadata = json!({"conversations": {
            (OLDER): {"summary": {
                "Title": "Stale local conversation",
                "UpdatedAt": "2026-11-20T03:04:05Z",
                "WorkspaceURIs": [WORKSPACE_URI],
                "AppDataDir": CLI_APP_DATA,
            }},
            (hidden_id): {"summary": {"Cloud": true}}
        }});
        fs::write(
            cache_dir.join("conversation_metadata.json"),
            metadata.to_string(),
        )
        .unwrap();
        let path = dir.path().join("conversation_summaries.db");
        let conn = Connection::open(&path).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (
                conversation_id TEXT, title TEXT, last_modified_time DATETIME,
                workspace_uris TEXT, app_data_dir TEXT, parent_conversation_id TEXT
             );",
        )
        .unwrap();
        let uris = json!([WORKSPACE_URI]).to_string();
        let conversations = dir.path().join("conversations");
        fs::create_dir(&conversations).unwrap();
        // A child also has its own conversation file and can have stale cache metadata.
        fs::write(conversations.join(format!("{OLDER}.db")), []).unwrap();
        for (id, parent, data_dir) in [
            (RECENT, "", CLI_APP_DATA),
            (OLDER, RECENT, CLI_APP_DATA),
            (FOREIGN, "", "antigravity"),
            (hidden_id, "", CLI_APP_DATA),
            ("invalid", "", CLI_APP_DATA),
        ] {
            conn.execute(
                "INSERT INTO conversation_summaries VALUES (?1, '', '2026-11-23 03:04:05.1234567+00:00', ?2, ?3, ?4)",
                rusqlite::params![id, &uris, data_dir, parent],
            )
            .unwrap();
        }
        conn.execute(
            "INSERT INTO conversation_summaries VALUES ('bad row', NULL, NULL, NULL, ?1, '')",
            [CLI_APP_DATA],
        )
        .unwrap();
        drop(conn);

        let rows = list_sessions_in(dir.path(), WORKSPACE);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].id, RECENT);
        assert_eq!(rows[0].title, "Antigravity · 12345678");
        assert_eq!(rows[0].updated_at, 1_795_403_045_123);

        let conn = Connection::open(path).unwrap();
        conn.execute("DELETE FROM conversation_summaries", [])
            .unwrap();
        drop(conn);
        fs::remove_file(conversations.join(format!("{OLDER}.db"))).unwrap();
        assert!(list_sessions_in(dir.path(), WORKSPACE).is_empty());
    }

    #[test]
    fn recovers_closed_sessions_by_exact_id_from_cache_and_input_index() {
        let dir = tempdir().unwrap();
        let root = dir.path();
        let conversations = root.join("conversations");
        fs::create_dir(&conversations).unwrap();
        for id in [RECENT, OLDER, FOREIGN] {
            fs::write(conversations.join(format!("{id}.db")), []).unwrap();
        }
        let conn = Connection::open(root.join("conversation_summaries.db")).unwrap();
        conn.execute_batch(
            "CREATE TABLE conversation_summaries (conversation_id, title, last_modified_time, workspace_uris, app_data_dir, parent_conversation_id);",
        ).unwrap();
        let cache = root.join("cache");
        fs::create_dir(&cache).unwrap();
        let gone = "dddddddd-1234-1234-1234-123456789abc";
        let summary = json!({"summary": {
            "Title": "Cached title", "WorkspaceURIs": [WORKSPACE_URI], "AppDataDir": CLI_APP_DATA
        }});
        fs::write(
            cache.join("conversation_metadata.json"),
            json!({"conversations": {
                (RECENT): summary, (gone): summary,
            }})
            .to_string(),
        )
        .unwrap();
        let history_path = root.join("history.jsonl");
        let input = |id, cwd, at| {
            json!({"conversationId": id, "workspace": cwd, "timestamp": at}).to_string()
        };
        let history = [
            input(OLDER, WORKSPACE, 100),
            "incomplete or malformed record".into(),
            input(gone, WORKSPACE, 200),
            input(FOREIGN, "/different/project", 300),
            input(OLDER, WORKSPACE, 400),
        ]
        .join("\n");
        fs::write(&history_path, history).unwrap();
        let rows = list_sessions_in(root, WORKSPACE);
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            [OLDER, RECENT]
        );
        assert_eq!(rows[0].updated_at, 400);
        assert_eq!(rows[1].title, "Cached title");

        fs::write(&history_path, input(FOREIGN, WORKSPACE, 500)).unwrap();
        let rows = list_sessions_in(root, WORKSPACE);
        assert_eq!(
            rows.iter().map(|r| r.id.as_str()).collect::<Vec<_>>(),
            [FOREIGN, RECENT]
        );
    }
}
