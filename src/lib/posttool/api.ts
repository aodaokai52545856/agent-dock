import { invoke } from "@tauri-apps/api/core";
import { publicUrl } from "./model";
import type { ImportResult } from "./transfer";
import type {
  Entry,
  Page,
  RequestDoc,
  ResponseMeta,
  ResponseSlice,
  ResourceInfo,
  compile,
} from "./model";
export const desktop =
  typeof window !== "undefined" &&
  !!(window as unknown as { __TAURI_INTERNALS__?: unknown })
    .__TAURI_INTERNALS__;
// No browser fetch fallback: CORS, credentials and cancellation semantics differ from the desktop client.
function call<T>(name: string, args: Record<string, unknown> = {}): Promise<T> {
  if (!desktop)
    return Promise.reject(
      new Error("请在 Agent Dock 桌面应用中使用网络和本地文件功能"),
    );
  return invoke<T>(`posttool_${name}`, args);
}
export interface PostToolProject {
  id: string;
  name: string;
}
export const DEFAULT_PROJECT: PostToolProject = { id: "default", name: "默认项目" };
export const listProjects = () => call<PostToolProject[]>("project_list");
export const createProject = (name: string) => call<PostToolProject>("project_create", { name });
export const send = (spec: unknown, projectId = DEFAULT_PROJECT.id) =>
  call<ResponseMeta>("request", { spec, projectId });
export const cancel = (id: string) => call<void>("cancel", { id });
export const release = (id?: string, clearClients = false) =>
  call<void>("release", { id: id ?? null, clearClients });
export const slice = (id: string, offset = 0) =>
  call<ResponseSlice>("response_slice", { id, offset });
export const resources = () => call<ResourceInfo>("resources");
export const responseSave = (id: string, path: string) =>
  call<number>("response_save", { id, path });
export interface CopyItem {
  request: RequestDoc;
  responseId?: string;
  resolved?: ReturnType<typeof compile>;
  resolutionError?: string;
  source: string;
  error?: string;
  tests?: unknown[];
  logs?: string[];
}
export interface CopyResult {
  directory: string;
  count: number;
  clipboardText: string;
  clipboardError: string | null;
}
export const copyRequests = (items: CopyItem[]) =>
  call<CopyResult>("copy_requests", { items });
// Capture once per mounted workbench, including its delayed draft/history writes.
export function projectStore(projectId: string) {
  const list = (kind: string, search = "", page = 0, parent?: string) =>
    call<Page>("document_list", { projectId, kind, search, page, parent: parent ?? null });
  async function all(kind: string): Promise<Entry[]> {
    const entries: Entry[] = [];
    for (let page = 0; ; page++) {
      const result = await list(kind, "", page);
      entries.push(...result.items);
      if (!result.items.length || entries.length >= result.total) return entries;
    }
  }
  return {
    list,
    all,
    get: <T>(id: string, kind?: string) => call<T>("document_get", { projectId, id, kind }),
    put: (document: Entry) => call<void>("document_put", { projectId, document }),
    importDocuments: (documents: Entry[]) => call<void>("document_import", { projectId, documents }),
    remove: (id: string, kind?: string) => call<void>("document_delete", { projectId, id, kind }),
    clearHistory: () => call<void>("history_clear", { projectId }),
    copyCollection: (id: string, openItems: CopyItem[], context: unknown) =>
      call<CopyResult>("copy_collection", { projectId, id, openItems, context }),
  };
}
export const readFile = (path: string) => call<string>("file_read", { path });
export const parseDefinition = (text: string) =>
  call<string>("parse_definition", { text });
export type HistoryProvider = "apifox" | "postman";
export interface LocalCollectionKey {
  source: string;
  id: string;
}
export interface LocalCollection extends LocalCollectionKey {
  name: string;
  workspace?: string;
  requests: number;
  folders: number;
  definition?: Record<string, unknown>;
  warnings: string[];
}
export const localCollections = (provider: HistoryProvider, path: string | null, selected: LocalCollectionKey | null = null) =>
  call<LocalCollection[]>("local_collections", { provider, path, selected });
export function saveImport(projectId: string, result: ImportResult) {
  return projectStore(projectId).importDocuments([
    ...result.documents,
    ...result.requests.map(doc => ({ ...requestEntry(doc), url: publicUrl(doc.url) })),
  ]);
}
export interface HistoryPreview {
  groups: { id: string; name: string; count: number }[];
  skipped: number;
}
export interface HistoryImportReport {
  imported: number;
  enriched: number;
  duplicates: number;
  skipped: number;
}
export interface HistoryLocation {
  directory: string;
  defaultDirectory: string;
  custom: boolean;
}
export const getHistoryLocation = () => call<HistoryLocation>("history_location");
export const historyLocationChanged = "posttool-history-location-changed";
export async function setHistoryLocation(path: string | null) {
  const location = await call<HistoryLocation>("history_set_location", { path });
  window.dispatchEvent(new Event(historyLocationChanged));
  return location;
}
export const previewHistory = (provider: HistoryProvider, path: string | null) =>
  call<HistoryPreview>("history_preview", { provider, path });
export const importHistory = (projectId: string, provider: HistoryProvider, path: string | null, group: string, includeBody: boolean) =>
  call<HistoryImportReport>("history_import", { projectId, provider, path, group, includeBody });
export const writeFile = (path: string, text: string) =>
  call<void>("file_write", { path, text });
export interface StreamRow {
  seq: number;
  time: number;
  direction: string;
  topic: string;
  payload: string;
  binary: boolean;
  truncated: boolean;
}
export interface StreamBatch {
  status: string;
  error: string | null;
  items: StreamRow[];
  cursor: number;
  dropped: number;
  bufferBytes: number;
}
export const streamConnect = (spec: unknown) =>
  call<void>("stream_connect", { spec });
export const streamSend = (id: string, command: unknown) =>
  call<void>("stream_send", { id, command });
export const streamClose = (id: string) => call<void>("stream_close", { id });
export const streamRelease = (id: string) =>
  call<void>("stream_release", { id });
export const streamPoll = (id: string, after: number) =>
  call<StreamBatch>("stream_poll", { id, after });
export interface GrpcMethod {
  name: string;
  service: string;
  clientStreaming: boolean;
  serverStreaming: boolean;
  input: string;
  output: string;
}
export interface ProtoInfo {
  id: string;
  methods: GrpcMethod[];
}
export const protoLoad = (path: string, includes: string[]) =>
  call<ProtoInfo>("proto_load", { path, includes });
export const grpcReflect = (url: string, headers: unknown, symbol?: string) =>
  call<ProtoInfo & { services?: string[] }>("grpc_reflect", {
    url,
    headers,
    symbol: symbol ?? null,
  });
export interface OAuthCallback {
  id: string;
  state: string;
  redirectUri: string;
  code: string | null;
  error: string | null;
  done: boolean;
}
export const oauthStart = (redirectUri: string) =>
  call<OAuthCallback>("oauth_start", { redirectUri });
export const oauthPoll = (id: string) =>
  call<OAuthCallback>("oauth_poll", { id });
export const oauthClose = (id: string) => call<void>("oauth_close", { id });
export function requestEntry(doc: RequestDoc, kind = "request"): Entry {
  return {
    id: doc.id,
    kind,
    parent: doc.parent,
    name: doc.name,
    method: doc.method,
    url: "",
    updated: Date.now(),
    payload: doc,
  };
}
