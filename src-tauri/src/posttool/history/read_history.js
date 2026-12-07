// Executed only in a temporary, offline file-origin profile.
async function readHistory(config) {
  const names = new Set((await indexedDB.databases()).map(db => db.name));
  const legacy = config.provider === "Postman" && !names.has("postman-app") && names.has("postman");
  const database = config.provider === "Apifox" ? "AppDatabase" : legacy ? "postman" : "postman-app";
  const primary = config.provider === "Apifox" ? "RequestHistory" : legacy ? "requests" : "history";
  const result = config.provider === "Postman" ? {history: [], skipped: 0} : {skipped: 0};
  if (!names.has(database)) {
    if (config.provider === "Apifox") throw Error("format");
    return result;
  }
  const db = await new Promise((resolve, reject) => {
    const request = indexedDB.open(database);
    request.onupgradeneeded = () => request.transaction.abort();
    request.onsuccess = () => resolve(request.result);
    request.onerror = () => reject(Error("read"));
  });
  let bytes = 0;
  try {
    if (!db.objectStoreNames.contains(primary)) {
      if (config.provider === "Postman") return result;
      throw Error("format");
    }
    const stores = config.provider === "Apifox" ? [primary] : [primary, "history_responses", "workspace"];
    for (const store of stores.filter(name => db.objectStoreNames.contains(name))) {
      const rows = [];
      await new Promise((resolve, reject) => {
        const tx = db.transaction(store, "readonly");
        const cursor = tx.objectStore(store).openCursor();
        tx.oncomplete = resolve;
        tx.onabort = () => reject(Error("read"));
        tx.onerror = () => reject(Error("read"));
        let visited = 0;
        cursor.onsuccess = () => {
          const current = cursor.result;
          if (!current) return;
          if (++visited > 20000) { reject(Error("size")); tx.abort(); return; }
          try {
            const row = config.provider === "Apifox"
              ? projectApifox(store, current.value, config.includeBody)
              : projectPostman(store, current.value, config.includeBody);
            if (row) {
              const size = new TextEncoder().encode(JSON.stringify(row)).length;
              if (size > 2 * 1024 * 1024) {
                if (store === primary) result.skipped++;
              } else {
                bytes += size;
                if (bytes > 32 * 1024 * 1024) { reject(Error("size")); tx.abort(); return; }
                rows.push(row);
              }
            } else if (store === primary) result.skipped++;
          } catch {
            if (store === primary) result.skipped++;
          }
          current.continue();
        };
      });
      result[legacy && store === "requests" ? "history" : store] = rows;
    }
  } finally { db.close(); }
  return result;
}

async function publishHistory(config) {
  // Only ciphertext is sent over the captured Chromium diagnostic pipe.
  const key = await crypto.subtle.importKey("raw", Uint8Array.from(atob(config.key), c => c.charCodeAt(0)),
    "AES-GCM", false, ["encrypt"]);
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const data = new TextEncoder().encode(JSON.stringify(await readHistory(config)));
  const encrypted = new Uint8Array(await crypto.subtle.encrypt({name:"AES-GCM", iv}, key, data));
  const base64 = value => btoa(String.fromCharCode(...value));
  let index = 0;
  for (let i = 0; i < encrypted.length; i += 2048) {
    console.info(config.marker + "data:" + index++ + ":" + base64(encrypted.subarray(i, i+2048)));
  }
  console.info(config.marker + "end:" + index + ":" + base64(iv));
}
