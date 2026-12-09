use super::{chromium::linked, source_key, LocalCollection, Selection};
use crate::posttool::{err, storage::definition_value};
use serde_json::{json, Value};
use std::{
    collections::BTreeSet,
    fs,
    io::Read,
    path::{Path, PathBuf},
};

const SOURCE: &str = "postman-native-git";
const MAX_BYTES: usize = 16 * 1024 * 1024;

fn directory(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && !linked(&m))
}

fn entries(dir: &Path) -> Result<Vec<PathBuf>, String> {
    let mut paths = Vec::new();
    for e in fs::read_dir(dir).map_err(err)? {
        let path = e.map_err(err)?.path();
        if !linked(&fs::symlink_metadata(&path).map_err(err)?) {
            paths.push(path);
        }
    }
    paths.sort();
    Ok(paths)
}

fn name(path: &Path) -> &str {
    path.file_name().and_then(|s| s.to_str()).unwrap_or("")
}

fn request_stem(file: &str) -> Option<&str> {
    file.strip_suffix(".request.yaml")
        .or_else(|| file.strip_suffix(".request.yml"))
}

fn metadata(dir: &Path) -> Option<PathBuf> {
    let assets = dir.join(".resources");
    if !directory(&assets) {
        return None;
    }
    ["definition.yaml", "definition.yml"]
        .map(|n| assets.join(n))
        .into_iter()
        .find(|p| fs::symlink_metadata(p).is_ok_and(|m| m.is_file() && !linked(&m)))
}

struct Reader {
    selected: bool,
    folders: usize,
    requests: usize,
    bytes: usize,
    warnings: BTreeSet<String>,
}

impl Reader {
    fn yaml(&mut self, path: &Path) -> Result<Value, String> {
        let f = fs::File::open(path).map_err(err)?;
        let mut input = String::new();
        f.take(MAX_BYTES as u64 + 1)
            .read_to_string(&mut input)
            .map_err(err)?;
        self.bytes += input.len();
        if input.len() > MAX_BYTES || (self.selected && self.bytes > MAX_BYTES) {
            return Err("集合定义超过 16 MiB".into());
        }
        definition_value(&input).map_err(|e| format!("无法读取 {}。{e}", name(path)))
    }

    fn options(&mut self, meta: &Value) -> Value {
        let mut opts = json!({});
        if let Some(vars) = meta.get("variables") {
            opts["variable"] = pairs(vars);
        }
        if let Some(auth) = meta.get("auth") {
            if let Some(kind) = auth["type"].as_str() {
                opts["auth"] = json!({"type":kind, (kind): pairs(&auth["credentials"])});
            } else {
                self.warnings
                    .insert("集合中的鉴权选择规则需在导入后配置".into());
            }
        }
        if let Some(scripts) = meta["scripts"].as_array() {
            let mut events = Vec::new();
            for script in scripts {
                let listen = match script["type"].as_str() {
                    Some("beforeRequest") => "prerequest",
                    Some("afterResponse") => "test",
                    _ => continue,
                };
                if let Some(code) = script["code"].as_str() {
                    events.push(json!({"listen":listen,"script":{"exec": code}}));
                }
            }
            opts["event"] = json!(events);
        }
        opts
    }

    fn folder(&mut self, dir: &Path, depth: usize) -> Result<Value, String> {
        if depth > 16 {
            return Err("集合嵌套超过 16 层".into());
        }
        let meta = metadata(dir)
            .map(|p| self.yaml(&p))
            .transpose()?
            .unwrap_or(Value::Null);
        let mut node = if self.selected {
            self.options(&meta)
        } else {
            json!({})
        };
        node["name"] = json!(meta["name"].as_str().unwrap_or(name(dir)));
        let mut items = Vec::new();
        for path in entries(dir)? {
            let file = name(&path);
            if file.starts_with('.') || file.ends_with(".resources") {
                continue;
            }
            let item = if directory(&path) {
                self.folders += 1;
                self.folder(&path, depth + 1)?
            } else if let Some(stem) = request_stem(file).filter(|_| path.is_file()) {
                let row = self.yaml(&path)?;
                if row["$kind"] != "http-request" {
                    continue;
                }
                self.requests += 1;
                if self.selected {
                    self.request(&row, stem)
                } else {
                    Value::Null
                }
            } else {
                continue;
            };
            if self.selected {
                if self.folders + self.requests >= 10000 {
                    return Err("单次导入最多 10,000 项".into());
                }
                items.push(item);
            }
        }
        node["item"] = Value::Array(items);
        Ok(node)
    }

    fn request(&mut self, row: &Value, stem: &str) -> Value {
        let opts = self.options(row);
        let mut req = json!({
            "method":row["method"].as_str().unwrap_or("GET"),
            "url":{"raw":row["url"].as_str().unwrap_or(""), "query":pairs(&row["queryParams"]), "variable":pairs(&row["pathVariables"])},
            "header":pairs(&row["headers"]), "description":row["description"], "auth":opts["auth"],
        });
        let body = &row["body"];
        let content = &body["content"];
        match body["type"].as_str() {
            Some("json" | "xml" | "html" | "text" | "javascript") => {
                req["body"] = json!({"mode":"raw", "raw":content, "options":{"raw":{"language":body["type"]}}})
            }
            Some(kind @ ("formdata" | "urlencoded" | "file" | "graphql")) => {
                req["body"] = json!({"mode":kind, (kind): if matches!(kind, "formdata" | "urlencoded") { pairs(content) } else { content.clone() }})
            }
            _ => {}
        }
        json!({"name":row["name"].as_str().unwrap_or(stem), "request":req, "event":opts.get("event").cloned().unwrap_or(json!([]))})
    }
}

