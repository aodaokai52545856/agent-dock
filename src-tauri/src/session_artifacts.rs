//! Delivered Markdown documents and durable, per-user-turn assistant outputs.
use crate::{
    path_norm::normalize_path,
    session_cite::{SessionDoc, SessionDocBody, SessionPrompt},
    state::Project,
    tools::{self, ToolId},
};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::{
    collections::{BTreeMap, HashSet},
    fs,
    io::{BufRead, BufReader, Read, Seek, SeekFrom},
    path::{Component, Path, PathBuf},
    sync::Mutex,
};
use tauri::{AppHandle, Manager};

const PREFIX: &str = "agent-dock:round:";
static LOCK: Mutex<()> = Mutex::new(());

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Round {
    id: String,
    number: usize,
    prompt: String,
    text: String,
    updated_at: i64,
    complete: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    synthetic: bool,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    html_documents: Vec<String>,
}

#[derive(Default, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
struct Archive {
    source: String,
    cursor: u64,
    modified: i64,
    source_revision: String,
    header: String,
    header_len: u64,
    current: Option<String>,
    rounds: Vec<Round>,
    documents: BTreeMap<String, SessionDoc>,
}

fn digest(text: &str) -> String {
    format!("{:x}", Sha256::digest(text.as_bytes()))
}
fn project_storage(root: &Path, project: &Project) -> PathBuf {
    root.join(digest(&normalize_path(&project.path)))
}
fn archive_path(root: &Path, project: &Project, tool: ToolId, session: &str) -> PathBuf {
    project_storage(root, project).join(format!(
        "{}.json",
        digest(&format!(
            "{}\0{}\0{}",
            normalize_path(&project.path),
            tool.as_str(),
            session
        ))
    ))
}
fn storage(app: &AppHandle) -> Result<PathBuf, String> {
    app.path()
        .app_data_dir()
        .map(|p| p.join("session-artifacts"))
        .map_err(|e| format!("无法定位会话文档存储目录：{e}"))
}
fn load(path: &Path) -> Result<Archive, String> {
    if !path.exists() {
        return Ok(Archive::default());
    }
    let bytes = fs::read(path).map_err(|e| format!("读取会话归档失败：{e}"))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("会话归档格式错误，原文件已保留：{e}"))
}
fn save(path: &Path, archive: &Archive) -> Result<(), String> {
    fs::create_dir_all(path.parent().unwrap()).map_err(|e| format!("创建会话归档目录失败：{e}"))?;
    let bytes = serde_json::to_vec(archive).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, bytes)
        .and_then(|_| fs::rename(&tmp, path))
        .map_err(|e| format!("保存会话总结失败：{e}"))
}

fn source(project: &Project, tool: ToolId, session: &str) -> Option<PathBuf> {
    match tool {
        ToolId::Claude => tools::find_claude_session_file(&project.path, session),
        ToolId::Grokbuild => tools::find_grok_session_dir(&project.path, session)
            .map(|p| p.join("chat_history.jsonl")),
        ToolId::Kimi => {
            tools::find_kimi_session_dir(session).map(|p| p.join("agents/main/wire.jsonl"))
        }
        ToolId::Pi => tools::find_pi_session_file(&project.path, session),
        ToolId::Omp => tools::omp::find_session_file(&project.path, session),
        ToolId::Antigravity => tools::antigravity::find_session_transcript(&project.path, session),
        ToolId::Opencode => Some(
            std::env::var_os("OPENCODE_DB")
                .map(PathBuf::from)
                .map(|p| {
                    if p.is_absolute() {
                        p
                    } else {
                        tools::opencode_home().join(p)
                    }
                })
                .unwrap_or_else(|| tools::opencode_home().join("opencode.db")),
        ),
        ToolId::Dsh => None,
    }
}

pub fn list(
    app: &AppHandle,
    project: &Project,
    tool: ToolId,
    session: &str,
) -> Result<Vec<SessionDoc>, String> {
    list_in(
        &storage(app)?,
        project,
        tool,
        session,
        source(project, tool, session).as_deref(),
    )
}

pub fn list_prompts(
    app: &AppHandle,
    project: &Project,
    tool: ToolId,
    session: &str,
) -> Result<Vec<SessionPrompt>, String> {
    list_prompts_in(
        &storage(app)?,
        project,
        tool,
        session,
        source(project, tool, session).as_deref(),
    )
}

fn sync_archive_in(
    root: &Path,
    project: &Project,
    tool: ToolId,
    session: &str,
    log: Option<&Path>,
) -> Result<Archive, String> {
    if session.trim().is_empty() {
        return Err("请先选择会话。".into());
    }
    let _lock = LOCK.lock().map_err(|_| "会话归档暂不可用。")?;
    let path = archive_path(root, project, tool, session);
    let legacy = root.join(path.file_name().unwrap());
    let migrated = !path.exists() && legacy.is_file();
    let mut archive = load(if migrated { &legacy } else { &path })?;
    let mut changed = migrated;
    // OMP journals are trees. Rebuild from the selected branch instead of
    // appending abandoned branches to the round archive.
    if tool == ToolId::Omp {
        if let Some(log) = log.filter(|p| p.is_file()) {
            archive = Archive::default();
            let entries = tools::omp::entries(log);
            for (offset, value) in tools::omp::branch(&entries).into_iter().enumerate() {
                consume(&mut archive, value, tool, offset as u64);
            }
            archive.source = normalize_path(&log.to_string_lossy());
            archive.cursor = log.metadata().map_err(|e| e.to_string())?.len();
            archive.modified = tools::file_mtime_millis(log);
            archive.header_len = archive.cursor.min(4096);
            archive.header = fingerprint(log, archive.header_len)?;
            changed = true;
        }
    }
    if tool == ToolId::Opencode {
        if let Some(db) = log.filter(|p| p.is_file()) {
            changed |= collect_opencode(&mut archive, db, project, session)?;
        }
    }
    if tool == ToolId::Antigravity {
        if let Some(log) = log.filter(|p| p.is_file()) {
            changed |= collect_antigravity(&mut archive, log, project)?;
        }
    }
    if let Some(log) =
        log.filter(|p| p.is_file() && !matches!(tool, ToolId::Opencode | ToolId::Antigravity))
    {
        let meta = log.metadata().map_err(|e| e.to_string())?;
        let modified = tools::file_mtime_millis(log);
        let name = normalize_path(&log.to_string_lossy());
        let replaced =
            archive.header_len > 0 && fingerprint(log, archive.header_len)? != archive.header;
        if archive.source != name
            || archive.cursor > meta.len()
            || replaced
            || (archive.cursor == meta.len() && archive.modified != modified)
        {
            archive.cursor = 0;
            archive.current = None;
        }
        if archive.source != name || archive.cursor != meta.len() || archive.modified != modified {
            let mut file = fs::File::open(log).map_err(|e| e.to_string())?;
            file.seek(SeekFrom::Start(archive.cursor))
                .map_err(|e| e.to_string())?;
            let mut reader = BufReader::new(file);
            let mut line = Vec::new();
            loop {
                line.clear();
                let offset = archive.cursor;
                let bytes = reader
                    .read_until(b'\n', &mut line)
                    .map_err(|e| format!("读取会话记录失败：{e}"))?;
                if bytes == 0 {
                    break;
                }
                match serde_json::from_slice::<Value>(&line) {
                    Ok(value) => {
                        consume(&mut archive, &value, tool, offset);
                    }
                    Err(_) if !line.ends_with(b"\n") => break, // Resume at this offset once the writer completes the line.
                    Err(_) => {}
                }
                archive.cursor += bytes as u64;
            }
            archive.source = name;
            archive.modified = modified;
            archive.header_len = archive.cursor.min(4096);
            archive.header = fingerprint(log, archive.header_len)?;
            changed = true;
        }
    }
    // Derive deliveries from completed answers, never from prompts, tool inputs,
    // read results or native scratch plans. Rebuild even for unchanged/missing
    // logs so archives created by the old broad collector are cleaned up too.
    let mentions = archive
        .rounds
        .iter()
        .filter(|round| round.complete)
        .flat_map(|round| {
            output_mentions(&round.text, ".md")
                .into_iter()
                .chain(round.html_documents.iter().cloned())
        })
        .collect();
    let previous = std::mem::take(&mut archive.documents);
    // Native Antigravity artifacts live beside .system_generated, two levels above logs.
    let session_dir = if tool == ToolId::Antigravity {
        log.unwrap_or_else(|| Path::new(&archive.source))
            .ancestors()
            .nth(3)
    } else {
        log.and_then(Path::parent)
    }
    .unwrap_or(Path::new(&project.path))
    .to_owned();
    collect_references(&mut archive, project, &session_dir, tool, mentions);
    changed |= archive.documents != previous;
    if changed {
        save(&path, &archive)?;
    }
    Ok(archive)
}

