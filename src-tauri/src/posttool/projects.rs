use super::{err, root, storage};
use rusqlite::{params, Connection, OpenFlags};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::AppHandle;
use uuid::Uuid;

pub(super) const DEFAULT_ID: &str = "default";

#[derive(Debug, PartialEq, Serialize)]
pub struct PostToolProject {
    pub(super) id: String,
    name: String,
}

fn catalog(base: &Path) -> Result<Connection, String> {
    // Keep the catalog in the original database. Existing documents and their
    // encryption key stay at their original location as the default project.
    let db = storage::connect(base)?;
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS projects(
            id TEXT PRIMARY KEY, name TEXT NOT NULL COLLATE NOCASE UNIQUE
        );
        INSERT OR IGNORE INTO projects(id,name) VALUES('default','默认项目');",
    )
    .map_err(err)?;
    Ok(db)
}

pub(super) fn list(base: &Path) -> Result<Vec<PostToolProject>, String> {
    let db = catalog(base)?;
    let mut stmt = db
        .prepare("SELECT id,name FROM projects ORDER BY id<>?1, name, id")
        .map_err(err)?;
    let rows = stmt
        .query_map([DEFAULT_ID], |row| {
            Ok(PostToolProject {
                id: row.get(0)?,
                name: row.get(1)?,
            })
        })
        .map_err(err)?;
    rows.collect::<Result<_, _>>().map_err(err)
}

fn create(base: &Path, name: &str) -> Result<PostToolProject, String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 128 || name.chars().any(char::is_control) {
        return Err("请输入 1 到 128 个字符的项目名称".into());
    }
    let id = Uuid::new_v4().to_string();
    let added = catalog(base)?
        .execute(
            "INSERT INTO projects(id,name) VALUES(?1,?2) ON CONFLICT(name) DO NOTHING",
            params![id, name],
        )
        .map_err(err)?;
    if added == 0 {
        return Err("此项目名称已存在".into());
    }
    Ok(PostToolProject {
        id,
        name: name.to_owned(),
    })
}

pub(super) fn scope_id(project_id: Option<&str>) -> Result<String, String> {
    let id = project_id.unwrap_or(DEFAULT_ID);
    if id == DEFAULT_ID {
        return Ok(DEFAULT_ID.to_owned());
    }
    Uuid::parse_str(id)
        .map(|uuid| uuid.to_string())
        .map_err(|_| "项目 ID 无效".into())
}

pub(super) fn directory(base: &Path, project_id: Option<&str>) -> Result<PathBuf, String> {
    let id = scope_id(project_id)?;
    if id == DEFAULT_ID {
        return Ok(base.to_path_buf());
    }
    // A registered project already has a catalog. Looking up its directory
    // must not acquire a writer lock in the default project's database.
    let db =
        Connection::open_with_flags(base.join("posttool.db"), OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(err)?;
    let exists: bool = db
        .query_row(
            "SELECT EXISTS(SELECT 1 FROM projects WHERE id=?1)",
            [&id],
            |r| r.get(0),
        )
        .map_err(err)?;
    if !exists {
        return Err("项目不存在，请重新选择".into());
    }
    Ok(base.join("projects").join(id))
}

pub(super) fn project_dir(app: &AppHandle, project_id: Option<&str>) -> Result<PathBuf, String> {
    directory(&root(app)?, project_id)
}

#[tauri::command]
pub async fn posttool_project_list(app: AppHandle) -> Result<Vec<PostToolProject>, String> {
    let base = root(&app)?;
    tauri::async_runtime::spawn_blocking(move || list(&base))
        .await
        .map_err(err)?
}

#[tauri::command]
pub async fn posttool_project_create(
    app: AppHandle,
    name: String,
) -> Result<PostToolProject, String> {
    let base = root(&app)?;
    tauri::async_runtime::spawn_blocking(move || create(&base, &name))
        .await
        .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::posttool::storage::{import_documents, Document};

    #[test]
    fn default_opens_existing_data_and_projects_can_store_the_same_ids_independently() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path();
        let id = Uuid::new_v4().to_string();
        let mut request = Document {
            id: id.clone(),
            kind: "request".into(),
            parent: String::new(),
            name: "旧请求".into(),
            method: "GET".into(),
            url: String::new(),
            updated: 0,
            payload: serde_json::json!({}),
        };
        import_documents(base, vec![request.clone()]).unwrap();
        assert_eq!(list(base).unwrap()[0].id, DEFAULT_ID);
        let project = create(base, " 新项目 ").unwrap();
        assert_eq!(list(base).unwrap()[1], project);
        let old = directory(base, Some(DEFAULT_ID)).unwrap();
        assert_eq!(old, directory(base, None).unwrap());
        let new = directory(base, Some(&project.id)).unwrap();
        request.name = "新请求".into();
        import_documents(&new, vec![request]).unwrap();
        for (dir, name) in [(old, "旧请求"), (new, "新请求")] {
            let stored: String = storage::connect(&dir)
                .unwrap()
                .query_row("SELECT name FROM documents WHERE id=?1", [&id], |r| {
                    r.get(0)
                })
                .unwrap();
            assert_eq!(stored, name);
        }
        assert!(create(base, "新项目").is_err());
        assert!(directory(base, Some("../other")).is_err());
        assert!(directory(base, Some(&Uuid::new_v4().to_string())).is_err());
    }
}
