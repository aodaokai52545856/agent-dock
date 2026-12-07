// Runs against a private copy of the IndexedDB profile. Return only the fields
// used by the importer; history_responses can contain very large response bodies.
function postmanGroup(workspace) {
  const id = workspace?.id ?? workspace;
  if (typeof id === "string" && id && new TextEncoder().encode(id).length <= 512) return id;
  if (typeof id === "number" && Number.isFinite(id)) return String(id);
  return "local";
}

function projectPostman(store, record, includeBody) {
  const scalar = value =>
    typeof value === "string" || (typeof value === "number" && Number.isFinite(value))
      ? value : undefined;
  const ref = value => scalar(value) ?? scalar(value?.id);
  const time = value => value instanceof Date ? value.getTime() : scalar(value);
  const status = value => scalar(value?.code) ?? scalar(value);
  const pairs = values => {
    if (!Array.isArray(values)) return undefined;
    // One extra entry lets the importer reject an oversized list without silently truncating it.
    return values.slice(0, 513).map(p => ({
      key: scalar(p?.key), value: scalar(p?.value),
      enabled: p?.enabled !== false && p?.disabled !== true,
      type: p?.type === "file" ? "file" : undefined
    }));
  };
  if (!record || typeof record !== "object") return null;
  if (store === "workspace") return { id: ref(record.id), name: scalar(record.name) };
  if (store === "history_responses") {
    return {
      history: ref(record.history),
      responseCode: status(record.responseCode) ?? status(record.code),
      responseTime: scalar(record.responseTime) ?? scalar(record.time)
    };
  }
  if (store !== "history" && store !== "requests") return null;
  const req = record.request && typeof record.request === "object" ? record.request : record;
  const result = {
    id: ref(record.id),
    workspace: postmanGroup(record.workspace),
    name: scalar(record.name) ?? scalar(req.name),
    createdAt: time(record.createdAt),
    timestamp: time(record.timestamp),
    method: scalar(req.method),
    url: scalar(req.url) ?? scalar(req.url?.raw),
    headerData: pairs(req.headerData) ?? pairs(req.header) ?? pairs(req.headers),
    headers: typeof req.headers === "string" ? req.headers : undefined,
    queryParams: pairs(req.queryParams) ?? pairs(req.url?.query),
    responseCode: status(record.responseCode) ?? status(record.response?.responseCode) ?? status(record.response?.code),
    responseTime: scalar(record.responseTime) ?? scalar(record.response?.responseTime)
  };
  if (includeBody) {
    const body = req.body;
    result.dataMode = scalar(req.dataMode) ?? scalar(body?.mode);
    result.rawModeData = scalar(req.rawModeData) ?? scalar(body?.raw);
    result.rawModeDataType = scalar(req.rawModeDataType) ?? scalar(body?.options?.raw?.language);
    result.data = scalar(req.data) ?? pairs(req.data) ?? pairs(body?.urlencoded) ?? pairs(body?.formdata);
  }
  return result;
}
