use base64::Engine as _;
use crate::path_norm::normalize_path;
use crate::state::{self, Project};
use crate::tools::{self, ToolId, file_mtime_millis, first_string, truncate_title};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashMap;
use std::fs;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use tauri::AppHandle;

const JSONL_BYTE_CAP: u64 = 8 * 1024 * 1024;
const DOC_BYTE_CAP: u64 = 1_500_000;
const DOC_ASSET_BYTE_CAP: u64 = 16 * 1024 * 1024;
const MAX_DOCS: usize = 80;
const MAX_TURNS: usize = 80;
const MAX_TURN_CHARS: usize = 20_000;
const MIN_SUMMARY_CHARS: usize = 16;
const SUMMARY_PREFIX: &str = "agent-dock:summary:";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionDoc {
    pub kind: String,
    pub title: String,
    pub path: String,
    pub rel_path: Option<String>,
    pub updated_at: i64,
    pub source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub round: Option<usize>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excerpt: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exists: Option<bool>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionDocBody {
    pub path: String,
    pub title: String,
    pub text: String,
    pub rel_path: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionTurn {
    pub id: String,
    pub role: String,
    pub excerpt: String,
    pub text: String,
    // The assistant is mid-turn: this text is followed by tool calls.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub working: bool,
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SessionPrompt {
    pub id: String,
    pub round: usize,
    pub excerpt: String,
    pub text: String,
    pub updated_at: i64,
}

pub fn list_session_docs(
    app: &AppHandle,
    project_id: &str,
    tool_id: ToolId,
    session_id: &str,
) -> Result<Vec<SessionDoc>, String> {
    let state = state::load_state(app)?;
    let project = state::find_project(&state, project_id)?;
    crate::session_artifacts::list(app, project, tool_id, session_id)
}

pub fn read_session_doc(app: &AppHandle, project_id: &str, path: &str) -> Result<SessionDocBody, String> {
    let state = state::load_state(app)?;
    let project = state::find_project(&state, project_id)?;
    if let Some(body) = crate::session_artifacts::read(app, project, path)? { return Ok(body); }
    read_session_doc_with_reference(project, path, |file| crate::session_artifacts::is_referenced(app, project, file))
}

pub fn read_session_doc_asset(
    app: &AppHandle,
    project_id: &str,
    doc_path: &str,
    asset_ref: &str,
) -> Result<String, String> {
    let state = state::load_state(app)?;
    let project = state::find_project(&state, project_id)?;
    read_session_doc_asset_with_reference(project, doc_path, asset_ref, |file| {
        crate::session_artifacts::is_referenced(app, project, file)
    })
}

pub fn open_session_html(app: &AppHandle, project_id: &str, path: &str) -> Result<(), String> {
    let state = state::load_state(app)?;
    let project = state::find_project(&state, project_id)?;
    let url = session_html_url(project, Path::new(path.trim()), |file| {
        crate::session_artifacts::is_referenced(app, project, file)
    })?;
    crate::platform::open_html_in_browser(&url)
}

fn session_html_url(
    project: &Project,
    path: &Path,
    referenced: impl FnOnce(&Path) -> Result<bool, String>,
) -> Result<tauri::Url, String> {
    if !crate::session_artifacts::is_html_document(path) {
        return Err("请选择 HTML 文件。".into());
    }
    let file = checked_document_file(project, path, referenced)?;
    if !crate::session_artifacts::is_html_document(&file) {
        return Err("目标文件不是 HTML 文档。".into());
    }
    tauri::Url::from_file_path(file).map_err(|_| "无法生成文档的本地文件地址。".into())
}

pub fn list_session_turns(
    app: &AppHandle,
    project_id: &str,
    tool_id: ToolId,
    session_id: &str,
) -> Result<Vec<SessionTurn>, String> {
    let state = state::load_state(app)?;
    let project = state::find_project(&state, project_id)?;
    list_session_turns_for(project, tool_id, session_id)
}

pub fn list_session_prompts(
    app: &AppHandle,
    project_id: &str,
    tool_id: ToolId,
    session_id: &str,
) -> Result<Vec<SessionPrompt>, String> {
    let state = state::load_state(app)?;
    let project = state::find_project(&state, project_id)?;
    crate::session_artifacts::list_prompts(app, project, tool_id, session_id)
}

pub(crate) fn list_session_docs_for(
    project: &Project,
    tool_id: ToolId,
    session_id: &str,
) -> Result<Vec<SessionDoc>, String> {
    let session_id = session_id.trim();
    if session_id.is_empty() {
        return Err("请先打开会话".into());
    }
    match tool_id {
        ToolId::Omp => Ok(Vec::new()),
        ToolId::Opencode | ToolId::Pi | ToolId::Antigravity | ToolId::Dsh => Ok(Vec::new()),
        ToolId::Claude => Ok(collect_claude_docs(&project.path, session_id)),
        ToolId::Grokbuild => {
            let dir = tools::find_grok_session_dir(&project.path, session_id).ok_or_else(|| {
                "没有找到这个 Grok 会话的本地目录，无法列出文档。".to_string()
            })?;
            Ok(collect_grok_docs(&dir, session_id, &project.path))
        }
        ToolId::Kimi => {
            let dir = tools::find_kimi_session_dir(session_id)
                .ok_or_else(|| "没有找到这个 Kimi 会话的本地目录，无法列出文档。".to_string())?;
            Ok(collect_kimi_docs(&dir, session_id, &project.path))
        }
    }
}

fn list_session_turns_for(
    project: &Project,
    tool_id: ToolId,
    session_id: &str,
) -> Result<Vec<SessionTurn>, String> {
    let session_id = session_id.trim();
    if session_id.is_empty() {
        return Err("请先打开会话".into());
    }
    match tool_id {
        ToolId::Omp => crate::tools::omp::find_session_file(&project.path, session_id).map(|p| { crate::tools::omp::branch(&crate::tools::omp::entries(&p)).into_iter().filter_map(|v| { let m=&v["message"]; let role=m["role"].as_str()?; if !matches!(role,"user"|"assistant") { return None; } let text=crate::tools::omp::text(&m["content"]); if text.is_empty(){return None;} Some(SessionTurn{id:v["id"].as_str().unwrap_or("").into(),role:role.into(),excerpt:tools::truncate_title(&text,120),text,working:false}) }).collect() }).ok_or("OMP 会话文件不存在".into()),
        ToolId::Opencode | ToolId::Pi | ToolId::Antigravity | ToolId::Dsh => Ok(Vec::new()),
        ToolId::Claude => {
            let path = tools::find_claude_session_file(&project.path, session_id)
                .ok_or_else(|| "没有找到这个 Claude 会话的本地记录。".to_string())?;
            let text = read_text_capped_tail(&path, JSONL_BYTE_CAP).unwrap_or_default();
            Ok(parse_claude_turns(&text))
        }
        ToolId::Grokbuild => {
            let dir = tools::find_grok_session_dir(&project.path, session_id).ok_or_else(|| {
                "没有找到这个 Grok 会话的本地目录，无法读取对话。".to_string()
            })?;
            let (text, offset) = read_tail_at(&dir.join("chat_history.jsonl"), JSONL_BYTE_CAP).unwrap_or_default();
            Ok(parse_grok_turns_at(&text, offset))
        }
        ToolId::Kimi => {
            let dir = tools::find_kimi_session_dir(session_id)
                .ok_or_else(|| "没有找到这个 Kimi 会话的本地目录，无法读取对话。".to_string())?;
            let wire = dir.join("agents").join("main").join("wire.jsonl");
            let text = read_text_capped(&wire, JSONL_BYTE_CAP).unwrap_or_default();
            Ok(parse_kimi_turns(&text))
        }
    }
}

#[cfg(test)]
fn read_session_doc_for(project: &Project, path: &str) -> Result<SessionDocBody, String> {
    read_session_doc_with_reference(project, path, |_| Ok(false))
}

fn checked_document_file(
    project: &Project,
    path: &Path,
    referenced: impl FnOnce(&Path) -> Result<bool, String>,
) -> Result<PathBuf, String> {
    if path.as_os_str().is_empty() {
        return Err("文档路径无效".into());
    }
    let file = path.canonicalize().map_err(|_| "文档不存在或无法访问")?;
    if !file.is_file() {
        return Err("文档不存在或已被删掉".into());
    }
    if !path_allowed(&file, project) && !referenced(path)? {
        return Err("只能读取当前项目、本机会话目录或会话明确引用的文档".into());
    }
    Ok(file)
}

fn read_session_doc_with_reference(
    project: &Project,
    path: &str,
    referenced: impl FnOnce(&Path) -> Result<bool, String>,
) -> Result<SessionDocBody, String> {
    if let Some((tool_id, session_id)) = parse_summary_ref(path) {
        return read_session_summary(project, tool_id, &session_id);
    }
    let raw = Path::new(path.trim());
    let file = checked_document_file(project, raw, referenced)?;
    let meta = fs::metadata(&file).map_err(|err| format!("读取文档失败：{err}"))?;
    if meta.len() > DOC_BYTE_CAP {
        return Err("文档太大，请在编辑器里打开".into());
    }
    let text = fs::read_to_string(file).map_err(|err| format!("读取文档失败：{err}"))?;
    Ok(SessionDocBody {
        title: doc_title(raw),
        rel_path: rel_project_path(raw, &project.path),
        path: raw.to_string_lossy().into_owned(),
        text,
    })
}

fn image_mime_for_path(path: &Path) -> Option<&'static str> {
    match path.extension()?.to_str()?.to_ascii_lowercase().as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "gif" => Some("image/gif"),
        "webp" => Some("image/webp"),
        "svg" => Some("image/svg+xml"),
        "ico" => Some("image/x-icon"),
        "bmp" => Some("image/bmp"),
        "avif" => Some("image/avif"),
        _ => None,
    }
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn resolve_asset_candidate(doc_dir: &Path, asset_ref: &str) -> Result<PathBuf, String> {
    let trimmed = asset_ref.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with("//") {
        return Err("无效的图片地址".into());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("file://") {
        let url = tauri::Url::parse(trimmed).map_err(|_| "无效的本地图片地址".to_string())?;
        return url.to_file_path().map_err(|_| "无效的本地图片路径".to_string());
    }
    if lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
        || lower.starts_with("javascript:")
        || lower.starts_with("about:")
    {
        return Err("只允许读取本地图片资源".into());
    }
    let clean = trimmed.split(['?', '#']).next().unwrap_or("").trim();
    if clean.is_empty() {
        return Err("无效的图片地址".into());
    }
    let decoded = percent_decode_utf8(clean);
    let rel = PathBuf::from(decoded);
    Ok(if rel.is_absolute() { rel } else { doc_dir.join(rel) })
}

fn path_within_dir(file: &Path, dir: &Path) -> bool {
    let file_norm = normalize_path(&file.to_string_lossy());
    let dir_norm = normalize_path(&dir.to_string_lossy());
    file_norm == dir_norm || file_norm.starts_with(&(dir_norm + "/"))
}

fn read_session_doc_asset_with_reference(
    project: &Project,
    doc_path: &str,
    asset_ref: &str,
    referenced: impl FnOnce(&Path) -> Result<bool, String>,
) -> Result<String, String> {
    let doc_file = checked_document_file(project, Path::new(doc_path.trim()), referenced)?;
    let doc_dir = doc_file
        .parent()
        .ok_or_else(|| "无法定位文档所在目录".to_string())?
        .canonicalize()
        .map_err(|_| "无法定位文档所在目录".to_string())?;

    let candidate = resolve_asset_candidate(&doc_dir, asset_ref)?;
    let asset_file = candidate.canonicalize().map_err(|_| "图片不存在或无法访问".to_string())?;
    if !asset_file.is_file() {
        return Err("图片不存在或无法访问".into());
    }
    if !path_within_dir(&asset_file, &doc_dir) && !path_allowed(&asset_file, project) {
        return Err("只能读取文档同目录或项目允许范围内的图片".into());
    }
    let mime = image_mime_for_path(&asset_file).ok_or_else(|| "不支持的图片格式".to_string())?;
    let meta = fs::metadata(&asset_file).map_err(|err| format!("读取图片失败：{err}"))?;
    if meta.len() > DOC_ASSET_BYTE_CAP {
        return Err("图片体积过大，无法内联预览".into());
    }
    let bytes = fs::read(&asset_file).map_err(|err| format!("读取图片失败：{err}"))?;
    let encoded = base64::engine::general_purpose::STANDARD.encode(bytes);
    Ok(format!("data:{mime};base64,{encoded}"))
}

fn collect_grok_docs(session_dir: &Path, session_id: &str, project_cwd: &str) -> Vec<SessionDoc> {
    let mut docs: HashMap<String, SessionDoc> = HashMap::new();
    push_doc(&mut docs, session_dir.join("plan.md"), project_cwd, "grokbuild");
    if let Some(text) = read_text_capped(&session_dir.join("hunk_records.jsonl"), JSONL_BYTE_CAP) {
        collect_hunk_md(&text, session_id, project_cwd, session_dir, &mut docs);
    }
    let history = read_text_capped_tail(&session_dir.join("chat_history.jsonl"), JSONL_BYTE_CAP);
    if let Some(text) = history.as_deref() {
        collect_grok_tool_md(text, project_cwd, session_dir, &mut docs);
    }
    let summary = history.and_then(|text| last_assistant_from_turns(&parse_grok_turns(&text)));
    with_summary(
        finish_docs(docs),
        ToolId::Grokbuild,
        session_id,
        summary,
        file_mtime_millis(&session_dir.join("chat_history.jsonl")),
    )
}

fn collect_kimi_docs(session_dir: &Path, session_id: &str, project_cwd: &str) -> Vec<SessionDoc> {
    let mut docs: HashMap<String, SessionDoc> = HashMap::new();
    let plans = session_dir.join("agents").join("main").join("plans");
    collect_md_dir(&plans, project_cwd, "kimi", &mut docs);
    let versions = session_dir.join("agents").join("main").join("plan");
    collect_md_tree(&versions, project_cwd, "kimi", &mut docs);
    let wire = session_dir.join("agents").join("main").join("wire.jsonl");
    let wire_text = read_text_capped_tail(&wire, JSONL_BYTE_CAP);
    if let Some(text) = wire_text.as_deref() {
        collect_kimi_wire_md(text, project_cwd, session_dir, &mut docs);
    }
    let summary = wire_text.and_then(|text| last_assistant_from_turns(&parse_kimi_turns(&text)));
    with_summary(
        finish_docs(docs),
        ToolId::Kimi,
        session_id,
        summary,
        file_mtime_millis(&wire),
    )
}

fn collect_claude_docs(project_cwd: &str, session_id: &str) -> Vec<SessionDoc> {
    let Some(path) = tools::find_claude_session_file(project_cwd, session_id) else {
        return Vec::new();
    };
    let text = read_text_capped_tail(&path, JSONL_BYTE_CAP).unwrap_or_default();
    let mut docs: HashMap<String, SessionDoc> = HashMap::new();
    let summary = extract_claude_jsonl(&text, project_cwd, &mut docs);
    with_summary(
        finish_docs(docs),
        ToolId::Claude,
        session_id,
        summary,
        file_mtime_millis(&path),
    )
}

fn collect_md_dir(dir: &Path, project_cwd: &str, source: &str, docs: &mut HashMap<String, SessionDoc>) {
    let entries = match fs::read_dir(dir) {
        Ok(iter) => iter,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_file() {
            push_doc(docs, path, project_cwd, source);
        }
    }
}

fn collect_md_tree(dir: &Path, project_cwd: &str, source: &str, docs: &mut HashMap<String, SessionDoc>) {
    let entries = match fs::read_dir(dir) {
        Ok(iter) => iter,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_md_tree(&path, project_cwd, source, docs);
        } else if path.is_file() {
            push_doc(docs, path, project_cwd, source);
        }
    }
}

fn collect_hunk_md(
    text: &str,
    session_id: &str,
    project_cwd: &str,
    session_dir: &Path,
    docs: &mut HashMap<String, SessionDoc>,
) {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if let Some(id) = first_string(&value, &["sessionId", "session_id"]) {
            if id != session_id {
                continue;
            }
        }
        let path = match first_string(&value, &["filePath", "file_path", "path"]) {
            Some(p) => p,
            None => continue,
        };
        if !is_markdown_path(&path) {
            continue;
        }
        let file = PathBuf::from(&path);
        if !path_under_session_or_project(&file, session_dir, project_cwd) {
            continue;
        }
        push_doc(docs, file, project_cwd, "grokbuild");
    }
}

fn collect_grok_tool_md(
    text: &str,
    project_cwd: &str,
    session_dir: &Path,
    docs: &mut HashMap<String, SessionDoc>,
) {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || !line.contains("tool_calls") {
            continue;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if value.get("type").and_then(|v| v.as_str()) != Some("assistant") {
            continue;
        }
        let Some(calls) = value.get("tool_calls").and_then(|v| v.as_array()) else {
            continue;
        };
        for call in calls {
            let name = call.get("name").and_then(|v| v.as_str()).unwrap_or("");
            if !is_write_tool(name) {
                continue;
            }
            let args = parse_tool_args(call.get("arguments").unwrap_or(&Value::Null));
            let Some(path) = first_string(&args, &["file_path", "path", "target_file", "filePath"]) else {
                continue;
            };
            if !is_markdown_path(&path) {
                continue;
            }
            let file = PathBuf::from(&path);
            if path_under_session_or_project(&file, session_dir, project_cwd) {
                push_doc(docs, file, project_cwd, "grokbuild");
            }
        }
    }
}

fn parse_tool_args(value: &Value) -> Value {
    if let Some(s) = value.as_str() {
        return serde_json::from_str(s).unwrap_or(Value::Null);
    }
    value.clone()
}

fn collect_kimi_wire_md(
    text: &str,
    project_cwd: &str,
    session_dir: &Path,
    docs: &mut HashMap<String, SessionDoc>,
) {
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let event = if value.get("type").and_then(|v| v.as_str()) == Some("context.append_loop_event") {
            value.get("event").cloned().unwrap_or(Value::Null)
        } else {
            value
        };
        let ev_type = event.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let name = first_string(&event, &["name"]).unwrap_or_default();
        if ev_type != "tool.call" && event.get("type").and_then(|v| v.as_str()) != Some("tool.call") {
            if ev_type != "plan_mode.enter" {
                continue;
            }
        }
        let write_like = matches!(
            name.to_ascii_lowercase().as_str(),
            "write" | "edit" | "create"
        );
        if ev_type == "plan_mode.enter" {
            if let Some(id) = first_string(&event, &["id"]) {
                let plan = session_dir
                    .join("agents")
                    .join("main")
                    .join("plans")
                    .join(format!("{id}.md"));
                push_doc(docs, plan, project_cwd, "kimi");
            }
            continue;
        }
        if !write_like {
            continue;
        }
        let args = event.get("args").cloned().unwrap_or_else(|| {
            event
                .get("arguments")
                .cloned()
                .unwrap_or(Value::Null)
        });
        if let Some(path) = first_string(&args, &["path", "file_path", "target_file", "filePath"]) {
            if is_markdown_path(&path) {
                let file = PathBuf::from(path);
                if path_under_session_or_project(&file, session_dir, project_cwd) {
                    push_doc(docs, file, project_cwd, "kimi");
                }
            }
        }
    }
}

