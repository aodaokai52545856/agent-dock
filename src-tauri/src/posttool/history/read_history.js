// Each cursor runs on the same private snapshot. Resume after the last visited
// key so encoding and sending a page can finish outside its IDB transaction.
function readPage(db, store, primary, after, config) {
  const rows = [];
  let skipped = 0, visited = 0, size = 0, next;
  const outputStore = store === "requests" ? "history" : store;
  return new Promise((resolve, reject) => {
    const tx = db.transaction(store, "readonly");
    tx.onabort = tx.onerror = () => reject(Error("read"));
    tx.oncomplete = () => resolve({ page: { store: outputStore, rows, skipped }, next });
    const range = after === undefined ? undefined : IDBKeyRange.lowerBound(after, true);
    const request = tx.objectStore(store).openCursor(range);
    request.onsuccess = () => {
      const cursor = request.result;
      if (!cursor) return;
      const value = cursor.value;
      const apifox = config.provider === "Apifox";
      if (store !== primary || config.group == null ||
          (apifox ? apifoxGroup(value) : postmanGroup(value?.workspace)) === config.group) {
        try {
          const row = apifox ? projectApifox(store, value, config.includeBody) : projectPostman(store, value, config.includeBody);
          if (row) {
            size += JSON.stringify(row).length;
            rows.push(row);
          } else if (store === primary) skipped++;
        } catch {
          if (store === primary) skipped++;
        }
      }
      // These thresholds end the page, never the import. A single large row
      // travels on its own page and is split into transport frames below.
      if (++visited >= 128 || size >= 256 * 1024) next = cursor.key;
      else cursor.continue();
    };
  });
}

async function readHistory(config, publish) {
  const names = new Set((await indexedDB.databases()).map(db => db.name));
  const legacy = config.provider === "Postman" && !names.has("postman-app") && names.has("postman");
  const database = config.provider === "Apifox" ? "AppDatabase" : legacy ? "postman" : "postman-app";
  const primary = config.provider === "Apifox" ? "RequestHistory" : legacy ? "requests" : "history";
  if (!names.has(database)) {
    if (config.provider === "Apifox") throw Error("format");
    return;
  }
  const db = await new Promise((resolve, reject) => {
    const request = indexedDB.open(database);
    request.onupgradeneeded = () => request.transaction.abort();
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(Error("read"));
  });
  try {
    if (!db.objectStoreNames.contains(primary)) {
      if (config.provider === "Apifox") throw Error("format");
      return;
    }
    // Postman request pages can be resolved as they arrive once their workspace
    // names and response summaries are available.
    const stores = config.provider === "Apifox" ? [primary] : ["workspace", "history_responses", primary];
    for (const store of stores.filter(name => db.objectStoreNames.contains(name))) {
      let after;
      do {
        const { page, next } = await readPage(db, store, primary, after, config);
        await publish(page);
        after = next;
      } while (after !== undefined);
    }
  } finally { db.close(); }
}

async function publishHistory(config) {
  const key = await crypto.subtle.importKey("raw", Uint8Array.from(atob(config.key), c => c.charCodeAt(0)),
    "AES-GCM", false, ["encrypt"]);
  const base64 = value => btoa(String.fromCharCode(...value));
  let index = 0;
  async function publish(page) {
    const iv = crypto.getRandomValues(new Uint8Array(12));
    const data = new TextEncoder().encode(JSON.stringify(page));
    const encrypted = new Uint8Array(await crypto.subtle.encrypt({ name: "AES-GCM", iv }, key, data));
    for (let i = 0; i < encrypted.length; i += 2048) {
      console.info(config.marker + "data:" + index++ + ":" + base64(encrypted.subarray(i, i + 2048)));
    }
    console.info(config.marker + (page === null ? "end:" : "page:") + index++ + ":" + base64(iv));
  }
  await readHistory(config, publish);
  await publish(null);
}