// Native Git accepts compact YAML mappings as well as arrays (e.g. headers: { Accept: '*/*' }).
fn pairs(v: &Value) -> Value {
    match v {
        Value::Array(_) => v.clone(),
        Value::Object(map) => Value::Array(
            map.iter()
                .map(|(key, value)| json!({"key":key,"value":value}))
                .collect(),
        ),
        _ => json!([]),
    }
}

pub(super) fn read(
    dir: &Path,
    selected: Option<&Selection>,
) -> Result<Option<Vec<LocalCollection>>, String> {
    if !directory(dir) {
        return Ok(None);
    }
    let postman = dir.join("postman");
    let parent = if directory(&postman) && directory(&postman.join("collections")) {
        Some(postman.join("collections"))
    } else if name(dir).eq_ignore_ascii_case("postman") && directory(&dir.join("collections")) {
        Some(dir.join("collections"))
    } else if name(dir).eq_ignore_ascii_case("collections")
        && dir
            .parent()
            .is_some_and(|p| name(p).eq_ignore_ascii_case("postman"))
    {
        Some(dir.to_owned())
    } else {
        None
    };
    let roots: Vec<PathBuf> = if let Some(parent) = parent {
        entries(&parent)?
            .into_iter()
            .filter(|p| directory(p) && !name(p).starts_with('.'))
            .collect()
    } else if metadata(dir).is_some()
        || dir
            .parent()
            .is_some_and(|p| name(p).eq_ignore_ascii_case("collections"))
        || entries(dir)?
            .iter()
            .any(|p| request_stem(name(p)).is_some())
    {
        vec![dir.to_owned()]
    } else {
        return Ok(None);
    };
    let mut groups = Vec::new();
    for root in roots {
        let id = source_key(&root)?;
        if selected.is_some_and(|s| s.source != SOURCE || s.id != id) {
            continue;
        }
        let mut r = Reader {
            selected: selected.is_some(),
            requests: 0,
            folders: 0,
            bytes: 0,
            warnings: BTreeSet::new(),
        };
        let mut tree = r.folder(&root, 0)?;
        let title = tree["name"].as_str().unwrap_or(name(&root)).to_owned();
        tree.as_object_mut().unwrap().remove("name");
        tree["info"] = json!({"name":title});
        groups.push(LocalCollection {
            id,
            source: SOURCE.into(),
            name: title,
            workspace: None,
            folders: r.folders,
            requests: r.requests,
            definition: r.selected.then_some(tree),
            warnings: r.warnings.into_iter().collect(),
        });
    }
    if selected.is_some() && groups.is_empty() {
        return Err("来源集合已变化，请重新读取目录。".into());
    }
    Ok(Some(groups))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_git_keeps_folder_paths_empty_folders_and_only_http_requests() {
        let repo = tempfile::tempdir().unwrap();
        let root = repo.path().join("postman/collections/sample");
        fs::create_dir_all(root.join(".resources")).unwrap();
        fs::create_dir_all(root.join("roles/deploy")).unwrap();
        fs::create_dir_all(root.join("empty")).unwrap();
        fs::create_dir_all(root.join("sample.resources/examples")).unwrap();
        fs::write(
            root.join(".resources/definition.yaml"),
            "$kind: collection\nname: 接口示例\nvariables:\n  base: https://example.test",
        )
        .unwrap();
        fs::write(root.join("roles/deploy/one.request.yml"),
            "$kind: http-request\nmethod: POST\nurl: '{{base}}/roles'\nheaders:\n  Accept: application/json\nbody:\n  type: json\n  content: '{\"role\":1}'").unwrap();
        fs::write(
            root.join("socket.request.yaml"),
            "$kind: websocket-request\nname: socket",
        )
        .unwrap();
        fs::write(
            root.join("sample.resources/examples/ignore.request.yaml"),
            "ignored",
        )
        .unwrap();
        let preview = read(repo.path(), None).unwrap().unwrap().pop().unwrap();
        assert_eq!((preview.folders, preview.requests), (3, 1));
        assert!(preview.definition.is_none());
        let selection = Selection {
            source: preview.source,
            id: preview.id,
        };
        let result = read(&root, Some(&selection))
            .unwrap()
            .unwrap()
            .pop()
            .unwrap()
            .definition
            .unwrap();
        assert_eq!(result["info"]["name"], "接口示例");
        assert_eq!(result["variable"][0]["key"], "base");
        assert_eq!(result["item"][0], json!({"name":"empty","item":[]}));
        let nested = &result["item"][1]["item"][0]["item"][0];
        assert_eq!(nested["name"], "one");
        assert_eq!(nested["request"]["header"][0]["value"], "application/json");
        assert_eq!(nested["request"]["body"]["raw"], r#"{"role":1}"#);
        fs::write(root.join("roles/deploy/one.request.yml"), "invalid: [").unwrap();
        assert!(read(&root, Some(&selection)).is_err());
    }
}
