// Runs inside the read-only desktop snapshot. Folder and request IDs have separate namespaces.
const sourceId = value => {
  const id = value?.id ?? value;
  return typeof id === "string" || Number.isSafeInteger(id) ? String(id) : "";
};
const array = value => Array.isArray(value) ? value : [];
const textValue = value => typeof value === "string" ? value : JSON.stringify(value ?? "");
const removed = row => !row || row.deleted === true || row.isDeleted === true || !!row.deletedAt;

function collectionState(id, name, selected) {
  return {
    id, name, selected, folders: new Map(), requests: new Map(), roots: new Set(["", "0"]),
    folderParents: new Map(), requestParents: new Map(), options: {}, warnings: new Set(), bytes: 0,
  };
}

function addItem(group, kind, id, parent, item, ordering = 0) {
  if (!id) return;
  const entries = group[kind];
  if (entries.has(id)) return;
  if (group.selected) {
    group.bytes += new TextEncoder().encode(JSON.stringify(item)).length;
    if (group.folders.size + group.requests.size + 1 >= 10000 || group.bytes > 16 * 1024 * 1024)
      throw Error("limit");
  }
  entries.set(id, { parent, item, ordering });
}

function collectionResult(group) {
  const { id, name, folders, requests, roots, warnings } = group;
  const result = { id, name, workspace: group.workspaces?.join(" / "), folders: folders.size, requests: requests.size };
  if (!group.selected) return result;
  const definition = { info: { name }, ...group.options, item: [] };
  function target(parent) {
    if (roots.has(parent)) return definition.item;
    const folder = folders.get(parent);
    if (folder) return folder.item.item;
    warnings.add("部分上级目录未缓存在本机，其内容已放入集合根目录");
    return definition.item;
  }
  for (const [key, folder] of folders) {
    folder.parent ||= group.folderParents.get(key) ?? "";
  }
  const sorted = entries => [...entries].sort(([, a], [, b]) => a.ordering - b.ordering);
  for (const [key, folder] of sorted(folders)) {
    const seen = new Set([key]);
    let parent = folder.parent;
    while (!roots.has(parent) && folders.has(parent)) {
      if (seen.has(parent)) throw Error("cycle");
      seen.add(parent);
      if (seen.size > 16) throw Error("depth");
      parent = folders.get(parent).parent;
    }
    target(folder.parent).push(folder.item);
  }
  for (const [key, request] of sorted(requests)) {
    target(request.parent || group.requestParents.get(key) || "").push(request.item);
  }
  return { ...result, definition, warnings: [...warnings] };
}

function postmanPairs(items) {
  return array(items).filter(p => p && typeof p === "object").map(p => ({
    key: String(p.key ?? p.name ?? ""), value: String(p.value ?? p.example ?? ""),
    disabled: p.disabled === true || p.enabled === false || p.enable === false,
  }));
}

function apifoxRequest(api, group) {
  let path = api.path ?? "";
  const params = api.parameters ?? {};
  if (path && !/^(?:https?:\/\/|\{\{[^{}]+\}\})/i.test(path)) {
    path = "{{base_url}}" + (path.startsWith("/") ? "" : "/") + path;
    group.options.variable ??= [{ key: "base_url", value: "" }];
    group.warnings.add("相对路径使用 {{base_url}}，发送前请在环境或集合变量中填写服务地址");
  }
  const header = postmanPairs(params.header);
  const variables = postmanPairs(params.path);
  path = path.replace(/(?<!\{)\{([^{}]+)\}(?!\})/g, (_, key) => {
    if (!variables.some(v => v.key === key)) variables.push({ key, value: "" });
    return ":" + key;
  });
  const request = {
    method: api.method.toUpperCase(), url: { raw: path, query: postmanPairs(params.query), variable: variables },
    description: api.description, header,
  };
  const source = api.requestBody;
  if (source?.type && source.type !== "none") {
    const type = source.type;
    if (type === "multipart/form-data" || type === "application/x-www-form-urlencoded") {
      const mode = type === "multipart/form-data" ? "formdata" : "urlencoded";
      request.body = { mode, [mode]: array(source.parameters).map(p => ({
        ...postmanPairs([p])[0], type: p.type === "file" ? "file" : "text",
      })) };
    } else {
      const value = source.examples?.[0]?.value ?? source.example ?? source.jsonSchema?.example ?? "";
      const language = /json/i.test(type) ? "json" : /xml/i.test(type) ? "xml" : "text";
      request.body = { mode: "raw", raw: textValue(value), options: { raw: { language } } };
      if (!header.some(p => p.key.toLowerCase() === "content-type")) header.push({ key: "Content-Type", value: type });
    }
  }
  if (api.auth?.type && !["inherit", "noauth", "none"].includes(api.auth.type))
    group.warnings.add("Apifox 的接口鉴权需在导入后配置");
  if (api.preProcessors?.length || api.postProcessors?.length)
    group.warnings.add("Apifox 的前后置操作需在导入后配置");
  return { name: api.name, request };
}

