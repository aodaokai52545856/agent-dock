use super::{copy_origin, inventory, run_reader, Provider, ORIGIN};
use crate::posttool::history::read_all;

// Seed a real LevelDB-backed IndexedDB in a disposable browser profile.
// Separate committed transactions ensure the reader has to honor a deletion.
const SEED: &str = r#"
const database = await new Promise((resolve, reject) => {
  const request = indexedDB.open("postman-app", 1);
  request.onupgradeneeded = () => {
    for (const name of ["history", "history_responses", "workspace", "collection_requests"]) {
      request.result.createObjectStore(name, {keyPath: "id"});
    }
  };
  request.onsuccess = () => resolve(request.result);
  request.onerror = () => reject(Error("seed database"));
});
function commit(stores, change) {
  return new Promise((resolve, reject) => {
    const tx = database.transaction(stores, "readwrite", {durability: "strict"});
    tx.oncomplete = resolve;
    tx.onabort = tx.onerror = () => reject(Error("seed transaction"));
    change(tx);
  });
}
const sent = {
  id: "first", workspace: "one", method: "POST", name: "Send",
  url: "https://example.test/mock", createdAt: "2024-01-01T00:00:00Z",
  headerData: [{key: "Content-Type", value: "application/json"}], dataMode: "raw", data: "{}"
};
await commit([...database.objectStoreNames], tx => {
  const history = tx.objectStore("history");
  history.put(sent);
  history.put({...sent, id: "again", createdAt: "2024-01-01T00:00:01Z"});
  history.put({...sent, id: "other", workspace: "two"});
  history.put({...sent, id: "deleted"});
  tx.objectStore("workspace").put({id: "one", name: "First workspace"});
  tx.objectStore("workspace").put({id: "two", name: "Other workspace"});
  tx.objectStore("history_responses").put({
    id: "response", history: "first", responseCode: {code: 201}, responseTime: 7, text: "response body"
  });
  tx.objectStore("collection_requests").put({...sent, id: "never-sent"});
});
await commit(["history"], tx => tx.objectStore("history").delete("deleted"));
database.close();
"#;