fn list_in(
    root: &Path,
    project: &Project,
    tool: ToolId,
    session: &str,
    log: Option<&Path>,
) -> Result<Vec<SessionDoc>, String> {
    let archive = sync_archive_in(root, project, tool, session, log)?;
    let mut docs: Vec<_> = archive
        .documents
        .into_values()
        .map(|mut doc| {
            doc.exists = Some(Path::new(&doc.path).is_file());
            if doc.exists == Some(true) {
                doc.updated_at = tools::file_mtime_millis(Path::new(&doc.path));
            }
            doc
        })
        .collect();
    docs.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then(a.path.cmp(&b.path)));
    let summaries = archive
        .rounds
        .into_iter()
        .filter(|round| !round.text.trim().is_empty())
        .rev()
        .map(|round| SessionDoc {
            kind: "summary".into(),
            title: format!(
                "第 {} 轮 · {}",
                round.number,
                tools::truncate_title(&round.prompt, 40)
            ),
            path: format!("{PREFIX}{}/{session}/{}", tool.as_str(), round.id),
            rel_path: None,
            updated_at: round.updated_at,
            source: tool.as_str().into(),
            round: Some(round.number),
            excerpt: Some(tools::truncate_title(&round.text, 200)),
            exists: Some(true),
        });
    Ok(summaries.chain(docs).collect())
}

fn list_prompts_in(
    root: &Path,
    project: &Project,
    tool: ToolId,
    session: &str,
    log: Option<&Path>,
) -> Result<Vec<SessionPrompt>, String> {
    let archive = sync_archive_in(root, project, tool, session, log)?;
    let legacy_synthetic_id = digest("0:会话输出");
    let mut seen = HashSet::new();
    let mut prompts = Vec::new();
    for round in archive.rounds.into_iter().rev() {
        if round.synthetic
            || (round.id == legacy_synthetic_id && round.prompt == "会话输出")
        {
            continue;
        }
        let text = round.prompt.trim().to_string();
        if text.is_empty() || !seen.insert(text.clone()) {
            continue;
        }
        prompts.push(SessionPrompt {
            id: round.id,
            round: round.number,
            excerpt: tools::truncate_title(&text, 120),
            text,
            updated_at: round.updated_at,
        });
    }
    Ok(prompts)
}

fn fingerprint(path: &Path, len: u64) -> Result<String, String> {
    let mut bytes = Vec::new();
    fs::File::open(path)
        .and_then(|file| file.take(len).read_to_end(&mut bytes))
        .map_err(|e| e.to_string())?;
    Ok(format!("{:x}", Sha256::digest(&bytes)))
}

