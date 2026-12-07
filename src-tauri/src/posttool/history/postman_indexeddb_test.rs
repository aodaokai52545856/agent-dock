use super::{copy_origin, inventory, run_reader, Provider, ORIGIN};
use crate::posttool::history::postman;

// Seed a real LevelDB-backed IndexedDB in an empty disposable browser profile.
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
fn imports_postman_from_real_indexeddb() {
    let temp = tempfile::tempdir().unwrap();
    let profile = temp.path().join("fixture-profile");
    let script = format!("{SEED}\n{}", include_str!("read_history.js"));
    let written = run_reader(temp.path(), &profile, Provider::Postman, true, &script).unwrap();
    assert_eq!(written["history"].as_array().unwrap().len(), 3);
    assert!(written["history_responses"][0].get("text").is_none());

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
    run_reader(temp.path(), &shell, Provider::Postman, false, &script).unwrap();
    let desktop = shell.join("Default");
    let active = desktop.join("Partitions/active/IndexedDB");
    copy_origin(&profile.join("Default/IndexedDB").join(ORIGIN), &active).unwrap();
    let shell_db = desktop.join("IndexedDB").join(ORIGIN);
    let shell_before = inventory(&shell_db).unwrap();
    let source = active.join(ORIGIN);
    let before = inventory(&source).unwrap();
    let batch = postman::read(Some(&desktop), true).unwrap();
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
