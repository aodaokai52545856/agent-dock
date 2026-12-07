// Runs in the isolated Chromium snapshot reader. Only the projected request leaves it.
function apifoxSnapshot(value) {
  if (typeof value === "string") {
    try { value = JSON.parse(value); } catch { return null; }
  }
  return value && typeof value === "object" && !Array.isArray(value) ? value : null;
}

function apifoxPairs(items, kind) {
  if (!Array.isArray(items)) return [];
  const pairs = [];
  function decode(text) {
    try { return decodeURIComponent(text.replace(/\+/g, " ")); } catch { return text; }
  }
  for (const item of items) {
    if (!item || typeof item.key !== "string" || !item.key) continue;
    if (kind === "header" && /^(?:host|content-length|transfer-encoding|connection)$/i.test(item.key)) continue;
    if (kind === "form" && (item.type === "file" || item.src != null)) continue;
    let key = item.key;
    let value = typeof item.value === "string" || typeof item.value === "number" ||
      typeof item.value === "boolean" ? String(item.value) : "";
    // Apifox stores the wire encoding in its structured URL. PostTool encodes params on send.
    if (kind === "encodedQuery") {
      key = decode(key);
      value = decode(value);
    }
    if (/auth|cookie|token|secret|password|passwd|credential|signature|key/i.test(key)) value = "[redacted]";
    pairs.push({ key, value, enabled: item.disabled !== true && item.enable !== false });
  }
  return pairs;
}

function apifoxTarget(sentUrl, historyUrl) {
  let raw = sentUrl;
  const structured = sentUrl && typeof sentUrl === "object" ? sentUrl : null;
  if (structured) {
    raw = structured.raw;
    if (!raw && typeof structured.protocol === "string") {
      let host = Array.isArray(structured.host) ? structured.host.join(".") : structured.host;
      if (typeof host === "string" && host) {
        if (host.includes(":") && !host.startsWith("[")) host = "[" + host + "]";
        const path = Array.isArray(structured.path) ? structured.path.join("/") :
          String(structured.path || "").replace(/^\//, "");
        raw = structured.protocol.replace(/:$/, "") + "://" + host +
          (structured.port ? ":" + structured.port : "") + "/" + path;
      }
    }
  }
  for (const source of [raw, historyUrl]) {
    if (typeof source !== "string" || source.length > 65536) continue;
    let target;
    try { target = new URL(source); } catch { continue; }
    if (!["http:", "https:"].includes(target.protocol)) continue;
    const params = source === raw && Array.isArray(structured?.query)
      ? apifoxPairs(structured.query, "encodedQuery")
      : apifoxPairs(Array.from(target.searchParams, ([key, value]) => ({ key, value })), "query");
    target.search = "";
    target.hash = "";
    target.username = "";
    target.password = "";
    return { url: target.href, params };
  }
  return null;
}

function apifoxBody(body, headers) {
  if (body?.mode === "raw" && typeof body.raw === "string") {
    const type = headers.find(p => p.enabled && p.key.toLowerCase() === "content-type")?.value || "";
    const bodyMode = /json/i.test(type) ? "json" : /html/i.test(type) ? "html" : /xml/i.test(type) ? "xml" : "text";
    return { bodyMode, body: body.raw, fields: [] };
  }
  if (body?.mode === "urlencoded" || body?.mode === "formdata") {
    const bodyMode = body.mode === "formdata" ? "multipart" : "urlencoded";
    return { bodyMode, body: "", fields: apifoxPairs(body[body.mode], "form") };
  }
  return { bodyMode: "none", body: "", fields: [] };
}

function apifoxTime(input) {
  if (input instanceof Date) return input.getTime();
  if (typeof input === "number" || (typeof input === "string" && /^\d+$/.test(input))) {
    const n = Number(input);
    return n < 1e11 ? n * 1000 : n;
  }
  return typeof input === "string" ? Date.parse(input) : NaN;
}

function apifoxGroup(record) {
  return typeof record?.projectId === "string" || Number.isSafeInteger(record?.projectId)
    ? String(record.projectId) : "";
}

function projectApifox(store, record, includeBody) {
  if (store !== "RequestHistory" || record?.type !== "HTTP") return null;
  if (typeof record.id !== "string" && !Number.isSafeInteger(record.id)) return null;
  const id = String(record.id).trim();
  const sentAt = apifoxTime(record.runningAt ?? record.createdAt);
  if (!id || !Number.isSafeInteger(sentAt) || sentAt <= 0) return null;
  const result = apifoxSnapshot(record.result);
  if (!result) return null;
  const request = result.request || {};
  const sourceMethod = request.method || record.method;
  if (typeof sourceMethod !== "string") return null;
  const method = sourceMethod.toUpperCase();
  if (!/^[A-Z][A-Z0-9!#$%&'*+.^_`|~-]{0,31}$/.test(method)) return null;
  const target = apifoxTarget(request.url, record.url);
  if (!target) return null;
  let headers = apifoxPairs(request.header, "header");
  const body = apifoxBody(includeBody ? request.body : null, headers);
  if (body.bodyMode === "multipart") headers = headers.filter(p => p.key.toLowerCase() !== "content-type");
  const code = result.response?.code;
  const time = result.response?.responseTime;
  const name = typeof record.name === "string" && !/https?:\/\//i.test(record.name)
    ? record.name : target.url;
  return {
    id,
    group: apifoxGroup(record),
    name, method, ...target, headers, ...body, sentAt,
    status: Number.isInteger(code) && code >= 100 && code <= 599 ? code : null,
    elapsedMs: Number.isFinite(time) && time >= 0 && Number.isSafeInteger(Math.round(time)) ? Math.round(time) : null,
  };
}