// Agy can append a revision of an earlier step after a later user turn.
// Replay the latest version of each conversational step in step-index order.
fn collect_antigravity(
    archive: &mut Archive,
    log: &Path,
    project: &Project,
) -> Result<bool, String> {
    let name = log.to_string_lossy();
    let length = log.metadata().map_err(|e| e.to_string())?.len();
    let modified = tools::file_mtime_millis(log);
    if archive.source == name && archive.cursor == length && archive.modified == modified {
        return Ok(false);
    }
    enum Step {
        Prompt(String, i64),
        Answer(String, i64),
        Working(Vec<PathBuf>),
    }
    let mut steps = BTreeMap::new();
    let file = fs::File::open(log).map_err(|e| e.to_string())?;
    let mut reader = BufReader::new(file.take(length));
    let mut line = Vec::new();
    while reader
        .read_until(b'\n', &mut line)
        .map_err(|e| e.to_string())?
        != 0
    {
        let value = serde_json::from_slice::<Value>(&line);
        line.clear();
        let Ok(value) = value else { continue };
        let Some(index) = value["step_index"].as_u64() else {
            continue;
        };
        let content = value["content"].as_str().unwrap_or("").trim();
        let at = tools::parse_time_value(&value["created_at"]).unwrap_or(0);
        let done = value["status"] == "DONE";
        let step = match value["type"].as_str() {
            Some("USER_INPUT") if done && value["source"] == "USER_EXPLICIT" => {
                let prompt = content
                    .strip_prefix("<USER_REQUEST>")
                    .map_or(content, |rest| {
                        rest.split_once("</USER_REQUEST>")
                            .map_or(rest, |(request, _)| request)
                            .trim()
                    });
                Step::Prompt(prompt.to_owned(), at)
            }
            Some("PLANNER_RESPONSE")
                if done
                    && !content.is_empty()
                    && !value["tool_calls"]
                        .as_array()
                        .is_some_and(|calls| !calls.is_empty()) =>
            {
                Step::Answer(content.to_owned(), at)
            }
            Some("PLANNER_RESPONSE") => {
                let writes = value["tool_calls"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter(|call| {
                        done && matches!(call["name"].as_str(), Some("write_file" | "edit_file"))
                    })
                    .filter_map(|call| call["args"]["Path"].as_str())
                    .map(|path| lexical(Path::new(&project.path).join(path)))
                    .filter(|path| is_html_document(path))
                    .collect();
                Step::Working(writes)
            }
            _ => continue,
        };
        steps.insert(index, step);
    }
    archive.current = None;
    let mut written_html = HashSet::new();
    for (index, step) in steps {
        match step {
            Step::Prompt(prompt, at) => {
                start_round(archive, &index.to_string(), prompt, at);
                tool_call(archive);
            }
            Step::Answer(text, at) if archive.current.is_some() => {
                // A reply can link both the reference template and the delivered HTML.
                let documents = [".html", ".htm"]
                    .into_iter()
                    .filter(|_| !written_html.is_empty())
                    .flat_map(|ext| output_mentions(&text, ext))
                    .map(|path| {
                        lexical(Path::new(&project.path).join(path))
                            .to_string_lossy()
                            .into_owned()
                    })
                    .filter(|path| written_html.contains(&normalize_path(path)))
                    .collect::<std::collections::BTreeSet<_>>();
                if let Some(round) = assistant(archive, text, at, false, true) {
                    round.html_documents = documents.into_iter().collect();
                }
            }
            Step::Working(paths) => {
                written_html.extend(
                    paths
                        .iter()
                        .map(|path| normalize_path(&path.to_string_lossy())),
                );
                tool_call(archive);
            }
            _ => {}
        }
    }
    archive.source = name.into_owned();
    archive.cursor = length;
    archive.modified = modified;
    Ok(true)
}

fn collect_opencode(
    archive: &mut Archive,
    db: &Path,
    project: &Project,
    session: &str,
) -> Result<bool, String> {
    let connection =
        rusqlite::Connection::open_with_flags(db, rusqlite::OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|e| format!("读取 OpenCode 会话库失败：{e}"))?;
    connection
        .busy_timeout(std::time::Duration::from_millis(1000))
        .map_err(|e| e.to_string())?;
    let directory: String = connection
        .query_row(
            "SELECT directory FROM session WHERE id = ?1",
            [session],
            |r| r.get(0),
        )
        .map_err(|_| "未找到当前项目的 OpenCode 会话。")?;
    if !tools::matches_cwd(&directory, &project.path) {
        return Err("此 OpenCode 会话不属于当前项目。".into());
    }
    let revision: String = connection.query_row(
        "SELECT COALESCE(MAX(m.time_updated),0) || ':' || COALESCE(MAX(p.time_updated),0) || ':' || COUNT(p.id) || ':' || COALESCE(SUM(LENGTH(p.data)),0) FROM message m LEFT JOIN part p ON p.message_id = m.id WHERE m.session_id = ?1", [session], |r| r.get(0)
    ).map_err(|e| format!("读取 OpenCode 会话索引失败：{e}"))?;
    if archive.source == normalize_path(&db.to_string_lossy())
        && archive.source_revision == revision
    {
        return Ok(false);
    }
    let mut statement = connection.prepare("SELECT m.id, m.time_created, m.data, p.data FROM message m LEFT JOIN part p ON p.message_id = m.id WHERE m.session_id = ?1 ORDER BY m.time_created, m.id, p.time_created, p.id")
        .map_err(|e| format!("读取 OpenCode 消息失败：{e}"))?;
    let mut rows = statement.query([session]).map_err(|e| e.to_string())?;
    let mut pending: Option<(String, i64, Value, Vec<Value>)> = None;
    archive.current = None;
    let flush = |archive: &mut Archive, pending: (String, i64, Value, Vec<Value>)| {
        let (id, at, info, parts) = pending;
        let role = info.get("role").and_then(Value::as_str).unwrap_or("");
        let last_tool = parts
            .iter()
            .rposition(|p| p.get("type").and_then(Value::as_str) == Some("tool"));
        let content: Vec<Value> = parts
            .iter()
            .enumerate()
            .filter(|(i, part)| {
                part.get("type").and_then(Value::as_str) == Some("text")
                    && part.get("synthetic").and_then(Value::as_bool) != Some(true)
                    && (role != "assistant" || last_tool.is_none_or(|last| *i > last))
            })
            .map(|(_, part)| part.clone())
            .collect();
        let value = serde_json::json!({"type":role,"uuid":id,"timestamp":at,"message":{"content":content,"stop_reason":if info.get("finish").and_then(Value::as_str) == Some("stop") { "end_turn" } else { "" }}});
        if role == "assistant" && content.is_empty() && last_tool.is_some() {
            tool_call(archive);
        } else {
            consume(archive, &value, ToolId::Opencode, 0);
        }
    };
    while let Some(row) = rows.next().map_err(|e| e.to_string())? {
        let id: String = row.get(0).map_err(|e| e.to_string())?;
        if pending.as_ref().is_some_and(|p| p.0 != id) {
            flush(archive, pending.take().unwrap());
        }
        if pending.is_none() {
            let at: i64 = row.get(1).map_err(|e| e.to_string())?;
            let text: String = row.get(2).map_err(|e| e.to_string())?;
            pending = Some((
                id,
                at,
                serde_json::from_str(&text).unwrap_or(Value::Null),
                Vec::new(),
            ));
        }
        if let Some(text) = row.get::<_, Option<String>>(3).map_err(|e| e.to_string())? {
            if let Ok(part) = serde_json::from_str(&text) {
                pending.as_mut().unwrap().3.push(part);
            }
        }
    }
    if let Some(pending) = pending {
        flush(archive, pending);
    }
    archive.source = normalize_path(&db.to_string_lossy());
    archive.source_revision = revision;
    Ok(true)
}

pub fn read(
    app: &AppHandle,
    project: &Project,
    path: &str,
) -> Result<Option<SessionDocBody>, String> {
    read_in(&storage(app)?, project, path)
}
pub fn is_referenced(app: &AppHandle, project: &Project, path: &Path) -> Result<bool, String> {
    referenced_in(&storage(app)?, project, path)
}
fn referenced_in(root: &Path, project: &Project, path: &Path) -> Result<bool, String> {
    if !is_html_document(path)
        && !path
            .extension()
            .and_then(|ext| ext.to_str())
            .is_some_and(|ext| ext.eq_ignore_ascii_case("md"))
    {
        return Ok(false);
    }
    let _lock = LOCK.lock().map_err(|_| "会话归档暂不可用。")?;
    let key = normalize_path(&path.to_string_lossy());
    let Ok(entries) = fs::read_dir(project_storage(root, project)) else {
        return Ok(false);
    };
    for entry in entries.flatten() {
        if entry.path().extension().is_some_and(|ext| ext == "json") {
            if let Ok(archive) = load(&entry.path()) {
                if archive.documents.contains_key(&key) {
                    return Ok(true);
                }
            }
        }
    }
    Ok(false)
}
fn read_in(root: &Path, project: &Project, path: &str) -> Result<Option<SessionDocBody>, String> {
    let Some(rest) = path.strip_prefix(PREFIX) else {
        return Ok(None);
    };
    let mut parts = rest.splitn(3, '/');
    let tool = parts
        .next()
        .and_then(ToolId::parse)
        .ok_or("总结引用无效。")?;
    let session = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or("总结引用无效。")?;
    let id = parts.next().ok_or("总结引用无效。")?;
    let _lock = LOCK.lock().map_err(|_| "会话归档暂不可用。")?;
    let archive = load(&archive_path(root, project, tool, session))?;
    let round = archive
        .rounds
        .iter()
        .find(|r| r.id == id)
        .ok_or("未找到这轮总结，请刷新文档列表。")?;
    Ok(Some(SessionDocBody {
        path: path.into(),
        title: format!("第 {} 轮总结", round.number),
        rel_path: None,
        text: round.text.clone(),
    }))
}

fn plain(value: &Value) -> Option<String> {
    if let Some(text) = value.as_str() {
        return (!text.trim().is_empty()).then(|| text.trim().to_string());
    }
    let parts: Vec<_> = value
        .as_array()?
        .iter()
        .filter_map(|part| {
            if part.get("type").and_then(Value::as_str) == Some("text") {
                part.get("text").and_then(Value::as_str)
            } else {
                part.as_str()
            }
        })
        .filter(|s| !s.trim().is_empty())
        .collect();
    (!parts.is_empty()).then(|| parts.join("\n"))
}
fn timestamp(value: &Value) -> i64 {
    [
        value.get("timestamp"),
        value.get("time"),
        value.get("createdAt"),
        value.get("message").and_then(|m| m.get("timestamp")),
    ]
    .into_iter()
    .flatten()
    .find_map(tools::parse_time_value)
    .unwrap_or(0)
}
fn user(archive: &mut Archive, value: &Value, prompt: String, offset: u64) {
    let prompt = prompt
        .split_once("<user_query>")
        .and_then(|(_, s)| s.split_once("</user_query>"))
        .map(|(s, _)| s.trim().to_string())
        .unwrap_or(prompt);
    if [
        "<system-reminder>",
        "<user_info>",
        "<rules>",
        "<git-context>",
        "[Request interrupted by user",
    ]
    .iter()
    .any(|prefix| prompt.starts_with(prefix))
    {
        return;
    }
    let raw_id = tools::first_string(value, &["uuid", "id", "turnId", "turn_id"])
        .unwrap_or_else(|| format!("{offset}:{prompt}"));
    start_round(archive, &raw_id, prompt, timestamp(value));
}
fn start_round(archive: &mut Archive, raw_id: &str, prompt: String, at: i64) {
    start_round_with_kind(archive, raw_id, prompt, at, false);
}
fn start_round_with_kind(
    archive: &mut Archive,
    raw_id: &str,
    prompt: String,
    at: i64,
    synthetic: bool,
) {
    let id = digest(raw_id);
    if !archive.rounds.iter().any(|r| r.id == id) {
        archive.rounds.push(Round {
            id: id.clone(),
            number: archive.rounds.len() + 1,
            prompt,
            updated_at: at,
            synthetic,
            ..Round::default()
        });
    }
    if let Some(round) = archive.rounds.iter_mut().find(|r| r.id == id) {
        round.complete = false;
    }
    archive.current = Some(id);
}
fn assistant(
    archive: &mut Archive,
    text: String,
    at: i64,
    append: bool,
    complete: bool,
) -> Option<&mut Round> {
    if archive.current.is_none() {
        start_round_with_kind(archive, "0:会话输出", "会话输出".into(), 0, true);
    }
    let round = archive
        .rounds
        .iter_mut()
        .find(|r| Some(&r.id) == archive.current.as_ref())?;
    if append && !round.text.is_empty() {
        round.text.push('\n');
        round.text.push_str(&text);
    } else {
        round.text = text;
    }
    round.updated_at = round.updated_at.max(at);
    round.complete = complete;
    Some(round)
}
fn tool_call(archive: &mut Archive) {
    if let Some(round) = archive
        .rounds
        .iter_mut()
        .find(|r| Some(&r.id) == archive.current.as_ref())
    {
        round.text.clear();
        round.html_documents.clear();
        round.complete = false;
    }
}
fn consume(archive: &mut Archive, value: &Value, tool: ToolId, offset: u64) {
    if ["isMeta", "isSidechain", "isCompactSummary"]
        .into_iter()
        .any(|key| value.get(key).and_then(Value::as_bool) == Some(true))
        || value.get("synthetic_reason").is_some()
    {
        return;
    }
    let kind = value.get("type").and_then(Value::as_str).unwrap_or("");
    let message = value.get("message").unwrap_or(value);
    if tool == ToolId::Kimi {
        let event = value.get("event").unwrap_or(value);
        let ev_type = event.get("type").and_then(Value::as_str).unwrap_or("");
        if kind == "turn.prompt" {
            if let Some(text) = plain(value.get("input").unwrap_or(&Value::Null)) {
                user(archive, value, text, offset);
            }
        } else if kind == "context.append_message" {
            match message.get("role").and_then(Value::as_str) {
                Some("user") => {
                    if let Some(text) = plain(message.get("content").unwrap_or(&Value::Null)) {
                        // Kimi records the same prompt in both turn.prompt and append_message.
                        let duplicate = archive.rounds.iter().any(|r| {
                            Some(&r.id) == archive.current.as_ref()
                                && r.prompt == text
                                && r.text.is_empty()
                        });
                        if !duplicate {
                            user(archive, value, text, offset);
                        }
                    }
                }
                Some("assistant") => {
                    if message
                        .get("tool_calls")
                        .and_then(Value::as_array)
                        .is_some_and(|calls| !calls.is_empty())
                    {
                        tool_call(archive);
                    } else if let Some(text) = plain(message.get("content").unwrap_or(&Value::Null))
                    {
                        assistant(archive, text, timestamp(value), false, true);
                    }
                }
                _ => {}
            }
        } else if ev_type == "content.part"
            && event
                .get("part")
                .and_then(|p| p.get("type"))
                .and_then(Value::as_str)
                == Some("text")
        {
            if let Some(text) = event
                .get("part")
                .and_then(|p| p.get("text"))
                .and_then(Value::as_str)
            {
                assistant(archive, text.into(), timestamp(value), true, false);
            }
        } else if ev_type == "tool.call" {
            tool_call(archive);
        } else if ev_type == "turn.ended" || kind == "turn.ended" {
            if let Some(round) = archive
                .rounds
                .iter_mut()
                .find(|r| Some(&r.id) == archive.current.as_ref())
            {
                round.complete = true;
            }
        }
        return;
    }
    let role = if matches!(tool, ToolId::Pi | ToolId::Omp) {
        message.get("role").and_then(Value::as_str).unwrap_or("")
    } else {
        kind
    };
    if role == "user" {
        if let Some(text) = plain(message.get("content").unwrap_or(&Value::Null)) {
            user(archive, value, text, offset);
        }
    } else if role == "assistant" {
        let content = message.get("content").unwrap_or(&Value::Null);
        let has_tool = content.as_array().is_some_and(|a| {
            a.iter().any(|p| {
                matches!(
                    p.get("type").and_then(Value::as_str),
                    Some("tool_use" | "toolCall")
                )
            })
        }) || message
            .get("tool_calls")
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty());
        if has_tool {
            tool_call(archive);
            return;
        }
        if let Some(text) = plain(content) {
            let complete = message.get("stop_reason").and_then(Value::as_str) == Some("end_turn")
                || message.get("stopReason").and_then(Value::as_str) == Some("stop")
                // Grok's chat history stores whole assistant messages without a stop field.
                || (tool == ToolId::Grokbuild
                    && message.get("stop_reason").is_none()
                    && message.get("stopReason").is_none());
            assistant(archive, text, timestamp(value), false, complete);
        }
    }
}