#[test]
#[ignore = "requires a locally installed Chrome, Edge, or Chromium"]
fn reads_saved_collection_trees_from_real_indexeddb() {
    use crate::posttool::history::collections;
    use serde_json::json;
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path().join("fixture");
    let seed = r#"
      async function seed(name, stores) {
        const open = indexedDB.open(name, 1);
        open.onupgradeneeded = () => Object.keys(stores).forEach(s => open.result.createObjectStore(s, {keyPath: "id"}));
        const db = await new Promise((ok, err) => { open.onsuccess = () => ok(open.result); open.onerror = err; });
        await new Promise((ok, err) => {
          const tx = db.transaction(Object.keys(stores), "readwrite", {durability: "strict"});
          tx.oncomplete = ok; tx.onabort = err;
          for (const [s, rows] of Object.entries(stores)) rows.forEach(row => tx.objectStore(s).put(row));
        });
        db.close();
      }
      await seed("AppDatabase", {
        HttpFolders: [
          {id: 1, type: "root", projectId: 7, parentId: 0},
          {id: 7, type: "http", projectId: 7, parentId: 1, name: "Parent"},
          {id: 8, type: "http", projectId: 7, parentId: 7, name: "Child"},
          {id: 9, type: "http", projectId: 7, parentId: 7, name: "Empty"}],
        ApiDetail: [{id: 7, type: "http", projectId: 7, folderId: 8, name: "Saved", method: "post", path: "/roles",
          requestBody: {type: "application/json", examples: [{value: '{"role":1}'}]}},
          {id: 8, type: "http", projectId: 99, folderId: 0, name: "Other", method: "get", path: "/other"}],
        RequestHistory: [{id: "only-history", projectId: 7, name: "Send"}]
      });
      await seed("postman-app", {
        collections: [{id: "c", name: "Desktop"}, {id: "other", name: "Other"}],
        folders: [{id: "parent", collection: "c", name: "Parent"}, {id: "child", collection: "c", folder: "parent", name: "Child"},
          {id: "empty", collection: "c", folder: "parent", name: "Empty"}],
        requests: [{id: "r", collection: "c", folder: "child", name: "Saved", method: "POST", url: "https://example.test/roles",
          dataMode: "raw", data: '{"role":1}', dataOptions: {raw: {language: "json"}}}],
        history: [{id: "send", collection: "c", name: "Send"}]
      });
    "#;
    let script = format!("{seed}\n{}", include_str!("read_collections.js"));
    run_reader(
        temp.path(),
        &profile,
        Provider::Apifox,
        false,
        None,
        &script,
        &mut |_| Ok(()),
    )
    .unwrap();
    let origin = profile.join("Default/IndexedDB").join(ORIGIN);
    let root = temp.path().join("client");
    let copy = root.join("Partitions/account/IndexedDB");
    copy_origin(&origin, &copy).unwrap();
    std::fs::write(
        profile.join("Default/data-storage-project.json"),
        r#"{"7":{"name":"Desktop"}}"#,
    )
    .unwrap();
    for (provider, path, id, db) in [
        (Provider::Apifox, &origin, "7", origin.clone()),
        (Provider::Postman, &root, "c", copy.join(ORIGIN)),
    ] {
        let before = inventory(&db).unwrap();
        let groups = json!(collections::read(provider, Some(path), None).unwrap());
        let group = groups
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["id"] == id)
            .unwrap();
        assert_eq!(group["folders"], 3);
        assert_eq!(group["requests"], 1);
        assert_eq!(group["name"], "Desktop");
        assert!(group.get("definition").is_none());
        let selection = serde_json::from_value(group.clone()).unwrap();
        let imported = json!(collections::read(provider, Some(path), Some(&selection)).unwrap());
        let collection = &imported[0]["definition"];
        assert_eq!(collection["info"]["name"], "Desktop");
        assert_eq!(collection["item"][0]["name"], "Parent");
        let folders = collection["item"][0]["item"].as_array().unwrap();
        let folder = |name: &str| folders.iter().find(|f| f["name"] == name).unwrap();
        assert_eq!(folder("Empty")["item"], json!([]));
        let request = &folder("Child")["item"][0];
        assert_eq!(request["name"], "Saved");
        assert_eq!(request["request"]["method"], "POST");
        assert_eq!(request["request"]["body"]["raw"], r#"{"role":1}"#);
        assert_eq!(inventory(&db).unwrap(), before);
    }
}