fn push_doc(docs: &mut HashMap<String, SessionDoc>, path: PathBuf, project_cwd: &str, source: &str) {
    if !is_markdown_path(&path.to_string_lossy()) || !path.is_file() {
        return;
    }
    let key = normalize_path(&path.to_string_lossy());
    if docs.contains_key(&key) {
        return;
    }
    docs.insert(
        key,
        SessionDoc {
            kind: doc_kind(&path),
            title: doc_title(&path),
            rel_path: rel_project_path(&path, project_cwd),
            path: path.to_string_lossy().into_owned(),
            updated_at: file_mtime_millis(&path),
            source: source.to_string(),
            round: None, excerpt: None, exists: Some(true),
        },
    );
}

fn finish_docs(docs: HashMap<String, SessionDoc>) -> Vec<SessionDoc> {
    let mut rows: Vec<SessionDoc> = docs.into_values().collect();
    rows.sort_by(|a, b| b.updated_at.cmp(&a.updated_at).then_with(|| a.title.cmp(&b.title)));
    rows.truncate(MAX_DOCS);
    rows
}

fn doc_title(path: &Path) -> String {
    let stem = path
        .file_stem()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "文档".into());
    if stem.eq_ignore_ascii_case("plan") {
        "Plan".into()
    } else {
        stem
    }
}