fn decode_path(raw: &str) -> String {
    let raw = raw
        .trim()
        .trim_start_matches('@')
        .trim_start_matches("file://");
    let raw = if raw.starts_with('/') && raw.as_bytes().get(2) == Some(&b':') {
        &raw[1..]
    } else {
        raw
    };
    let bytes = raw.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && bytes[i + 1].is_ascii_hexdigit()
            && bytes[i + 2].is_ascii_hexdigit()
        {
            if let Ok(n) = u8::from_str_radix(&raw[i + 1..i + 3], 16) {
                out.push(n);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}
pub(crate) fn is_html_document(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("html") || ext.eq_ignore_ascii_case("htm"))
}
fn mentions(text: &str, suffix: &str) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    // Explicit Markdown targets and quoted paths retain spaces in file names.
    for (open, close) in [
        ("`", "`"),
        ("\"", "\""),
        ("'", "'"),
        ("](", ")"),
        ("<", ">"),
    ] {
        let mut rest = text;
        while let Some((_, after)) = rest.split_once(open) {
            let Some((candidate, tail)) = after.split_once(close) else {
                break;
            };
            let candidate = candidate.trim().trim_matches(['<', '>']);
            let lower = candidate.to_ascii_lowercase();
            if let Some(end) = lower.rfind(suffix).map(|i| i + suffix.len()) {
                let next = lower.as_bytes().get(end).copied();
                if next.is_none() || matches!(next, Some(b'#' | b':' | b'?' | b' ')) {
                    found.push(candidate[..end].into());
                }
            }
            rest = tail;
        }
    }
    for word in text.split(|c: char| {
        c.is_whitespace()
            || matches!(
                c,
                '`' | '"'
                    | '\''
                    | '<'
                    | '>'
                    | '['
                    | ']'
                    | '('
                    | ')'
                    | '，'
                    | '。'
                    | '、'
                    | '；'
                    | ';'
                    | '|'
                    | '='
            )
    }) {
        let lower = word.to_ascii_lowercase();
        if let Some(end) = lower.find(suffix).map(|i| i + suffix.len()) {
            let next = lower.as_bytes().get(end).copied();
            if next.is_none() || matches!(next, Some(b'#' | b':' | b'?' | b',' | b'.')) {
                found.push(word[..end].into());
            }
        }
    }
    found
        .into_iter()
        .filter(|p| !p.starts_with("http:") && !p.starts_with("https:") && !p.contains('\n'))
        .map(|p| decode_path(&p))
        .collect()
}
fn output_mentions(text: &str, suffix: &str) -> Vec<String> {
    // Code examples and shell snippets describe inputs, not delivered files.
    let mut fence: Option<(char, usize)> = None;
    let mut prose = String::new();
    for line in text.lines() {
        let trimmed = line.trim_start();
        let marker = trimmed.chars().next().unwrap_or(' ');
        let count = trimmed.chars().take_while(|c| *c == marker).count();
        if matches!(marker, '`' | '~') && count >= 3 {
            if let Some((open, len)) = fence {
                if marker == open && count >= len && trimmed[count..].trim().is_empty() {
                    fence = None;
                }
            } else {
                fence = Some((marker, count));
            }
            continue;
        }
        if fence.is_none() && !line.starts_with("    ") && !line.starts_with('\t') {
            prose.push_str(line);
            prose.push('\n');
        }
    }
    mentions(&prose, suffix)
        .into_iter()
        .filter(|path| {
            !path.starts_with('-')
                && !path.contains(['*', '?', '[', ']', '{', '}', '|', '\n', '\r'])
                && Path::new(path)
                    .extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case(&suffix[1..]))
        })
        .collect()
}
fn lexical(path: PathBuf) -> PathBuf {
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::ParentDir => {
                clean.pop();
            }
            Component::CurDir => {}
            _ => clean.push(part),
        }
    }
    clean
}

fn is_pytest_dir(lower_name: &str) -> bool {
    lower_name == ".pytest"
        || lower_name.starts_with(".pytest-")
        || lower_name.starts_with(".pytest_")
}