#[test]
#[ignore = "requires a locally installed Chrome, Edge, or Chromium"]
fn imports_postman_from_real_indexeddb() {
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path().join("fixture-profile");
    let script = format!("{SEED}\n{}", include_str!("read_history.js"));
    let mut written = 0;
    run_reader(
        temp.path(),
        &profile,
        Provider::Postman,
        true,
        None,
        &script,
        &mut |page| {
            if page.store == "history" {
                written += page.rows.len();
            }
            if page.store == "history_responses" {
                assert!(page.rows.iter().all(|r| r.get("text").is_none()));
            }
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(written, 3);

    // The shell profile contains its own origin DB, whereas history lives in
    // one of the app's persistent partitions. Both sources must stay untouched.
    let shell = temp.path().join("shell-profile");
    let create_shell = r#"
        await new Promise((resolve, reject) => {
          const r = indexedDB.open("shell-state", 1);
          r.onupgradeneeded = () => r.result.createObjectStore("preferences");
          r.onsuccess = () => { r.result.close(); resolve(); };
          r.onerror = reject;
        });
    "#;
    let script = format!("{create_shell}\n{}", include_str!("read_history.js"));
    run_reader(
        temp.path(),
        &shell,
        Provider::Postman,
        false,
        None,
        &script,
        &mut |_| Ok(()),
    )
    .unwrap();
    let desktop = shell.join("Default");
    let active = desktop.join("Partitions/active/IndexedDB");
    copy_origin(&profile.join("Default/IndexedDB").join(ORIGIN), &active).unwrap();
    let shell_db = desktop.join("IndexedDB").join(ORIGIN);
    let shell_before = inventory(&shell_db).unwrap();
    let source = active.join(ORIGIN);
    let before = inventory(&source).unwrap();
    let batch = read_all(Provider::Postman, Some(&desktop), true).unwrap();
    assert_eq!((batch.rows.len(), batch.skipped), (3, 0));
    let find = |id| batch.rows.iter().find(|row| row.id == id).unwrap();
    let first = find("first");
    let again = find("again");
    assert_eq!(first.group, "one");
    assert_eq!(first.group_name, "First workspace");
    assert_eq!((first.status, first.elapsed_ms), (Some(201), Some(7)));
    assert_eq!(first.body_mode, "json");
    assert_eq!(first.body, "{}");
    assert_eq!(first.sent_at, 1704067200000);
    assert_eq!(again.url, first.url);
    assert_eq!(again.sent_at - first.sent_at, 1000);
    assert_eq!(find("other").group, "two");
    assert_eq!(inventory(&source).unwrap(), before);
    assert_eq!(inventory(&shell_db).unwrap(), shell_before);
}

#[test]
#[ignore = "uses a local Chromium browser and a temporary large IndexedDB"]
fn imports_large_apifox_history_across_cursor_and_transport_pages() {
    use crate::posttool::history::{import, preview};
    use crate::posttool::history_store;
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path().join("profile");
    let seed = r#"
      const db = await new Promise((resolve, reject) => {
        const open = indexedDB.open("AppDatabase", 1);
        open.onupgradeneeded = () => open.result.createObjectStore("RequestHistory", {keyPath: "id"});
        open.onsuccess = () => resolve(open.result);
        open.onerror = reject;
      });
      await new Promise((resolve, reject) => {
        const tx = db.transaction("RequestHistory", "readwrite", {durability: "strict"});
        tx.oncomplete = resolve;
        tx.onabort = reject;
        const store = tx.objectStore("RequestHistory");
        for (let id = 0; id <= 20001; id++) {
          const raw = id < 36 ? "x".repeat((id === 0 ? 3 : 1) * 1024 * 1024) + id : undefined;
          store.put({id, type: "HTTP", name: "Fixture " + id, projectId: id === 20001 ? 9 : 7,
            runningAt: 1700000000000 + id, method: "POST", url: "https://example.test/history",
            result: {request: {body: raw === undefined ? null : {mode: "raw", raw}}}});
        }
      });
      db.close();
    "#;
    let script = format!("{seed}\n{}", include_str!("read_history.js"));
    run_reader(
        temp.path(),
        &profile,
        Provider::Apifox,
        false,
        Some("9"),
        &script,
        &mut |_| Ok(()),
    )
    .unwrap();
    let source = profile.join("Default/IndexedDB").join(ORIGIN);
    let counts = preview(Provider::Apifox, Some(&source)).unwrap();
    assert_eq!(counts.groups.len(), 2);
    assert_eq!(
        counts.groups.iter().find(|g| g.id == "7").unwrap().count,
        20_001
    );
    assert_eq!(counts.groups.iter().find(|g| g.id == "9").unwrap().count, 1);
    let target = temp.path().join("posttool");
    let store = history_store::Project::default_project(&target);
    let report = import(store, Provider::Apifox, Some(&source), "7", true).unwrap();
    assert_eq!(
        (report.imported, report.skipped, report.duplicates),
        (20_001, 0, 0)
    );
    let db = history_store::database(&target).unwrap();
    for index in 0..36 {
        let id: String = db
            .query_row(
                "SELECT id FROM documents WHERE name=?1",
                [format!("Fixture {index}")],
                |r| r.get(0),
            )
            .unwrap();
        let saved = store.get(&id).unwrap();
        let raw = saved["request"]["body"].as_str().unwrap();
        let bytes = (if index == 0 { 3 } else { 1 }) * 1024 * 1024;
        assert_eq!(raw.len(), bytes + index.to_string().len());
        assert!(raw.as_bytes()[..bytes].iter().all(|&b| b == b'x'));
        assert_eq!(&raw[bytes..], index.to_string());
    }
}