fn doc_kind(path: &Path) -> String {
    let norm = normalize_path(&path.to_string_lossy());
    if norm.ends_with("/plan.md") || norm.contains("/plans/") || norm.contains("/plan/") {
        "plan".into()
    } else if norm.contains("/specs/") {
        "spec".into()
    } else {
        "doc".into()
    }
}

fn is_markdown_path(path: &str) -> bool {
    normalize_path(path).ends_with(".md")
}

fn rel_project_path(path: &Path, project_cwd: &str) -> Option<String> {
    let file = normalize_path(&path.to_string_lossy());
    let root = normalize_path(project_cwd);
    if file == root {
        return None;
    }
    let prefix = format!("{root}/");
    file.strip_prefix(&prefix).map(|s| s.to_string())
}

fn path_under_session_or_project(path: &Path, session_dir: &Path, project_cwd: &str) -> bool {
    let file = normalize_path(&path.to_string_lossy());
    let session = normalize_path(&session_dir.to_string_lossy());
    let project = normalize_path(project_cwd);
    file == session
        || file.starts_with(&(session + "/"))
        || file == project
        || file.starts_with(&(project + "/"))
}

pub(crate) fn path_allowed(path: &Path, project: &Project) -> bool {
    let Ok(canonical) = path.canonicalize() else { return false; };
    let file = normalize_path(&canonical.to_string_lossy());
    let mut roots = vec![PathBuf::from(&project.path), tools::grok_home(), tools::kimi_home(), tools::pi_home(), tools::opencode_home()];
    roots.extend(crate::claude_accounts::session_homes());
    // Resolve the roots too, so symlinks and Windows extended paths compare consistently.
    roots.into_iter().map(|root| normalize_path(&root.canonicalize().unwrap_or(root).to_string_lossy()))
        .any(|root| file == root || file.starts_with(&(root + "/")))
}

