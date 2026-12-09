<script setup lang="ts">
import { computed, onUnmounted, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import * as api from "../lib/posttool/api";
import { importPostmanCollection, type ImportResult } from "../lib/posttool/transfer";
import PostToolIcon from "./PostToolIcon.vue";

const props = defineProps<{ mode: "history" | "collections"; projectId: string; projectName: string }>();
const emit = defineEmits<{
  close: [];
  saving: [value: boolean];
  importedHistory: [report: api.HistoryImportReport];
  importedCollection: [result: ImportResult];
}>();
const collections = computed(() => props.mode === "collections");
interface Option { key: string; label: string; count: number; collection?: api.LocalCollectionKey }
const provider = ref<api.HistoryProvider>("apifox");
const path = ref<string | null>(null);
const preview = ref<{ groups: Option[]; skipped: number } | null>(null);
const group = ref("");
const selected = computed(() => preview.value?.groups.find(item => item.key === group.value));
const includeBody = ref(false);
const busy = ref<"" | "read" | "import">("");
const error = ref("");
let alive = true;
onUnmounted(() => { alive = false; });

function reset(location: string | null) {
  path.value = location;
  preview.value = null;
  group.value = "";
  error.value = "";
}
function close() { if (busy.value !== "import") emit("close"); }
async function choose(directory: boolean) {
  try {
    const location = await open(directory ? { directory: true } :
      { filters: [{ name: "Postman 历史 JSON", extensions: ["json"] }] });
    if (typeof location === "string") reset(location);
  } catch (e) { error.value = String(e); }
}
async function read() {
  busy.value = "read";
  error.value = "";
  preview.value = null;
  try {
    let groups: Option[], skipped = 0;
    if (collections.value) {
      const found = await api.localCollections(provider.value, path.value);
      groups = found.map(({ source, id, name, workspace, folders, requests }) => ({
        key: JSON.stringify([source, id]), collection: { source, id }, count: requests,
        label: (workspace ? workspace + " / " : "") + name + " · " + folders + " 个文件夹 · " + requests + " 个请求",
      }));
    } else {
      const result = await api.previewHistory(provider.value, path.value);
      skipped = result.skipped;
      groups = result.groups.map(item => ({
        key: item.id, count: item.count, label: item.name + " · 本地读到 " + item.count + " 条",
      }));
    }
    if (!alive) return;
    preview.value = { groups, skipped };
    group.value = groups[0]?.key ?? "";
  } catch (e) { error.value = String(e); }
  finally { busy.value = ""; }
}
async function commit() {
  if (!selected.value || busy.value) return;
  busy.value = "import";
  emit("saving", true);
  error.value = "";
  try {
    if (selected.value.collection) {
      const [source] = await api.localCollections(provider.value, path.value, selected.value.collection);
      if (!source?.definition) throw new Error("来源集合已变化，请重新读取目录。");
      const result = importPostmanCollection(source.definition);
      result.warnings.push(...source.warnings);
      await api.saveImport(props.projectId, result);
      if (alive) emit("importedCollection", result);
    } else {
      const report = await api.importHistory(props.projectId, provider.value, path.value, group.value, includeBody.value);
      if (alive) emit("importedHistory", report);
    }
  } catch (e) { error.value = String(e); }
  finally { busy.value = ""; emit("saving", false); }
}
</script>
<template>
      <div class="pt-dialog-body pt-history-source">
        <label class="pt-dialog-label">来源客户端
          <select v-model="provider" data-modal-initial :disabled="!!busy" @change="reset(null)">
            <option value="apifox">Apifox</option><option value="postman">Postman</option>
          </select>
        </label>
        <div class="pt-source-location">
          <div class="pt-location"><PostToolIcon name="folder" /><span>{{ path || "自动查找本机客户端数据目录" }}</span></div>
          <div class="pt-source-actions">
            <button :disabled="!!busy" @click="choose(true)">选择来源目录…</button>
            <button v-if="!collections && provider === 'postman'" :disabled="!!busy" @click="choose(false)">选择历史 JSON</button>
            <button v-if="path" :disabled="!!busy" @click="reset(null)">恢复自动查找</button>
          </div>
          <p v-if="collections && provider === 'postman'" class="pt-hint pt-native-git-hint">使用 Native Git 时，可选择本机工作区的 postman/collections 目录。</p>
        </div>
        <p v-if="busy === 'read'" role="status">{{ collections ? '正在读取本机接口目录…' : '正在读取本地发送记录…' }}</p>
        <template v-if="preview">
          <label v-if="preview.groups.length" class="pt-dialog-label">
            {{ provider === 'postman' ? (collections ? '来源集合' : '来源工作区') : '来源项目' }}
            <select v-model="group" :disabled="!!busy">
              <option v-for="item in preview.groups" :key="item.key" :value="item.key">{{ item.label }}</option>
            </select>
          </label>
          <p v-else role="status">{{ collections ? '此目录中没有可读取的本机集合。可先在来源客户端打开集合，或通过「选择本地文件」导入集合文件。' : '此来源没有可读取的本地发送历史。' }}</p>
          <p v-if="preview.skipped" class="pt-hint">有 {{ preview.skipped }} 条来源记录无法读取。</p>
        </template>
        <label v-if="selected && !collections" class="pt-with-body"><input v-model="includeBody" type="checkbox" :disabled="!!busy">同时导入请求正文（可能含敏感数据）</label>
        <p v-if="collections" class="pt-hint">将按原目录在「{{ projectName }}」中新建集合，包含已保存的 HTTP 请求。</p>
        <p v-else class="pt-hint">记录将导入「{{ projectName }}」。鉴权头、Cookie 和常见密钥参数会被遮盖。</p>
        <p v-if="error" class="pt-error" role="alert">{{ error }}</p>
      </div>
      <footer>
        <button :disabled="busy === 'import'" @click="close">关闭</button>
        <button :class="{ 'pt-primary': !selected }" :disabled="!!busy" @click="read">{{ busy === 'read' ? '读取中…' : preview ? '重新读取' : collections ? '读取目录' : '读取历史' }}</button>
        <button v-if="selected" class="pt-primary" :disabled="!!busy" @click="commit">{{ busy === 'import' ? '导入中…' : collections ? '导入集合' : '导入 ' + selected.count + ' 条历史' }}</button>
      </footer>
</template>
<style scoped>
.pt-history-source { display: grid; gap: 16px; }
.pt-history-source p { margin: 0; }
.pt-history-source .pt-dialog-label { display: grid; grid-template-columns: minmax(0, 1fr); gap: 6px; align-items: start; font-weight: 600; }
.pt-history-source select { width: 100%; min-height: 34px; font-weight: 400; }
.pt-source-location { padding: 12px; background: var(--ad-float-inset); border: 1px solid var(--ad-border); border-radius: var(--ad-radius-control); }
.pt-source-actions, .pt-with-body { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.pt-location { display: flex; align-items: flex-start; gap: 8px; margin-bottom: 10px; color: var(--ad-text); }
.pt-location span { overflow-wrap: anywhere; min-width: 0; }
.pt-source-location .pt-native-git-hint { margin-top: 8px; }
.pt-location :deep(svg) { width: 16px; height: 16px; flex: none; margin-top: 2px; color: var(--ad-muted); }
.pt-source-actions button { min-height: 30px; padding-inline: 10px; border: 1px solid var(--ad-border-strong); background: var(--ad-float-solid); color: var(--ad-text); }
.pt-with-body { color: var(--ad-text); }
</style>
