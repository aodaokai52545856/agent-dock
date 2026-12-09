// Transfer only projected data from the private snapshot to the desktop process.
async function publishPages(config, read) {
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
  await read(config, publish);
  await publish(null);
}