fn summary_ref(tool_id: ToolId, session_id: &str) -> String {
    format!("{SUMMARY_PREFIX}{}/{session_id}", tool_id.as_str())
}

fn parse_summary_ref(path: &str) -> Option<(ToolId, String)> {
    let rest = path.strip_prefix(SUMMARY_PREFIX)?;
    let (tool, session) = rest.split_once('/')?;
    let tool = ToolId::parse(tool)?;
    let session = session.trim();
    if session.is_empty() {
        return None;
    }
    Some((tool, session.to_string()))
}

fn with_summary(
    mut docs: Vec<SessionDoc>,
    tool_id: ToolId,
    session_id: &str,
    summary: Option<String>,
    updated_at: i64,
) -> Vec<SessionDoc> {
    if summary
        .as_deref()
        .map(|text| text.trim().chars().count() >= MIN_SUMMARY_CHARS)
        .unwrap_or(false)
    {
        docs.insert(
            0,
            SessionDoc {
                kind: "summary".into(),
                title: "本轮总结".into(),
                path: summary_ref(tool_id, session_id),
                rel_path: None,
                updated_at,
                source: tool_id.as_str().into(),
                round: None, excerpt: None, exists: Some(true),
            },
        );
        docs.truncate(MAX_DOCS);
    }
    docs
}

fn last_assistant_from_turns(turns: &[SessionTurn]) -> Option<String> {
    turns
        .iter()
        .rev()
        .find(|turn| turn.role == "assistant" && turn.text.trim().chars().count() >= MIN_SUMMARY_CHARS)
        .map(|turn| turn.text.clone())
}

fn read_session_summary(project: &Project, tool_id: ToolId, session_id: &str) -> Result<SessionDocBody, String> {
    let text = match tool_id {
        ToolId::Grokbuild => {
            let dir = tools::find_grok_session_dir(&project.path, session_id)
                .ok_or_else(|| "没有找到这个 Grok 会话的本地目录。".to_string())?;
            let raw = read_text_capped_tail(&dir.join("chat_history.jsonl"), JSONL_BYTE_CAP).unwrap_or_default();
            last_assistant_from_turns(&parse_grok_turns(&raw))
        }
        ToolId::Kimi => {
            let dir = tools::find_kimi_session_dir(session_id)
                .ok_or_else(|| "没有找到这个 Kimi 会话的本地目录。".to_string())?;
            let wire = dir.join("agents").join("main").join("wire.jsonl");
            let raw = read_text_capped_tail(&wire, JSONL_BYTE_CAP).unwrap_or_default();
            last_assistant_from_turns(&parse_kimi_turns(&raw))
        }
        ToolId::Claude => {
            let path = tools::find_claude_session_file(&project.path, session_id)
                .ok_or_else(|| "没有找到这个 Claude 会话的本地记录。".to_string())?;
            let raw = read_text_capped_tail(&path, JSONL_BYTE_CAP).unwrap_or_default();
            extract_claude_jsonl(&raw, &project.path, &mut HashMap::new())
        }
        ToolId::Opencode | ToolId::Pi | ToolId::Omp | ToolId::Antigravity | ToolId::Dsh => None,
    }
    .ok_or_else(|| "这次会话还没有可展示的总结。".to_string())?;
    Ok(SessionDocBody {
        path: summary_ref(tool_id, session_id),
        title: "本轮总结".into(),
        rel_path: None,
        text,
    })
}

fn is_write_tool(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "write" | "edit" | "create" | "write_file" | "edit_file" | "search_replace" | "str_replace"
    )
}

fn extract_claude_jsonl(
    text: &str,
    project_cwd: &str,
    docs: &mut HashMap<String, SessionDoc>,
) -> Option<String> {
    let mut last_summary = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        if value.get("type").and_then(|v| v.as_str()) != Some("assistant") {
            continue;
        }
        let message = value.get("message").unwrap_or(&value);
        take_claude_content(
            message.get("content").unwrap_or(&Value::Null),
            project_cwd,
            docs,
            &mut last_summary,
        );
    }
    last_summary
}

fn take_claude_content(
    content: &Value,
    project_cwd: &str,
    docs: &mut HashMap<String, SessionDoc>,
    last_summary: &mut Option<String>,
) {
    if let Some(s) = content.as_str() {
        if s.trim().chars().count() >= MIN_SUMMARY_CHARS {
            *last_summary = Some(s.to_string());
        }
        return;
    }
    let Some(items) = content.as_array() else {
        return;
    };
    for item in items {
        let kind = item.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if kind == "text" {
            if let Some(s) = item.get("text").and_then(|v| v.as_str()) {
                if s.trim().chars().count() >= MIN_SUMMARY_CHARS {
                    *last_summary = Some(s.to_string());
                }
            }
            continue;
        }
        if kind != "tool_use" {
            continue;
        }
        let name = item.get("name").and_then(|v| v.as_str()).unwrap_or("");
        if !is_write_tool(name) {
            continue;
        }
        let input = item.get("input").unwrap_or(&Value::Null);
        let Some(path) = first_string(input, &["file_path", "path", "target_file", "filePath"]) else {
            continue;
        };
        if !is_markdown_path(&path) {
            continue;
        }
        let file = PathBuf::from(&path);
        if path_under_session_or_project(&file, Path::new(project_cwd), project_cwd) {
            push_doc(docs, file, project_cwd, "claude");
        }
    }
}

