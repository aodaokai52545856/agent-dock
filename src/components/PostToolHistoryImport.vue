<script setup lang="ts">
import { computed, onUnmounted, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import * as api from "../lib/posttool/api";
import PostToolIcon from "./PostToolIcon.vue";

const props = defineProps<{ projectId: string; projectName: string }>();
const emit = defineEmits<{ close: []; saving: [value: boolean]; imported: [report: api.HistoryImportReport] }>();
const provider = ref<api.HistoryProvider>("apifox");
const path = ref<string | null>(null);
const preview = ref<api.HistoryPreview | null>(null);
const group = ref("");
const selected = computed(() => preview.value?.groups.find(item => item.id === group.value));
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
    const result = await api.previewHistory(provider.value, path.value);
    if (!alive) return;
    preview.value = result;
    group.value = result.groups[0]?.id ?? "";
  } catch (e) { error.value = String(e); }
  finally { busy.value = ""; }
}
async function commit() {
  if (!selected.value || busy.value) return;
  busy.value = "import";
  emit("saving", true);
  error.value = "";
  try {
    const report = await api.importHistory(props.projectId, provider.value, path.value, group.value, includeBody.value);
    if (alive) emit("imported", report);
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
            <button v-if="provider === 'postman'" :disabled="!!busy" @click="choose(false)">选择历史 JSON</button>
            <button v-if="path" :disabled="!!busy" @click="reset(null)">恢复自动查找</button>
          </div>
        </div>
        <p v-if="busy === 'read'" role="status">正在读取本地发送记录…</p>
        <template v-if="preview">
          <label v-if="preview.groups.length" class="pt-dialog-label">
            {{ provider === 'postman' ? '来源工作区' : '来源项目' }}
            <select v-model="group" :disabled="!!busy">
              <option v-for="item in preview.groups" :key="item.id" :value="item.id">{{ item.name }} · 本地读到 {{ item.count }} 条</option>
            </select>
          </label>
          <p v-else role="status">此来源没有可读取的本地发送历史。</p>
          <p v-if="preview.skipped" class="pt-hint">有 {{ preview.skipped }} 条来源记录无法读取。</p>
        </template>
        <label v-if="selected" class="pt-with-body"><input v-model="includeBody" type="checkbox" :disabled="!!busy">同时导入请求正文（可能含敏感数据）</label>
        <p class="pt-hint">记录将导入「{{ projectName }}」。鉴权头、Cookie 和常见密钥参数会被遮盖。</p>
        <p v-if="error" class="pt-error" role="alert">{{ error }}</p>
      </div>
      <footer>
        <button :disabled="busy === 'import'" @click="close">关闭</button>
        <button :class="{ 'pt-primary': !selected }" :disabled="!!busy" @click="read">{{ busy === 'read' ? '读取中…' : preview ? '重新读取' : '读取历史' }}</button>
        <button v-if="selected" class="pt-primary" :disabled="!!busy" @click="commit">{{ busy === 'import' ? '导入中…' : '导入 ' + selected.count + ' 条历史' }}</button>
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
.pt-location :deep(svg) { width: 16px; height: 16px; flex: none; margin-top: 2px; color: var(--ad-muted); }
.pt-source-actions button { min-height: 30px; padding-inline: 10px; border: 1px solid var(--ad-border-strong); background: var(--ad-float-solid); color: var(--ad-text); }
.pt-with-body { color: var(--ad-text); }
</style>
