<script setup lang="ts">
import { computed, onUnmounted, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { modal as vModal } from "../lib/modal";
import * as api from "../lib/posttool/api";

const props = defineProps<{ projectId: string; projectName: string }>();
const emit = defineEmits<{ close: []; imported: [report: api.HistoryImportReport] }>();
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
  error.value = "";
  try {
    const report = await api.importHistory(props.projectId, provider.value, path.value, group.value, includeBody.value);
    if (alive) emit("imported", report);
  } catch (e) { error.value = String(e); }
  finally { busy.value = ""; }
}
</script>
<template>
  <Teleport to="body"><div class="pt-mask" @mousedown.self="close">
    <section v-modal="close" class="pt-dialog" role="dialog" aria-modal="true" aria-label="导入发送历史">
      <header><strong>导入发送历史</strong><button aria-label="关闭弹窗" :disabled="busy === 'import'" @click="close">×</button></header>
      <div class="pt-dialog-body pt-history-source">
        <label class="pt-dialog-label">来源客户端
          <select v-model="provider" :disabled="!!busy" @change="reset(null)">
            <option value="apifox">Apifox</option><option value="postman">Postman</option>
          </select>
        </label>
        <div>
          <p class="pt-location">{{ path || "自动查找本机客户端数据目录" }}</p>
          <div class="pt-source-actions">
            <button :disabled="!!busy" @click="choose(true)">选择目录</button>
            <button v-if="provider === 'postman'" :disabled="!!busy" @click="choose(false)">选择历史 JSON</button>
            <button v-if="path" :disabled="!!busy" @click="reset(null)">恢复自动查找</button>
          </div>
        </div>
        <p v-if="busy === 'read'" role="status">正在读取本地发送记录…</p>
        <template v-if="preview">
          <label v-if="preview.groups.length" class="pt-dialog-label">
            {{ provider === 'postman' ? '来源工作区' : '来源项目' }}
            <select v-model="group" :disabled="!!busy">
              <option v-for="item in preview.groups" :key="item.id" :value="item.id">{{ item.name }} · {{ item.count }} 条</option>
            </select>
          </label>
          <p v-else role="status">此来源没有可读取的本地发送历史。</p>
          <p v-if="preview.skipped" class="pt-hint">有 {{ preview.skipped }} 条来源记录无法读取。</p>
        </template>
        <label v-if="selected" class="pt-with-body"><input v-model="includeBody" type="checkbox" :disabled="!!busy">同时导入请求正文（可能含敏感数据）</label>
        <p class="pt-hint">导入到「{{ projectName }}」的历史。鉴权头、Cookie 和常见密钥参数会被遮盖。</p>
        <p v-if="error" class="pt-error" role="alert">{{ error }}</p>
      </div>
      <footer>
        <button :disabled="busy === 'import'" @click="close">关闭</button>
        <button :class="{ 'pt-primary': !selected }" :disabled="!!busy" @click="read">{{ busy === 'read' ? '读取中…' : preview ? '重新读取' : '读取历史' }}</button>
        <button v-if="selected" class="pt-primary" :disabled="!!busy" @click="commit">{{ busy === 'import' ? '导入中…' : '导入 ' + selected.count + ' 条历史' }}</button>
      </footer>
    </section>
  </div></Teleport>
</template>
<style scoped>
.pt-history-source { display: grid; gap: 12px; }
.pt-history-source p { margin: 0; }
.pt-source-actions, .pt-with-body { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.pt-location { overflow-wrap: anywhere; padding-bottom: 8px; }
.pt-history-source select { width: 100%; min-height: 32px; }
</style>