// Flows compare turn ids across polls, so they must survive the window sliding
// and the newest turns must always be in it.
fn push_stable_turn(turns: &mut Vec<SessionTurn>, id: Option<String>, role: &str, text: String) {
    if turns.len() >= MAX_TURNS {
        turns.remove(0);
    }
    push_turn(turns, role, text);
    if let (Some(turn), Some(id)) = (turns.last_mut(), id) {
        turn.id = id;
    }
}

fn mark_assistant_working(turns: &mut [SessionTurn], working: bool) {
    if let Some(last) = turns.last_mut().filter(|turn| turn.role == "assistant") {
        last.working = working;
    }
}

fn claude_record_id(record: &Value) -> Option<String> {
    record.get("uuid").and_then(|v| v.as_str()).map(str::to_string)
}

pub(crate) fn parse_claude_turns(text: &str) -> Vec<SessionTurn> {
    let mut turns = Vec::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let message = value.get("message").unwrap_or(&value);
        if kind == "user" {
            if let Some(body) = claude_plain_text(message.get("content").unwrap_or(&Value::Null)) {
                if let Some(text) = clean_user_text(&body) {
                    push_stable_turn(&mut turns, claude_record_id(&value), "user", text);
                }
            }
        } else if kind == "assistant" {
            if let Some(body) = claude_plain_text(message.get("content").unwrap_or(&Value::Null)) {
                push_stable_turn(&mut turns, claude_record_id(&value), "assistant", body);
            }
            // Records without text still say whether the turn went on.
            let more = message.get("stop_reason").and_then(|v| v.as_str()) == Some("tool_use");
            mark_assistant_working(&mut turns, more);
        }
    }
    turns
}

fn read_text_capped_tail(path: &Path, max_bytes: u64) -> Option<String> {
    read_tail_at(path, max_bytes).map(|(text, _)| text)
}

// Also returns where the text starts in the file, skipping any cut first line.
fn read_tail_at(path: &Path, max_bytes: u64) -> Option<(String, u64)> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len <= max_bytes {
        let mut text = String::new();
        file.read_to_string(&mut text).ok()?;
        return Some((text, 0));
    }
    let start = len - max_bytes;
    file.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = vec![0u8; max_bytes as usize];
    let n = file.read(&mut buf).ok()?;
    let skip = buf[..n].iter().position(|byte| *byte == b'\n').map_or(0, |at| at + 1);
    Some((String::from_utf8_lossy(&buf[skip..n]).into_owned(), start + skip as u64))
}

fn read_text_capped(path: &Path, max_bytes: u64) -> Option<String> {
    let mut file = fs::File::open(path).ok()?;
    let len = file.metadata().ok()?.len();
    if len <= max_bytes {
        let mut text = String::new();
        file.read_to_string(&mut text).ok()?;
        return Some(text);
    }
    let mut buf = vec![0u8; max_bytes as usize];
    file.rewind().ok()?;
    let n = file.read(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf[..n]).into_owned())
}

pub(crate) fn parse_grok_turns(text: &str) -> Vec<SessionTurn> {
    parse_grok_turns_at(text, 0)
}

// Grok records carry no id. The file is append-only, so a line's offset is one.
fn parse_grok_turns_at(text: &str, base: u64) -> Vec<SessionTurn> {
    let mut turns = Vec::new();
    let mut next = base;
    for raw in text.split_inclusive('\n') {
        let offset = next;
        next += raw.len() as u64;
        let line = raw.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if value.get("synthetic_reason").is_some() {
            continue;
        }
        let role = match kind {
            "user" => "user",
            "assistant" => "assistant",
            _ => continue,
        };
        let body = json_text(value.get("content").unwrap_or(&Value::Null));
        let text = if role == "user" {
            body.and_then(|body| clean_user_text(&body))
        } else {
            body.map(|body| body.trim().to_string()).filter(|body| !body.is_empty())
        };
        if let Some(text) = text {
            push_stable_turn(&mut turns, Some(format!("b-{offset}")), role, text);
        }
        if role == "assistant" {
            let more = value.get("tool_calls").and_then(Value::as_array).is_some_and(|calls| !calls.is_empty());
            mark_assistant_working(&mut turns, more);
        }
    }
    turns
}

pub(crate) fn parse_kimi_turns(text: &str) -> Vec<SessionTurn> {
    let mut turns = Vec::new();
    let mut asst = String::new();
    let mut asst_turn = String::new();
    let flush_asst = |turns: &mut Vec<SessionTurn>, asst: &mut String, asst_turn: &mut String| {
        let body = std::mem::take(asst).trim().to_string();
        asst_turn.clear();
        if !body.is_empty() {
            push_turn(turns, "assistant", body);
        }
    };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let value: Value = match serde_json::from_str(line) {
            Ok(v) => v,
            Err(_) => continue,
        };
        let kind = value.get("type").and_then(|v| v.as_str()).unwrap_or("");
        if kind == "context.append_message" {
            let message = value.get("message").cloned().unwrap_or(Value::Null);
            let role = message.get("role").and_then(|v| v.as_str()).unwrap_or("");
            let Some(body) = json_text(message.get("content").unwrap_or(&Value::Null)) else {
                continue;
            };
            if role == "user" {
                if let Some(text) = clean_user_text(&body) {
                    flush_asst(&mut turns, &mut asst, &mut asst_turn);
                    push_turn(&mut turns, "user", text);
                }
            } else if role == "assistant" {
                let trimmed = body.trim();
                if !trimmed.is_empty() {
                    if !asst.is_empty() {
                        asst.push('\n');
                    }
                    asst.push_str(trimmed);
                }
            }
        } else if kind == "turn.prompt" {
            if let Some(body) = json_text(value.get("input").unwrap_or(&Value::Null)) {
                if let Some(text) = clean_user_text(&body) {
                    flush_asst(&mut turns, &mut asst, &mut asst_turn);
                    push_turn(&mut turns, "user", text);
                }
            }
        } else if kind == "context.append_loop_event" || kind == "tool.call" {
            let event = if kind == "context.append_loop_event" {
                value.get("event").cloned().unwrap_or(Value::Null)
            } else {
                value.clone()
            };
            let ev_type = event.get("type").and_then(|v| v.as_str()).unwrap_or(kind);
            if ev_type == "content.part" {
                let part = event.get("part").cloned().unwrap_or(Value::Null);
                if part.get("type").and_then(|v| v.as_str()) == Some("text") {
                    if let Some(body) = json_text(part.get("text").unwrap_or(&Value::Null)) {
                        let turn_id = first_string(&event, &["turnId", "turn_id"]).unwrap_or_default();
                        if !asst_turn.is_empty() && turn_id != asst_turn && !asst.is_empty() {
                            flush_asst(&mut turns, &mut asst, &mut asst_turn);
                        }
                        if asst_turn.is_empty() {
                            asst_turn = turn_id;
                        }
                        let trimmed = body.trim();
                        if !trimmed.is_empty() {
                            if !asst.is_empty() {
                                asst.push('\n');
                            }
                            asst.push_str(trimmed);
                        }
                    }
                }
            } else if ev_type == "step.end" || ev_type == "turn.ended" {
                flush_asst(&mut turns, &mut asst, &mut asst_turn);
            }
        } else if kind == "turn.ended" {
            flush_asst(&mut turns, &mut asst, &mut asst_turn);
        }
        if turns.len() >= MAX_TURNS {
            break;
        }
    }
    flush_asst(&mut turns, &mut asst, &mut asst_turn);
    turns.truncate(MAX_TURNS);
    turns
}