fn collect_references(
    archive: &mut Archive,
    project: &Project,
    session_dir: &Path,
    tool: ToolId,
    mentions: HashSet<String>,
) {
    let names: HashSet<_> = mentions
        .iter()
        .filter(|name| {
            Path::new(name).components().count() == 1
                && !name.contains(['/', '\\'])
                && !Path::new(&project.path).join(name).is_file()
                && !session_dir.join(name).is_file()
        })
        .map(|name| name.to_lowercase())
        .collect();
    let mut matches: BTreeMap<String, Vec<PathBuf>> = BTreeMap::new();
    // A bare filename may refer to docs/guide.md. Resolve only mentioned names,
    // avoiding dependencies, build products and symlinked directories.
    let mut pending = if names.is_empty() {
        Vec::new()
    } else {
        vec![PathBuf::from(&project.path)]
    };
    while let Some(directory) = pending.pop() {
        let Ok(entries) = fs::read_dir(directory) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(kind) = entry.file_type() else {
                continue;
            };
            let name = entry.file_name().to_string_lossy().to_lowercase();
            if kind.is_dir()
                && !is_pytest_dir(&name)
                && !matches!(
                    name.as_str(),
                    ".git"
                        | ".svn"
                        | "node_modules"
                        | "target"
                        | "dist"
                        | "build"
                        | ".worktrees"
                        | ".venv"
                        | "vendor"
                )
            {
                pending.push(entry.path());
            } else if kind.is_file() && names.contains(&name) {
                matches.entry(name).or_default().push(entry.path());
            }
        }
    }
    for mention in mentions {
        if let Some(paths) = matches.get(&mention.to_lowercase()) {
            let unresolved =
                normalize_path(&Path::new(&project.path).join(&mention).to_string_lossy());
            if archive
                .documents
                .get(&unresolved)
                .is_some_and(|doc| doc.exists == Some(false))
            {
                archive.documents.remove(&unresolved);
            }
            for path in paths {
                collect_reference(archive, project, session_dir, tool, &path.to_string_lossy());
            }
        } else {
            collect_reference(archive, project, session_dir, tool, &mention);
        }
    }
}
fn collect_reference(
    archive: &mut Archive,
    project: &Project,
    session_dir: &Path,
    tool: ToolId,
    mention: &str,
) {
    let raw = if let Some(rest) = mention
        .strip_prefix("~/")
        .or_else(|| mention.strip_prefix("~\\"))
    {
        dirs::home_dir().unwrap_or_default().join(rest)
    } else {
        PathBuf::from(mention)
    };
    let path = if raw.is_absolute() {
        lexical(raw)
    } else {
        let project_path = lexical(Path::new(&project.path).join(&raw));
        if project_path.is_file() {
            project_path
        } else {
            let session_path = lexical(session_dir.join(&raw));
            if session_path.is_file() {
                session_path
            } else {
                project_path
            }
        }
    };
    let key = normalize_path(&path.to_string_lossy());
    // Explicit links and archived HTML deliveries can bypass the directory walk.
    if key.rsplit('/').skip(1).any(is_pytest_dir) {
        return;
    }
    let allowed = path.is_file()
        && (is_html_document(&path)
            || path
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| ext.eq_ignore_ascii_case("md")));
    if !allowed {
        return;
    }
    let stem = path
        .file_stem()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let root = normalize_path(&project.path) + "/";
    archive.documents.insert(
        key.clone(),
        SessionDoc {
            kind: if key.contains("/plans/") || stem.eq_ignore_ascii_case("plan") {
                "plan"
            } else if key.contains("/specs/") {
                "spec"
            } else {
                "doc"
            }
            .into(),
            title: stem,
            path: path.to_string_lossy().into_owned(),
            rel_path: key.strip_prefix(&root).map(str::to_string),
            updated_at: tools::file_mtime_millis(&path),
            source: tool.as_str().into(),
            round: None,
            excerpt: None,
            exists: Some(path.is_file()),
        },
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::io::Write;

    fn project(root: &Path) -> Project {
        Project {
            id: "p".into(),
            name: "project".into(),
            path: root.to_string_lossy().into(),
            proxy_enabled: false,
            proxy_url: String::new(),
            created_at: String::new(),
        }
    }
    fn write_log(path: &Path, values: &[Value]) {
        fs::write(
            path,
            values
                .iter()
                .map(Value::to_string)
                .collect::<Vec<_>>()
                .join("\n")
                + "\n",
        )
        .unwrap();
    }
    fn prompt(id: &str, text: &str) -> Value {
        json!({"type":"user","uuid":id,"message":{"content":text}})
    }
    fn answer(text: &str) -> Value {
        json!({"type":"assistant","timestamp":"2026-10-29T00:00:00Z","message":{"stop_reason":"end_turn","content":[{"type":"text","text":text}]}})
    }

    #[test]
    fn antigravity_restores_completed_rounds_and_only_their_deliveries() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        let p = project(&workspace);
        let cache = root.path().join("archive");
        let session = root.path().join("brain").join("session");
        let logs = session.join(".system_generated/logs");
        fs::create_dir_all(&logs).unwrap();
        let log = logs.join("transcript_full.jsonl");
        for file in ["input.md", "progress.md", "result.md"] {
            fs::write(workspace.join(file), file).unwrap();
        }
        fs::write(session.join("walkthrough.md"), "walkthrough").unwrap();
        for folder in ["reference", "output", ".pytest-tmp-round2"] {
            fs::create_dir(workspace.join(folder)).unwrap();
            fs::write(workspace.join(folder).join("plan.html"), "<h1>Plan</h1>").unwrap();
        }
        let user = |i, question| {
            json!({"step_index":i,"type":"USER_INPUT","source":"USER_EXPLICIT",
            "content":format!("<USER_REQUEST>\n{question}\n</USER_REQUEST>\n<ADDITIONAL_METADATA>extra</ADDITIONAL_METADATA>"),"status":"DONE"})
        };
        let reply = |i, content| {
            json!({"step_index":i,"type":"PLANNER_RESPONSE","source":"MODEL",
            "status":"DONE","created_at":"2026-11-30T12:00:00Z","content":content,"thinking":"progress.md"})
        };
        let mut progress = reply(5, "progress.md");
        progress["tool_calls"] = json!([{"name":"read_file"}]);
        write_log(
            &log,
            &[
                user(0, "read input.md"),
                json!({"step_index":1, "type":"PLANNER_RESPONSE", "status":"DONE",
                    "tool_calls":[{"name":"write_file", "args":{"Path":"output/plan.html"}},
                                  {"name":"write_file", "args":{"Path":".pytest-tmp-round2/plan.html"}},
                                  {"name":"read_file", "args":{"Path":"reference/plan.html"}}]}),
                reply(2, "old reply"),
                user(3, "next"),
                progress,
                json!({"step_index":6,"type":"GENERIC","content":"progress.md","status":"DONE"}),
            ],
        );
        let list = |log| list_in(&cache, &p, ToolId::Antigravity, "session", log).unwrap();
        let initial = list(Some(&log));
        assert_eq!(initial.len(), 1);
        assert_eq!(initial[0].title, "第 1 轮 · read input.md");
        let path = initial[0].path.clone();
        let mut writer = fs::OpenOptions::new().append(true).open(&log).unwrap();
        writeln!(writer, "{}", reply(7, "second reply")).unwrap();
        // An earlier step was revised after the second answer was written.
        writeln!(
            writer,
            "{}",
            reply(2, "See `result.md` and `walkthrough.md`. Used [template](reference/plan.html) to create [plan](output/plan.html) and [test copy](.pytest-tmp-round2/plan.html).")
        )
        .unwrap();
        let docs = list(Some(&log));
        assert_eq!(docs.len(), 5);
        assert_eq!(docs[0].excerpt.as_deref(), Some("second reply"));
        assert_eq!(docs[1].path, path);
        assert_eq!(docs[1].updated_at, 1796040000000);
        assert_eq!(
            docs[1].excerpt.as_deref(),
            Some(read_in(&cache, &p, &path).unwrap().unwrap().text.as_str())
        );
        assert!(docs
            .iter()
            .any(|d| d.rel_path.as_deref() == Some("output/plan.html")));
        for title in ["result", "walkthrough"] {
            assert!(docs.iter().any(|d| d.title == title));
        }
        assert_eq!(docs, list(Some(&log)));
        assert_eq!(docs, list(None));
        let mut revision = reply(2, "progress.md");
        revision["status"] = json!("ERROR");
        writeln!(writer, "{revision}").unwrap();
        assert_eq!(list(Some(&log)).len(), 1);
    }

    #[test]
    fn every_round_survives_reload_append_and_transcript_compaction() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        let cache = root.path().join("cache");
        let log = root.path().join("history.jsonl");
        write_log(
            &log,
            &[
                prompt("one", "第一轮"),
                answer("第一轮总结，不应被第二轮覆盖。"),
                prompt("two", "第二轮"),
                answer("第二轮总结。"),
            ],
        );
        let docs = list_in(&cache, &p, ToolId::Claude, "session", Some(&log)).unwrap();
        let first = docs
            .iter()
            .find(|d| d.round == Some(1))
            .unwrap()
            .path
            .clone();
        assert_eq!(docs.iter().filter(|d| d.kind == "summary").count(), 2);
        assert!(read_in(&cache, &p, &first)
            .unwrap()
            .unwrap()
            .text
            .contains("第一轮总结"));
        let again = list_in(&cache, &p, ToolId::Claude, "session", Some(&log)).unwrap();
        assert_eq!(docs, again);
        // Only the latest turn remains in the CLI transcript after compaction.
        write_log(
            &log,
            &[
                prompt("two", "第二轮"),
                answer("第二轮总结。"),
                prompt("three", "第三轮"),
                answer("第三轮总结。"),
            ],
        );
        let newer = list_in(&cache, &p, ToolId::Claude, "session", Some(&log)).unwrap();
        assert_eq!(newer.iter().filter(|d| d.kind == "summary").count(), 3);
        assert!(read_in(&cache, &p, &first)
            .unwrap()
            .unwrap()
            .text
            .contains("第一轮总结"));
        fs::remove_file(&log).unwrap();
        assert_eq!(
            list_in(&cache, &p, ToolId::Claude, "session", None)
                .unwrap()
                .len(),
            3
        );
        let another = project(&root.path().join("other-project"));
        assert!(read_in(&cache, &another, &first).is_err());
    }

    #[test]
    fn deliveries_exclude_prompts_reads_scratch_files_and_missing_paths() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        fs::create_dir_all(root.path().join("docs")).unwrap();
        for name in [
            "guide.md",
            "design plan.md",
            "方案.md",
            "scratch.md",
            "example.md",
        ] {
            fs::write(root.path().join("docs").join(name), "# document").unwrap();
        }
        let log = root.path().join("history.jsonl");
        write_log(
            &log,
            &[
                prompt(
                    "one",
                    "请看 `docs/guide.md:12`、[设计](<docs/design%20plan.md>) 和 docs/方案.md。",
                ),
                json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{"file_path":"docs/guide.md"}}]}}),
                json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Write","input":{"file_path":"docs/scratch.md"}}]}}),
                json!({"type":"user","message":{"content":[{"type":"tool_result","content":"docs/guide.md AGENTS.md README.md --include=*.md"}]}}),
                answer("结果文档：[设计](<docs/design%20plan.md>) 和 `docs/方案.md`。\n后续计划是 `docs/future.md`。\n```sh\ncat docs/example.md\n```\n通配符 `*.md` 和 `--include=*.py --include=*.md`。"),
            ],
        );
        let docs = list_in(
            &root.path().join("cache"),
            &p,
            ToolId::Claude,
            "s",
            Some(&log),
        )
        .unwrap();
        let files: Vec<_> = docs.iter().filter(|d| d.kind != "summary").collect();
        assert_eq!(files.len(), 2, "{files:?}");
        assert!(files.iter().any(|d| d.title == "方案"));
        assert!(files
            .iter()
            .any(|d| d.title == "design plan" && d.exists == Some(true)));
        assert!(files.iter().all(|d| d.exists == Some(true)));
        assert_eq!(decode_path("docs/%文.md"), "docs/%文.md");
    }

    #[test]
    fn result_documents_skip_pytest_copies_and_keep_tool_directories() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        let visible = [
            ".agent/llm_instructions.md",
            ".claude/llm_instructions.md",
            ".codex/llm_instructions.md",
            ".gemini/antigravity/llm_instructions.md",
            ".grok/llm_instructions.md",
            ".openai/llm_instructions.md",
            "docs/.pytest-notes.md",
        ];
        let temporary = [
            ".pytest/llm_instructions.md",
            ".pytest-tmp-round2-fixed/test_case/llm_instructions.md",
            ".agent/tests/.PYTEST_cache/direct.md",
        ];
        for name in visible.iter().chain(&temporary) {
            let path = root.path().join(name);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "# Instructions").unwrap();
        }
        let cache = root.path().join("archive");
        let log = root.path().join("history.jsonl");
        write_log(
            &log,
            &[
                prompt("one", "Show the instructions"),
                answer("`llm_instructions.md` `.claude/llm_instructions.md` `docs/.pytest-notes.md` [cache](.agent/tests/.PYTEST_cache/direct.md)"),
            ],
        );
        let list = |log| list_in(&cache, &p, ToolId::Claude, "s", log).unwrap();
        let docs = list(Some(&log));
        let mut files: Vec<_> = docs
            .iter()
            .filter_map(|doc| doc.rel_path.as_deref())
            .collect();
        files.sort_unstable();
        assert_eq!(files, visible);
        assert_eq!(docs, list(None));
    }

    #[test]
    fn cached_read_references_are_removed_without_a_source_log() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        let cache = root.path().join("cache");
        for name in ["AGENTS.md", "README.md", "scratch.md", "result.md"] {
            fs::write(root.path().join(name), "# Document").unwrap();
        }
        let mut archive = Archive::default();
        consume(&mut archive, &prompt("one", "生成报告"), ToolId::Claude, 0);
        consume(
            &mut archive,
            &answer("结果：`result.md`"),
            ToolId::Claude,
            1,
        );
        for name in ["AGENTS.md", "README.md", "scratch.md", "*.md", "result.md"] {
            collect_reference(&mut archive, &p, root.path(), ToolId::Claude, name);
        }
        save(&archive_path(&cache, &p, ToolId::Claude, "s"), &archive).unwrap();

        let docs = list_in(&cache, &p, ToolId::Claude, "s", None).unwrap();
        let files: Vec<_> = docs.iter().filter(|d| d.kind != "summary").collect();
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].title, "result");
        assert_eq!(
            docs,
            list_in(&cache, &p, ToolId::Claude, "s", None).unwrap()
        );
        assert!(!referenced_in(&cache, &p, &root.path().join("AGENTS.md")).unwrap());
        assert!(referenced_in(&cache, &p, &root.path().join("result.md")).unwrap());

        fs::remove_file(root.path().join("result.md")).unwrap();
        assert!(list_in(&cache, &p, ToolId::Claude, "s", None)
            .unwrap()
            .iter()
            .all(|d| d.kind == "summary"));
    }

    #[test]
    fn unfinished_answers_and_new_prompts_do_not_publish_documents() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        let cache = root.path().join("cache");
        let log = root.path().join("history.jsonl");
        for name in ["draft.md", "result.md"] {
            fs::write(root.path().join(name), "# Document").unwrap();
        }
        write_log(
            &log,
            &[
                prompt("one", "生成报告"),
                json!({"type":"assistant","message":{"content":"正在整理 `draft.md`"}}),
            ],
        );
        assert!(list_in(&cache, &p, ToolId::Claude, "s", Some(&log))
            .unwrap()
            .iter()
            .all(|d| d.kind == "summary"));
        let mut file = fs::OpenOptions::new().append(true).open(&log).unwrap();
        writeln!(file, "{}", prompt("two", "重新生成")).unwrap();
        assert!(list_in(&cache, &p, ToolId::Claude, "s", Some(&log))
            .unwrap()
            .iter()
            .all(|d| d.kind == "summary"));
        writeln!(file, "{}", answer("已交付 `result.md`")).unwrap();
        let docs = list_in(&cache, &p, ToolId::Claude, "s", Some(&log)).unwrap();
        assert_eq!(docs.iter().filter(|d| d.kind != "summary").count(), 1);
        assert!(docs.iter().any(|d| d.title == "result"));
        assert!(!docs.iter().any(|d| d.title == "draft"));
    }

    #[test]
    fn omp_deliveries_follow_the_active_branch_and_exclude_tool_paths() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        let cache = root.path().join("cache");
        let log = root.path().join("history.jsonl");
        for name in ["AGENTS.md", "scratch.md", "old.md", "result.md"] {
            fs::write(root.path().join(name), "# Document").unwrap();
        }
        write_log(
            &log,
            &[
                json!({"type":"message","id":"u","parentId":null,"message":{"role":"user","content":"生成报告"}}),
                json!({"type":"message","id":"t","parentId":"u","message":{"role":"assistant","content":[{"type":"toolCall","name":"read","arguments":{"path":"AGENTS.md"}},{"type":"toolCall","name":"write","arguments":{"path":"scratch.md","content":"# Scratch"}}],"stopReason":"toolUse"}}),
                json!({"type":"message","id":"a1","parentId":"t","message":{"role":"assistant","content":[{"type":"text","text":"结果：`old.md`"}],"stopReason":"stop"}}),
            ],
        );
        let docs = list_in(&cache, &p, ToolId::Omp, "s", Some(&log)).unwrap();
        assert_eq!(docs.iter().filter(|d| d.kind != "summary").count(), 1);
        assert!(docs.iter().any(|d| d.title == "old"));

        let mut file = fs::OpenOptions::new().append(true).open(&log).unwrap();
        writeln!(file, "{}", json!({"type":"message","id":"a2","parentId":"t","message":{"role":"assistant","content":[{"type":"text","text":"结果：`result.md`"}],"stopReason":"stop"}})).unwrap();
        let docs = list_in(&cache, &p, ToolId::Omp, "s", Some(&log)).unwrap();
        assert_eq!(docs.iter().filter(|d| d.kind != "summary").count(), 1);
        assert!(docs.iter().any(|d| d.title == "result"));
        assert!(!docs
            .iter()
            .any(|d| matches!(d.title.as_str(), "old" | "AGENTS" | "scratch")));
    }

    #[test]
    fn scans_more_than_eighty_rounds_and_resumes_partial_lines() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        let log = root.path().join("history.jsonl");
        let values: Vec<_> = (0..110)
            .flat_map(|i| {
                [
                    prompt(&i.to_string(), &format!("第 {i} 个问题")),
                    answer(&format!("第 {i} 个问题的总结")),
                ]
            })
            .collect();
        write_log(&log, &values);
        let cache = root.path().join("cache");
        assert_eq!(
            list_in(&cache, &p, ToolId::Claude, "s", Some(&log))
                .unwrap()
                .len(),
            110
        );
        let mut file = fs::OpenOptions::new().append(true).open(&log).unwrap();
        write!(
            file,
            "{}\n{{\"type\":\"assistant\",\"message\":{{\"content\":\"",
            prompt("last", "最新一轮")
        )
        .unwrap();
        assert_eq!(
            list_in(&cache, &p, ToolId::Claude, "s", Some(&log))
                .unwrap()
                .len(),
            110
        );
        writeln!(file, "最后总结\"}}}}").unwrap();
        let docs = list_in(&cache, &p, ToolId::Claude, "s", Some(&log)).unwrap();
        assert_eq!(docs.len(), 111);
        assert_eq!(docs[0].round, Some(111));
    }

    #[test]
    fn unfinished_utf8_writes_resume_without_losing_saved_rounds() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        let log = root.path().join("history.jsonl");
        let cache = root.path().join("cache");
        write_log(
            &log,
            &[
                prompt("one", "第一轮"),
                answer("已经完成"),
                prompt("two", "第二轮"),
            ],
        );
        let next = answer("新的总结").to_string() + "\n";
        let split = next.find('新').unwrap() + 1;
        let mut file = fs::OpenOptions::new().append(true).open(&log).unwrap();
        file.write_all(&next.as_bytes()[..split]).unwrap();
        assert_eq!(
            list_in(&cache, &p, ToolId::Claude, "s", Some(&log))
                .unwrap()
                .len(),
            1
        );
        file.write_all(&next.as_bytes()[split..]).unwrap();
        let docs = list_in(&cache, &p, ToolId::Claude, "s", Some(&log)).unwrap();
        assert_eq!(docs.len(), 2);
        assert_eq!(
            read_in(&cache, &p, &docs[0].path).unwrap().unwrap().text,
            "新的总结"
        );
    }

    #[test]
    fn tool_progress_sidechains_and_tool_results_do_not_become_summaries() {
        let mut archive = Archive::default();
        consume(&mut archive, &prompt("one", "检查代码"), ToolId::Claude, 0);
        consume(
            &mut archive,
            &json!({"type":"assistant","message":{"content":"正在检查，请稍候"}}),
            ToolId::Claude,
            1,
        );
        consume(
            &mut archive,
            &json!({"type":"assistant","message":{"content":[{"type":"tool_use","name":"Read","input":{}}]}}),
            ToolId::Claude,
            2,
        );
        consume(
            &mut archive,
            &json!({"type":"user","message":{"content":[{"type":"tool_result","content":"read results"}]}}),
            ToolId::Claude,
            3,
        );
        assert_eq!(archive.rounds.len(), 1);
        assert!(archive.rounds[0].text.is_empty());
        consume(&mut archive, &answer("检查完成"), ToolId::Claude, 4);
        consume(
            &mut archive,
            &json!({"type":"assistant","isSidechain":true,"message":{"content":"后台任务输出"}}),
            ToolId::Claude,
            5,
        );
        assert_eq!(archive.rounds[0].text, "检查完成");
    }

    #[test]
    fn grok_pi_and_kimi_formats_preserve_each_user_round() {
        for tool in [ToolId::Grokbuild, ToolId::Pi, ToolId::Kimi] {
            let mut archive = Archive::default();
            let values = match tool {
                ToolId::Grokbuild => vec![
                    json!({"type":"user","id":"one","content":"重复问题"}),
                    json!({"type":"assistant","content":"第一轮结果"}),
                    json!({"type":"user","id":"two","content":"重复问题"}),
                    json!({"type":"assistant","content":[{"type":"text","text":"第二轮结果"}]}),
                ],
                ToolId::Pi => vec![
                    json!({"type":"message","id":"one","message":{"role":"user","content":"重复问题"}}),
                    json!({"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"第一轮结果"}],"stopReason":"stop"}}),
                    json!({"type":"message","id":"two","message":{"role":"user","content":"重复问题"}}),
                    json!({"type":"message","message":{"role":"assistant","content":[{"type":"text","text":"第二轮结果"}],"stopReason":"stop"}}),
                ],
                _ => vec![
                    json!({"type":"turn.prompt","turnId":"one","input":"重复问题"}),
                    json!({"type":"context.append_message","message":{"role":"user","content":"重复问题"}}),
                    json!({"type":"context.append_loop_event","event":{"type":"content.part","part":{"type":"text","text":"中间说明"}}}),
                    json!({"type":"context.append_loop_event","event":{"type":"tool.call"}}),
                    json!({"type":"context.append_loop_event","event":{"type":"content.part","part":{"type":"text","text":"第一轮结果"}}}),
                    json!({"type":"turn.ended"}),
                    json!({"type":"turn.prompt","turnId":"two","input":"重复问题"}),
                    json!({"type":"context.append_loop_event","event":{"type":"content.part","part":{"type":"text","text":"第二轮结果"}}}),
                    json!({"type":"turn.ended"}),
                ],
            };
            for (offset, value) in values.iter().enumerate() {
                consume(&mut archive, value, tool, offset as u64);
            }
            assert_eq!(archive.rounds.len(), 2, "{tool:?}");
            assert_eq!(archive.rounds[0].text, "第一轮结果", "{tool:?}");
            assert_eq!(archive.rounds[1].text, "第二轮结果", "{tool:?}");
        }
    }

    #[test]
    fn opencode_sqlite_parts_include_final_text_and_only_delivered_files() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        let db = root.path().join("opencode.db");
        let conn = rusqlite::Connection::open(&db).unwrap();
        conn.execute_batch("CREATE TABLE session(id TEXT PRIMARY KEY,directory TEXT); CREATE TABLE message(id TEXT PRIMARY KEY,session_id TEXT,time_created INTEGER,time_updated INTEGER,data TEXT); CREATE TABLE part(id TEXT PRIMARY KEY,message_id TEXT,time_created INTEGER,time_updated INTEGER,data TEXT);").unwrap();
        conn.execute("INSERT INTO session VALUES('s',?1)", [&p.path])
            .unwrap();
        fs::write(root.path().join("guide.md"), "# Guide").unwrap();
        fs::write(root.path().join("result.md"), "# Result").unwrap();
        for (id, at, role) in [
            ("u1", 1, "user"),
            ("a1", 2, "assistant"),
            ("u2", 3, "user"),
            ("a2", 4, "assistant"),
        ] {
            conn.execute(
                "INSERT INTO message VALUES(?1,'s',?2,?2,?3)",
                rusqlite::params![id, at, json!({"role":role,"finish":"stop"}).to_string()],
            )
            .unwrap();
        }
        for (id, message, at, data) in [
            (
                "p1",
                "u1",
                1,
                json!({"type":"text","text":"请检查 guide.md"}),
            ),
            ("p2", "a1", 2, json!({"type":"text","text":"正在阅读"})),
            (
                "p3",
                "a1",
                3,
                json!({"type":"tool","tool":"read","state":{"input":{"filePath":"guide.md"}}}),
            ),
            ("p4", "a1", 4, json!({"type":"text","text":"第一轮完成"})),
            ("p5", "u2", 5, json!({"type":"text","text":"第二个问题"})),
            (
                "p6",
                "a2",
                6,
                json!({"type":"text","text":"第二轮完成，结果见 `result.md`"}),
            ),
        ] {
            conn.execute(
                "INSERT INTO part VALUES(?1,?2,?3,?3,?4)",
                rusqlite::params![id, message, at, data.to_string()],
            )
            .unwrap();
        }
        let cache = root.path().join("cache");
        let docs = list_in(&cache, &p, ToolId::Opencode, "s", Some(&db)).unwrap();
        assert_eq!(docs.iter().filter(|d| d.kind == "summary").count(), 2);
        assert!(!docs.iter().any(|d| d.title == "guide"));
        assert!(docs.iter().any(|d| d.title == "result"));
        let first = docs.iter().find(|d| d.round == Some(1)).unwrap();
        assert_eq!(
            read_in(&cache, &p, &first.path).unwrap().unwrap().text,
            "第一轮完成"
        );
        assert_eq!(
            docs,
            list_in(&cache, &p, ToolId::Opencode, "s", Some(&db)).unwrap()
        );
        conn.execute("DELETE FROM message WHERE id IN ('u1','a1')", [])
            .unwrap();
        assert!(list_in(&cache, &p, ToolId::Opencode, "s", Some(&db))
            .unwrap()
            .iter()
            .any(|d| d.round == Some(1)));
        assert!(list_in(
            &cache,
            &project(&root.path().join("other")),
            ToolId::Opencode,
            "s",
            Some(&db)
        )
        .is_err());
    }

    #[test]
    fn large_logs_bare_names_and_larger_rewritten_logs_keep_history() {
        let root = tempfile::tempdir().unwrap();
        let p = project(root.path());
        fs::create_dir(root.path().join("docs")).unwrap();
        fs::write(root.path().join("docs/guide.md"), "# Guide").unwrap();
        let log = root.path().join("history.jsonl");
        write_log(
            &log,
            &[
                prompt("one", "请看 guide.md"),
                answer("早期结果已保存到 `guide.md`"),
                json!({"type":"user","message":{"content":[{"type":"tool_result","content":"x".repeat(9 * 1024 * 1024)}]}}),
                prompt("two", "第二轮"),
                answer("尾部结果"),
            ],
        );
        let cache = root.path().join("cache");
        let docs = list_in(&cache, &p, ToolId::Claude, "s", Some(&log)).unwrap();
        assert_eq!(docs.len(), 3);
        assert!(docs
            .iter()
            .any(|d| d.rel_path.as_deref() == Some("docs/guide.md")));
        write_log(
            &log,
            &[
                prompt("three", "重新压缩后的一轮"),
                answer(&"新结果".repeat(4 * 1024 * 1024)),
            ],
        );
        let docs = list_in(&cache, &p, ToolId::Claude, "s", Some(&log)).unwrap();
        assert_eq!(docs.iter().filter(|d| d.kind == "summary").count(), 3);
        let mut archive = Archive::default();
        collect_reference(
            &mut archive,
            &p,
            root.path(),
            ToolId::Claude,
            "../outside.md",
        );
        assert!(archive.documents.is_empty());
    }

    #[test]
    fn explicit_external_markdown_references_are_project_scoped() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        let p = project(&workspace);
        let external = root.path().join("shared guide.MD");
        let unseen = root.path().join("unseen.md");
        fs::write(&external, "# Shared").unwrap();
        fs::write(&unseen, "# Unseen").unwrap();
        let log = workspace.join("history.jsonl");
        write_log(
            &log,
            &[
                prompt("one", "输出结果到共享目录"),
                answer(&format!("结果文档：`{}`", external.display())),
            ],
        );
        let cache = root.path().join("cache");
        let docs = list_in(&cache, &p, ToolId::Claude, "s", Some(&log)).unwrap();
        assert!(docs.iter().any(|d| d.path == external.to_string_lossy()));
        assert!(referenced_in(&cache, &p, &external).unwrap());
        assert!(!referenced_in(&cache, &p, &unseen).unwrap());
        assert!(!referenced_in(&cache, &project(root.path()), &external).unwrap());
    }

    #[test]
    fn list_prompts_is_session_scoped_deduplicated_and_includes_pending_turns() {
        let root = tempfile::tempdir().unwrap();
        let workspace = root.path().join("workspace");
        fs::create_dir(&workspace).unwrap();
        let p = project(&workspace);
        let cache = root.path().join("cache");

        // Antigravity: two distinct sessions stay isolated, latest prompt appears even before reply,
        // duplicate prompt keeps latest round only, and archive survives transcript compaction.
        let make_agy_log = |name: &str, entries: &[Value]| {
            let logs = root
                .path()
                .join("brain")
                .join(name)
                .join(".system_generated/logs");
            fs::create_dir_all(&logs).unwrap();
            let log = logs.join("transcript_full.jsonl");
            write_log(&log, entries);
            log
        };
        let agy_user = |i, text| {
            json!({
                "step_index": i,
                "type": "USER_INPUT",
                "source": "USER_EXPLICIT",
                "status": "DONE",
                "created_at": format!("2026-11-30T12:00:0{i}Z"),
                "content": format!("<USER_REQUEST>\n{text}\n</USER_REQUEST>")
            })
        };
        let agy_a = make_agy_log(
            "session-a",
            &[
                agy_user(0, "排查构建失败"),
                agy_user(2, "补充单元测试"),
                agy_user(4, "排查构建失败"),
            ],
        );
        let agy_b = make_agy_log("session-b", &[agy_user(0, "设计新首页")]);

        let prompts_a = list_prompts_in(&cache, &p, ToolId::Antigravity, "session-a", Some(&agy_a)).unwrap();
        let prompts_b = list_prompts_in(&cache, &p, ToolId::Antigravity, "session-b", Some(&agy_b)).unwrap();
        assert_eq!(
            prompts_a.iter().map(|item| (item.round, item.text.as_str())).collect::<Vec<_>>(),
            vec![(3, "排查构建失败"), (2, "补充单元测试")]
        );
        assert_eq!(
            prompts_b.iter().map(|item| (item.round, item.text.as_str())).collect::<Vec<_>>(),
            vec![(1, "设计新首页")]
        );
        // Compaction removes older turns from transcript_full.jsonl, but archive retains them.
        write_log(&agy_a, &[agy_user(6, "最后再跑一遍 build")]);
        let after_compaction =
            list_prompts_in(&cache, &p, ToolId::Antigravity, "session-a", Some(&agy_a)).unwrap();
        assert_eq!(
            after_compaction.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(),
            vec!["最后再跑一遍 build", "排查构建失败", "补充单元测试"]
        );

        // Claude: synthetic placeholder round for assistant-only output is skipped,
        // while real user prompt is kept and isolated from another session.
        let claude_a = workspace.join("claude-a.jsonl");
        write_log(&claude_a, &[answer("孤立输出"), prompt("u1", "修一下快捷键")]);
        let claude_prompts =
            list_prompts_in(&cache, &p, ToolId::Claude, "claude-a", Some(&claude_a)).unwrap();
        assert_eq!(
            claude_prompts.iter().map(|item| item.text.as_str()).collect::<Vec<_>>(),
            vec!["修一下快捷键"]
        );
    }
}