async function scanStore(db, name, visit) {
  if (!db.objectStoreNames.contains(name)) return;
  await new Promise((resolve, reject) => {
    const tx = db.transaction(name, "readonly");
    tx.oncomplete = resolve;
    tx.onabort = tx.onerror = () => reject(Error("read"));
    const cursor = tx.objectStore(name).openCursor();
    cursor.onsuccess = () => {
      const row = cursor.result;
      if (!row) return;
      try {
        if (!removed(row.value)) visit(row.value);
        row.continue();
      } catch (e) { reject(e); tx.abort(); }
    };
  });
}

async function apifoxCollections(db, selected) {
  const groups = new Map();
  for (const store of ["HttpFolders", "ApiDetail"]) {
    await scanStore(db, store, row => {
      const project = sourceId(row.projectId), id = sourceId(row.id);
      if (!project || !id || (selected !== null && project !== selected)) return;
      const folder = store === "HttpFolders";
      if (folder ? !["root", "http", undefined].includes(row.type) :
          (row.type && row.type !== "http") || typeof row.method !== "string" || !row.method) return;
      if (!groups.has(project)) groups.set(project, collectionState(project, "Apifox 项目 " + project, selected !== null));
      const group = groups.get(project);
      if (folder && row.type === "root") { group.roots.add(id); return; }
      if (folder) {
        addItem(group, "folders", id, sourceId(row.parentId), group.selected && { name: row.name, item: [] }, row.ordering);
      } else {
        addItem(group, "requests", id, sourceId(row.folderId), group.selected && apifoxRequest(row, group), row.ordering);
      }
    });
  }
  return groups;
}

function postmanOptions(row) {
  return { auth: row.auth, event: row.event ?? row.events, variable: row.variable ?? row.variables };
}
function postmanItem(row) {
  const req = row.request ?? row;
  const url = req.url;
  const variables = postmanPairs(req.pathVariableData);
  let target = url;
  if (variables.length || req.queryParams?.length) {
    target = typeof url === "object" && url ? { ...url } : { raw: url };
    if (variables.length) target.variable = variables;
    if (req.queryParams?.length) target.query = postmanPairs(req.queryParams);
  }
  const request = typeof req === "string" ? { url: req } : {
    method: req.method, description: req.description, auth: req.auth, body: req.body,
    url: target,
    header: postmanPairs(req.headerData ?? req.header ?? req.headers),
  };
  if (!request.body && req.dataMode === "raw") {
    request.body = { mode: "raw", raw: req.rawModeData ?? req.data ?? "", options: req.dataOptions };
  } else if (!request.body && ["params", "formdata", "urlencoded"].includes(req.dataMode)) {
    const mode = req.dataMode === "urlencoded" ? "urlencoded" : "formdata";
    request.body = { mode, [mode]: array(req.data).map(p => ({
      ...postmanPairs([p])[0], type: p.type, src: p.src,
    })) };
  } else if (!request.body && req.dataMode === "graphql") {
    const graphql = req.graphqlModeData ?? req.data ?? {};
    request.body = { mode: "graphql", graphql: { query: graphql.query, variables: textValue(graphql.variables ?? "{}") } };
  } else if (!request.body && req.dataMode === "binary") {
    request.body = { mode: "file", file: { src: req.data?.src ?? (typeof req.data === "string" ? req.data : "") } };
  }
  return { name: row.name, request, event: row.event ?? row.events };
}
function rememberOrder(group, row, parent) {
  for (const ref of array(row.order)) group.requestParents.set(sourceId(ref), parent);
  for (const ref of array(row.folders_order ?? row.foldersOrder)) group.folderParents.set(sourceId(ref), parent);
}
function addPostmanFolder(group, row) {
  const id = sourceId(row.id);
  if (!id || removed(row)) return;
  rememberOrder(group, row, id);
  addItem(group, "folders", id, sourceId(row.folder ?? row.parentId ?? row.parent),
    group.selected && { name: row.name, ...postmanOptions(row), item: [] });
}
function addPostmanRequest(group, row) {
  if (removed(row) || !httpRequest(row)) return;
  addItem(group, "requests", sourceId(row.id), sourceId(row.folder ?? row.folderId ?? row.parentId ?? row.parent),
    group.selected && postmanItem(row));
}
function httpRequest(row) {
  const req = row.request ?? row;
  const url = typeof req === "string" ? req : req.url;
  const raw = typeof url === "string" ? url : url?.raw;
  const protocol = url?.protocol ?? req.protocol ?? row.protocol;
  return !/^(websocket|grpc|grpcs|mqtt|mqtts|ws|wss|kafka|socket\.io)$/i.test(protocol ?? "")
    && !/^(?:wss?|grpcs?|mqtts?|kafka):\/\//i.test(raw ?? "");
}
function addNested(group, items, parent, depth = 0) {
  if (depth > 16) throw Error("depth");
  for (const row of items) {
    if (removed(row)) continue;
    const id = sourceId(row.id) || crypto.randomUUID();
    if (Array.isArray(row.item)) {
      addItem(group, "folders", id, parent, group.selected && { name: row.name, ...postmanOptions(row), item: [] });
      addNested(group, row.item, id, depth + 1);
    } else if (row.request && httpRequest(row)) {
      addItem(group, "requests", id, parent, group.selected && postmanItem(row));
    }
  }
}