fn push_turn(turns: &mut Vec<SessionTurn>, role: &str, text: String) {
    if turns.len() >= MAX_TURNS {
        return;
    }
    let mut text = text;
    if text.chars().count() > MAX_TURN_CHARS {
        text = text.chars().take(MAX_TURN_CHARS).collect();
    }
    let excerpt = truncate_title(&text, 120);
    turns.push(SessionTurn {
        id: format!("t-{}", turns.len()),
        role: role.to_string(),
        excerpt,
        text,
        working: false,
    });
}

fn claude_plain_text(content: &Value) -> Option<String> {
    if let Some(s) = content.as_str() {
        let t = s.trim();
        return (!t.is_empty()).then(|| s.to_string());
    }
    let items = content.as_array()?;
    let mut parts = Vec::new();
    for item in items {
        if item.get("type").and_then(|v| v.as_str()) != Some("text") {
            continue;
        }
        if let Some(s) = item.get("text").and_then(|v| v.as_str()) {
            if !s.trim().is_empty() {
                parts.push(s.to_string());
            }
        }
    }
    let joined = parts.join("\n");
    (!joined.trim().is_empty()).then_some(joined)
}

fn json_text(value: &Value) -> Option<String> {
    if let Some(s) = value.as_str() {
        let t = s.trim();
        return (!t.is_empty()).then(|| s.to_string());
    }
    if let Some(arr) = value.as_array() {
        let mut parts = Vec::new();
        for item in arr {
            if let Some(s) = item.as_str() {
                if !s.trim().is_empty() {
                    parts.push(s.to_string());
                }
                continue;
            }
            if let Some(s) = first_string(item, &["text", "content"]) {
                parts.push(s);
            }
        }
        let joined = parts.join("\n");
        return (!joined.trim().is_empty()).then_some(joined);
    }
    first_string(value, &["text", "content"])
}

fn extract_tag(text: &str, tag: &str) -> Option<String> {
    let start_tag = format!("<{tag}>");
    let end_tag = format!("</{tag}>");
    let start = text.find(&start_tag)? + start_tag.len();
    let end = text[start..].find(&end_tag)? + start;
    Some(text[start..end].to_string())
}

