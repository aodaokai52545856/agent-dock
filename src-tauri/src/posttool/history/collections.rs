//! Read saved HTTP definitions from the same private desktop snapshots as the history importer.
use super::{apifox, chromium, postman, Provider};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use std::path::Path;

mod native_git;

fn source_key(path: &Path) -> Result<String, String> {
    let absolute = path.canonicalize().map_err(crate::posttool::err)?;
    Ok(format!("{:x}", Sha256::digest(absolute.as_os_str().as_encoded_bytes())))
}

#[derive(Deserialize)]
pub struct Selection {
    source: String,
    id: String,
}

#[derive(Deserialize, Serialize)]
pub struct LocalCollection {
    #[serde(default)]
    source: String,
    id: String,
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    workspace: Option<String>,
    folders: usize,
    requests: usize,
    #[serde(skip_serializing_if = "Option::is_none")]
    definition: Option<Value>,
    #[serde(default)]
    warnings: Vec<String>,
}

pub(super) fn read(
    provider: Provider,
    path: Option<&Path>,
    selected: Option<&Selection>,
) -> Result<Vec<LocalCollection>, String> {
    if let (Provider::Postman, Some(dir)) = (provider, path) {
        if let Some(collections) = native_git::read(dir, selected)? {
            return Ok(collections);
        }
    }
    let databases = match provider {
        Provider::Apifox => vec![apifox::database(path)?],
        Provider::Postman => postman::databases(path)?.into_iter().collect(),
    };
    if databases.is_empty() {
        return Err(
            "没有找到可读取的 Postman 集合库。可选择 Native Git 工作区目录，或从文件导入 Collection。".into(),
        );
    }
    let mut groups = Vec::new();
    for db in databases {
        // A collection ID can also exist in a different desktop account or legacy DB.
        let origin = source_key(&db)?;
        let group = match selected {
            None => None,
            Some(s) => match s.source.split_once('/') {
                Some((prefix, database)) if prefix == origin => {
                    Some(json!({ "database": database, "id": s.id }).to_string())
                }
                _ => continue,
            },
        };
        let projects = match provider {
            Provider::Apifox => apifox::project_names(&db).unwrap_or_default(),
            Provider::Postman => Default::default(),
        };
        chromium::read_snapshot(
            &db,
            provider,
            false,
            group.as_deref(),
            include_str!("read_collections.js"),
            &mut |page| {
                for row in page.rows {
                    let mut entry: LocalCollection =
                        serde_json::from_value(row).map_err(|_| "无法识别本机集合的目录结构。")?;
                    entry.source = format!("{origin}/{}", page.store);
                    if let Some(project) = projects.get(&entry.id).filter(|p| !p.name.is_empty()) {
                        entry.name.clone_from(&project.name);
                        if let Some(def) = &mut entry.definition {
                            def["info"]["name"] = json!(project.name);
                        }
                    }
                    groups.push(entry);
                }
                Ok(())
            },
        )?;
    }
    if selected.is_some() && groups.len() != 1 {
        return Err("来源集合已变化，请重新读取目录后再导入。".into());
    }
    groups.sort_by(|a, b| {
        a.name
            .cmp(&b.name)
            .then(a.id.cmp(&b.id))
            .then(a.source.cmp(&b.source))
    });
    Ok(groups)
}

#[tauri::command]
pub async fn posttool_local_collections(
    provider: Provider,
    path: Option<String>,
    selected: Option<Selection>,
) -> Result<Vec<LocalCollection>, String> {
    tauri::async_runtime::spawn_blocking(move || {
        read(provider, path.as_deref().map(Path::new), selected.as_ref())
    })
    .await
    .map_err(crate::posttool::err)?
}