async function postmanCollections(db, selected) {
  const groups = new Map();
  const groupIds = new Map();
  for (const store of ["collection", "collections"]) {
    await scanStore(db, store, row => {
      const id = sourceId(row.id ?? row.info?._postman_id);
      if (!id || (selected !== null && id !== selected) || groups.has(id)) return;
      const group = collectionState(id, row.name ?? row.info?.name ?? id, selected !== null);
      group.roots.add(id);
      groups.set(id, group);
      if (row.uid) groupIds.set(sourceId(row.uid), id);
      if (group.selected) group.options = postmanOptions(row);
      group.embedded = array(row.item).some(child => Array.isArray(child?.item) || child?.request);
      if (group.embedded) return addNested(group, row.item, "");
      rememberOrder(group, row, "");
      for (const f of array(row.folders)) addPostmanFolder(group, f);
      for (const r of array(row.requests)) addPostmanRequest(group, r);
    });
  }
  // Legacy postman.requests holds sends. Its saved requests live in collection_requests.
  const stores = ["folder", "folders", "collection_folders", "request", "collection_requests"];
  if (db.name === "postman-app") stores.push("requests");
  for (const store of stores) {
    await scanStore(db, store, row => {
      const collection = sourceId(row.collection ?? row.collectionId);
      const group = groups.get(groupIds.get(collection) ?? collection);
      if (!group || group.embedded) return;
      if (store.includes("folder")) addPostmanFolder(group, row);
      else addPostmanRequest(group, row);
    });
  }
  await scanStore(db, "workspace", workspace => {
    for (const ref of array(workspace.dependencies?.collections)) {
      const id = sourceId(ref);
      const group = groups.get(groupIds.get(id) ?? id);
      if (!group || !workspace.name) continue;
      (group.workspaces ??= []).push(workspace.name);
    }
  });
  return groups;
}

async function readDesktopData(config, publish) {
  const names = new Set((await indexedDB.databases()).map(d => d.name));
  const apifox = config.provider === "Apifox";
  const selected = config.group == null ? null : JSON.parse(config.group);
  const candidates = apifox ? ["AppDatabase"] : ["postman-app", "postman"];
  for (const name of candidates.filter(n => names.has(n) && (!selected || n === selected.database))) {
    const db = await new Promise((resolve, reject) => {
      const open = indexedDB.open(name);
      open.onupgradeneeded = () => open.transaction.abort();
      open.onsuccess = () => resolve(open.result);
      open.onerror = () => reject(Error("read"));
    });
    try {
      const id = selected?.id ?? null;
      const groups = apifox ? await apifoxCollections(db, id) : await postmanCollections(db, id);
      for (const group of groups.values()) {
        await publish({ store: name, rows: [collectionResult(group)], skipped: 0 });
      }
    } finally { db.close(); }
  }
}