fn clean_user_text(text: &str) -> Option<String> {
    if let Some(query) = extract_tag(text, "user_query") {
        let query = query.trim();
        if !query.is_empty() {
            return Some(query.to_string());
        }
    }
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with("<system-reminder>")
        || trimmed.starts_with("<user_info>")
        || trimmed.starts_with("<rules>")
        || trimmed.starts_with("<git-context>")
    {
        return None;
    }
    Some(trimmed.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::Project;
    use crate::tools::parse_time_value;
    use std::io::Write;
    use tempfile::tempdir;

    fn project(path: &Path) -> Project {
        Project {
            id: "p1".into(),
            name: "demo".into(),
            path: path.to_string_lossy().into_owned(),
            proxy_enabled: false,
            proxy_url: String::new(),
            created_at: String::new(),
        }
    }

    #[test]
    fn claude_text_before_a_tool_call_is_not_the_end_of_the_turn() {
        use serde_json::json;

        let assistant = |content: Value, stop: &str| {
            json!({ "type": "assistant", "message": { "content": content, "stop_reason": stop } }).to_string()
        };
        let text = |body: &str| json!([{ "type": "text", "text": body }]);
        let tool = json!([{ "type": "tool_use", "name": "Write", "input": {} }]);
        let opening = assistant(text("我先写文件"), "tool_use");
        let call = assistant(tool, "tool_use");
        let working = parse_claude_turns(&format!("{opening}\n{call}"));
        assert_eq!(working.len(), 1);
        assert!(working[0].working);

        let done = parse_claude_turns(&format!("{opening}\n{call}\n{}", assistant(text("写好了"), "end_turn")));
        assert_eq!(done.iter().map(|turn| turn.working).collect::<Vec<_>>(), vec![true, false]);

        let silent = parse_claude_turns(&format!("{opening}\n{}", assistant(json!([]), "end_turn")));
        assert!(!silent[0].working);
    }

    #[test]
    fn claude_turn_ids_stay_stable_and_the_newest_turns_are_kept() {
        use serde_json::json;

        let lines: Vec<String> = (0..MAX_TURNS + 5)
            .map(|i| {
                json!({
                    "type": "assistant",
                    "uuid": format!("u-{i}"),
                    "message": { "content": [{ "type": "text", "text": format!("第 {i} 条") }], "stop_reason": "end_turn" }
                })
                .to_string()
            })
            .collect();
        let turns = parse_claude_turns(&lines.join("\n"));
        assert_eq!(turns.len(), MAX_TURNS);
        assert_eq!(turns[0].id, "u-5");
        assert_eq!(turns.last().unwrap().id, format!("u-{}", MAX_TURNS + 4));
    }

    #[test]
    fn grok_text_before_a_tool_call_is_not_the_end_of_the_turn() {
        use serde_json::json;

        let calling = |text: &str| json!({ "type": "assistant", "content": text, "tool_calls": [{ "id": "c1" }] }).to_string();
        let done = |text: &str| json!({ "type": "assistant", "content": text }).to_string();
        let result = json!({ "type": "tool_result", "content": "ok", "tool_call_id": "c1" }).to_string();

        let working = parse_grok_turns(&format!("{}\n{result}\n{}", calling("我先看看"), calling("")));
        assert_eq!(working.len(), 1);
        assert!(working[0].working);

        let finished = parse_grok_turns(&format!("{}\n{result}\n{}", calling("我先看看"), done("写好了")));
        assert_eq!(finished.iter().map(|turn| turn.working).collect::<Vec<_>>(), vec![true, false]);

        let silent = parse_grok_turns(&format!("{}\n{}", calling("我先看看"), done("")));
        assert!(!silent[0].working);
    }

    #[test]
    fn grok_turn_ids_stay_stable_and_the_newest_turns_are_kept() {
        use serde_json::json;

        let lines: Vec<String> = (0..MAX_TURNS + 5)
            .map(|i| json!({ "type": "assistant", "content": "同样的回复" }).to_string().replace("回复", &format!("回复{i}")))
            .collect();
        let early = parse_grok_turns(&lines[..MAX_TURNS].join("\n"));
        let later = parse_grok_turns(&lines.join("\n"));
        assert_eq!(later.len(), MAX_TURNS);
        assert_eq!(later[0].id, early[5].id);
        assert!(later.last().unwrap().text.ends_with(&format!("回复{}", MAX_TURNS + 4)));
        assert!(!early.iter().any(|turn| turn.id == later.last().unwrap().id));
    }

    #[test]
    fn tail_reads_report_where_the_kept_text_starts() {
        let path = std::env::temp_dir().join(format!("session-tail-{}.jsonl", std::process::id()));
        fs::write(&path, "第一行很长很长\n第二行\n第三行\n").unwrap();
        let (text, offset) = read_tail_at(&path, 25).unwrap();
        let whole = fs::read(&path).unwrap();
        let _ = fs::remove_file(&path);
        assert_eq!(text, "第二行\n第三行\n");
        assert_eq!(&whole[offset as usize..], text.as_bytes());
    }

    #[test]
    fn grok_turns_skip_system_and_extract_user_query() {
        let text = r#"
{"type":"system","content":"ignore"}
{"type":"user","content":[{"type":"text","text":"<user_info>\nOS</user_info>"}]}
{"type":"user","synthetic_reason":"system_reminder","content":[{"type":"text","text":"<user_query>hidden</user_query>"}]}
{"type":"user","content":[{"type":"text","text":"<user_query>\n修圆角\n</user_query>"}]}
{"type":"reasoning","content":"think"}
{"type":"assistant","content":"已经改好了"}
{"type":"assistant","content":""}
"#;
        let turns = parse_grok_turns(text);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].role, "user");
        assert_eq!(turns[0].text, "修圆角");
        assert_eq!(turns[1].role, "assistant");
        assert_eq!(turns[1].text, "已经改好了");
        assert!(turns[0].excerpt.contains("修圆角"));
    }

    #[test]
    fn kimi_turns_merge_text_parts() {
        let text = r#"
{"type":"context.append_message","message":{"role":"user","content":[{"type":"text","text":"看一下门户"}]}}
{"type":"context.append_message","message":{"role":"user","content":[{"type":"text","text":"<system-reminder> x"}]}}
{"type":"context.append_loop_event","event":{"type":"content.part","turnId":"t1","part":{"type":"think","think":"..."}}}
{"type":"context.append_loop_event","event":{"type":"content.part","turnId":"t1","part":{"type":"text","text":"先读配置"}}}
{"type":"context.append_loop_event","event":{"type":"content.part","turnId":"t1","part":{"type":"text","text":"再改标题"}}}
{"type":"turn.ended"}
"#;
        let turns = parse_kimi_turns(text);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].text, "看一下门户");
        assert_eq!(turns[1].role, "assistant");
        assert!(turns[1].text.contains("先读配置"));
        assert!(turns[1].text.contains("再改标题"));
    }

    #[test]
    fn grok_docs_from_plan_and_hunk_records() {
        let dir = tempdir().unwrap();
        let project_root = dir.path().join("proj");
        let session = dir.path().join("session");
        let plans = project_root.join("docs").join("superpowers").join("plans");
        fs::create_dir_all(&plans).unwrap();
        fs::create_dir_all(&session).unwrap();
        fs::write(session.join("plan.md"), "# Plan\n").unwrap();
        let skill = plans.join("2026-09-11-rail.md");
        fs::write(&skill, "# rail\n").unwrap();
        let unrelated = project_root.join("docs").join("unrelated.md");
        fs::create_dir_all(unrelated.parent().unwrap()).unwrap();
        fs::write(&unrelated, "nope").unwrap();
        let mut hunk = fs::File::create(session.join("hunk_records.jsonl")).unwrap();
        writeln!(
            hunk,
            r#"{{"filePath":"{}","sessionId":"sid-1"}}"#,
            skill.to_string_lossy().replace('\\', "\\\\")
        )
        .unwrap();

        let docs = collect_grok_docs(&session, "sid-1", &project_root.to_string_lossy());
        let titles: Vec<_> = docs.iter().map(|d| d.title.as_str()).collect();
        assert!(titles.contains(&"Plan"));
        assert!(titles.contains(&"2026-09-11-rail"));
        assert!(!titles.iter().any(|t| *t == "unrelated"));
        let rail = docs.iter().find(|d| d.title == "2026-09-11-rail").unwrap();
        assert_eq!(rail.kind, "plan");
        assert_eq!(
            rail.rel_path.as_deref(),
            Some("docs/superpowers/plans/2026-09-11-rail.md")
        );
    }

    #[test]
    fn grok_docs_from_chat_history_write_and_search_replace() {
        let dir = tempdir().unwrap();
        let project_root = dir.path().join("proj");
        let session = dir.path().join("session");
        fs::create_dir_all(&project_root).unwrap();
        fs::create_dir_all(&session).unwrap();
        let notes = project_root.join("notes.md");
        let guide = project_root.join("guide.md");
        fs::write(&notes, "# notes\n").unwrap();
        fs::write(&guide, "# guide\n").unwrap();
        let write_line = serde_json::json!({
            "type": "assistant",
            "content": "writing",
            "tool_calls": [{
                "name": "write",
                "arguments": serde_json::json!({ "file_path": notes }).to_string()
            }]
        });
        let edit_line = serde_json::json!({
            "type": "assistant",
            "content": "editing",
            "tool_calls": [{
                "name": "search_replace",
                "arguments": serde_json::json!({ "file_path": guide }).to_string()
            }]
        });
        fs::write(
            session.join("chat_history.jsonl"),
            format!("{write_line}\n{edit_line}\n"),
        )
        .unwrap();
        let docs = collect_grok_docs(&session, "sid-2", &project_root.to_string_lossy());
        let titles: Vec<_> = docs.iter().map(|d| d.title.as_str()).collect();
        assert!(titles.contains(&"notes"));
        assert!(titles.contains(&"guide"));
    }

    #[test]
    fn kimi_docs_from_plans_dir_and_wire() {
        let dir = tempdir().unwrap();
        let project_root = dir.path().join("proj");
        let session = dir.path().join("session");
        let plans = session.join("agents").join("main").join("plans");
        let versions = session
            .join("agents")
            .join("main")
            .join("plan")
            .join("batgirl-kid-flash-hawkeye");
        fs::create_dir_all(&plans).unwrap();
        fs::create_dir_all(&versions).unwrap();
        fs::create_dir_all(&project_root).unwrap();
        fs::write(plans.join("batgirl-kid-flash-hawkeye.md"), "# p\n").unwrap();
        fs::write(versions.join("v1.md"), "# v1\n").unwrap();
        let extra = project_root.join("docs").join("note.md");
        fs::create_dir_all(extra.parent().unwrap()).unwrap();
        fs::write(&extra, "note").unwrap();
        fs::write(
            session.join("agents").join("main").join("wire.jsonl"),
            format!(
                "{}\n{}\n",
                r#"{"type":"plan_mode.enter","id":"batgirl-kid-flash-hawkeye"}"#,
                format!(
                    r#"{{"type":"context.append_loop_event","event":{{"type":"tool.call","name":"Write","args":{{"path":"{}"}}}}}}"#,
                    extra.to_string_lossy().replace('\\', "\\\\")
                )
            ),
        )
        .unwrap();

        let docs = collect_kimi_docs(&session, "sid-kimi", &project_root.to_string_lossy());
        let titles: Vec<_> = docs.iter().map(|d| d.title.as_str()).collect();
        assert!(titles.contains(&"batgirl-kid-flash-hawkeye"));
        assert!(titles.contains(&"v1"));
        assert!(titles.contains(&"note"));
    }

    #[test]
    fn browser_uses_the_authorized_html_file_and_encodes_its_name() {
        let dir = tempdir().unwrap();
        let project_root = dir.path().join("project");
        fs::create_dir(&project_root).unwrap();
        let project = project(&project_root);
        let html = project_root.join("报告 #50% & 对比.HtM");
        // Opening the original in a browser also works above the in-app reading limit.
        fs::File::create(&html).unwrap().set_len(DOC_BYTE_CAP + 1).unwrap();
        let url = session_html_url(&project, &html, |_| panic!("local file")).unwrap();
        assert_eq!(url.scheme(), "file");
        assert!(url.fragment().is_none());
        assert_eq!(url.to_file_path().unwrap().canonicalize().unwrap(), html.canonicalize().unwrap());

        let external = dir.path().join("交付文档.html");
        fs::write(&external, "<p>报告</p>").unwrap();
        assert!(session_html_url(&project, &external, |_| Ok(false)).is_err());
        assert!(session_html_url(&project, &external, |path| Ok(path == external)).is_ok());
        let md = project_root.join("summary.md");
        fs::write(&md, "text").unwrap();
        assert!(session_html_url(&project, &md, |_| Ok(true)).is_err());
        assert!(session_html_url(&project, &project_root.join("missing.html"), |_| Ok(true)).is_err());
    }

    #[test]
    fn read_rejects_outside_project_and_homes() {
        let dir = tempdir().unwrap();
        let project_root = dir.path().join("proj");
        fs::create_dir_all(&project_root).unwrap();
        let outside = dir.path().join("secret.md");
        fs::write(&outside, "nope").unwrap();
        let err = read_session_doc_for(&project(project_root.as_path()), &outside.to_string_lossy())
            .unwrap_err();
        assert!(err.contains("只能读取"));
    }

    #[test]
    fn doc_asset_reads_relative_sibling_and_blocks_escape_or_non_image() {
        let dir = tempdir().unwrap();
        let project_root = dir.path().join("proj");
        let external_dir = dir.path().join("external-report");
        let sub_dir = external_dir.join("assets");
        fs::create_dir_all(&project_root).unwrap();
        fs::create_dir_all(&sub_dir).unwrap();
        let proj = project(&project_root);

        let html = external_dir.join("preview.html");
        fs::write(&html, "<img src=\"./icon.png\">").unwrap();
        let png = external_dir.join("icon.png");
        fs::write(&png, b"\x89PNG\r\n\x1a\n").unwrap();
        let spaced = sub_dir.join("demo 图标.svg");
        fs::write(&spaced, b"<svg/>").unwrap();
        let secret_txt = external_dir.join(".env");
        fs::write(&secret_txt, "SECRET=1").unwrap();
        let parent_img = dir.path().join("outside.png");
        fs::write(&parent_img, b"\x89PNG\r\n\x1a\n").unwrap();

        let ref_ok = |p: &Path| Ok(p == html);
        let data_url = read_session_doc_asset_with_reference(
            &proj,
            &html.to_string_lossy(),
            "./icon.png?v=1#top",
            ref_ok,
        )
        .unwrap();
        assert!(data_url.starts_with("data:image/png;base64,"));

        let svg_url = read_session_doc_asset_with_reference(
            &proj,
            &html.to_string_lossy(),
            "assets/demo%20%E5%9B%BE%E6%A0%87.svg",
            ref_ok,
        )
        .unwrap();
        assert!(svg_url.starts_with("data:image/svg+xml;base64,"));

        let file_url = tauri::Url::from_file_path(&png).unwrap().to_string();
        assert!(read_session_doc_asset_with_reference(
            &proj,
            &html.to_string_lossy(),
            &file_url,
            ref_ok,
        )
        .unwrap()
        .starts_with("data:image/png;base64,"));

        // Must reject non-image files even in the same directory
        assert!(read_session_doc_asset_with_reference(
            &proj,
            &html.to_string_lossy(),
            "./.env",
            ref_ok,
        )
        .is_err());

        // Must reject path traversal outside external_dir when not under project_root
        assert!(read_session_doc_asset_with_reference(
            &proj,
            &html.to_string_lossy(),
            "../outside.png",
            ref_ok,
        )
        .is_err());

        // Must reject remote URLs
        assert!(read_session_doc_asset_with_reference(
            &proj,
            &html.to_string_lossy(),
            "https://example.com/a.png",
            ref_ok,
        )
        .is_err());
    }

    #[test]
    fn parse_time_from_hunk_is_optional() {
        let ts = parse_time_value(&Value::String("2026-08-12T01:38:47.527606400Z".into()));
        assert!(ts.is_some());
    }

    #[test]
    fn claude_jsonl_collects_written_markdown_and_last_summary() {
        let dir = tempdir().unwrap();
        let project_root = dir.path().join("proj");
        fs::create_dir_all(&project_root).unwrap();
        let md = project_root.join("notes.md");
        fs::write(&md, "# notes\n").unwrap();
        let path = md.to_string_lossy().replace('\\', "/");
        let text = format!(
            "{}\n{}\n{}\n",
            r#"{"type":"user","message":{"content":[{"type":"text","text":"write the notes"}]}}"#,
            format!(
                r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","name":"Write","input":{{"file_path":"{path}"}}}}]}}}}"#
            ),
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"Install steps are now in notes.md for the next run."}]}}"#
        );
        let mut docs = HashMap::new();
        let summary = extract_claude_jsonl(&text, &project_root.to_string_lossy(), &mut docs);
        assert!(summary.as_deref().unwrap().contains("Install steps"));
        let rows = with_summary(finish_docs(docs), ToolId::Claude, "sess-1", summary, 9);
        assert_eq!(rows[0].kind, "summary");
        assert_eq!(rows[0].title, "本轮总结");
        assert!(rows.iter().any(|doc| doc.title == "notes"));
        let (tool, sid) = parse_summary_ref(&rows[0].path).unwrap();
        assert_eq!(tool, ToolId::Claude);
        assert_eq!(sid, "sess-1");
    }

    #[test]
    fn grok_last_assistant_is_used_as_summary() {
        let text = r#"
{"type":"user","content":[{"type":"text","text":"<user_query>\n修圆角\n</user_query>"}]}
{"type":"assistant","content":"已经把窗口圆角和浅色对比改到现有 token。"}
"#;
        let summary = last_assistant_from_turns(&parse_grok_turns(text)).unwrap();
        assert!(summary.contains("窗口圆角"));
    }
}
