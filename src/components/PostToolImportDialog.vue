<script setup lang="ts">
import { computed, nextTick, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { modal as vModal } from "../lib/modal";
import * as api from "../lib/posttool/api";
import { importCurl } from "../lib/posttool/model";
import { importData, type ImportResult } from "../lib/posttool/transfer";
import PostToolIcon from "./PostToolIcon.vue";
import PostToolLocalImport from "./PostToolLocalImport.vue";

const props = defineProps<{ start: "sources" | "history" | "collections"; projectId: string; projectName: string }>();
const text = defineModel<string>("text", { required: true });
const emit = defineEmits<{
  close: [];
  importedHistory: [report: api.HistoryImportReport];
  importedData: [result: ImportResult, openFirst: boolean];
}>();

type Page = "sources" | "history" | "collections" | "content";
const page = ref<Page>(props.start);
const dialog = ref<HTMLElement>();
const working = ref<"" | "file" | "import">("");
const savingLocal = ref(false);
const locked = computed(() => !!working.value || savingLocal.value);
const heading = computed(() => ({ sources: "导入 API 数据", history: "导入发送历史", collections: "导入本机集合", content: "导入文件或文本" })[page.value]);
const error = ref("");
const filename = ref("");

function close() {
  if (!locked.value) emit("close");
}
async function navigate(next: Page) {
  error.value = "";
  page.value = next;
  await nextTick();
  const selector = { sources: ".pt-source-history", history: "select", collections: "select", content: "textarea" }[next];
  dialog.value?.querySelector<HTMLElement>(selector)?.focus();
}
async function chooseFile() {
  if (locked.value) return;
  working.value = "file";
  error.value = "";
  try {
    const path = await open({ multiple: false, filters: [{ name: "API 数据", extensions: ["json", "yaml", "yml", "txt"] }] });
    if (typeof path === "string") {
      text.value = await api.readFile(path);
      filename.value = path.split(/[\\/]/).pop() ?? path;
      await navigate("content");
    }
  } catch (e) {
    error.value = String(e);
  } finally {
    working.value = "";
  }
}
async function submit() {
  const input = text.value.trim();
  if (!input || locked.value) return;
  working.value = "import";
  error.value = "";
  try {
    const result = input.startsWith("curl")
      ? { requests: [importCurl(input)], documents: [], warnings: [] }
      : importData(input.startsWith("{") ? input : await api.parseDefinition(input));
    await api.saveImport(props.projectId, result);
    emit("importedData", result, true);
  } catch (e) {
    error.value = String(e);
  } finally {
    working.value = "";
  }
}
</script>

<template>
  <Teleport to="body">
    <div class="pt-mask" @mousedown.self="close">
      <section ref="dialog" v-modal="close" class="pt-dialog pt-import-dialog" role="dialog" aria-modal="true" :aria-label="heading">
        <header>
          <div class="pt-import-heading">
            <button v-if="page !== 'sources' && start === 'sources'" class="pt-import-back" aria-label="返回导入方式" title="返回导入方式" :disabled="locked" @click="navigate('sources')"><PostToolIcon name="chevron" /></button>
            <strong>{{ heading }}</strong>
          </div>
          <button class="pt-import-close" aria-label="关闭弹窗" :disabled="locked" @click="close"><PostToolIcon name="close" /></button>
        </header>

        <div v-if="page === 'sources'" class="pt-dialog-body pt-source-picker">
          <p class="pt-import-target">目标项目 <strong>{{ projectName }}</strong></p>
          <div class="pt-source-grid" role="group" aria-label="选择导入方式">
            <button type="button" class="pt-source-card pt-source-history" data-modal-initial :disabled="!api.desktop || locked" @click="navigate('history')">
              <span class="pt-source-icon"><PostToolIcon name="history" /></span>
              <span class="pt-source-copy"><strong>导入发送历史</strong><small>读取 Apifox 或 Postman 的本机记录</small></span>
              <PostToolIcon name="chevron" />
            </button>
            <button type="button" class="pt-source-card" :disabled="!api.desktop || locked" @click="navigate('collections')">
              <span class="pt-source-icon"><PostToolIcon name="collection" /></span>
              <span class="pt-source-copy"><strong>导入本机集合</strong><small>保留 Apifox 或 Postman 的文件夹和 HTTP 请求</small></span>
              <PostToolIcon name="chevron" />
            </button>
            <button type="button" class="pt-source-card" :disabled="!api.desktop || locked" @click="chooseFile">
              <span class="pt-source-icon"><PostToolIcon name="folder" /></span>
              <span class="pt-source-copy"><strong>选择本地文件</strong><small>Postman 集合、环境或 OpenAPI</small></span>
              <PostToolIcon name="chevron" />
            </button>
            <button type="button" class="pt-source-card" :disabled="!api.desktop || locked" @click="filename = ''; navigate('content')">
              <span class="pt-source-icon"><PostToolIcon name="code" /></span>
              <span class="pt-source-copy"><strong>粘贴文本</strong><small>cURL、JSON 或 YAML</small></span>
              <PostToolIcon name="chevron" />
            </button>
          </div>
          <p v-if="working === 'file'" class="pt-hint" role="status">正在打开文件…</p>
          <p v-if="error" class="pt-error" role="alert">{{ error }}</p>
        </div>

        <PostToolLocalImport v-else-if="page === 'history' || page === 'collections'" :key="page" :mode="page" :project-id="projectId" :project-name="projectName"
          @close="close" @saving="savingLocal = $event" @imported-history="emit('importedHistory', $event)" @imported-collection="emit('importedData', $event, false)" />

        <template v-else>
          <div class="pt-dialog-body pt-import-content">
            <div class="pt-file-row">
              <label for="pt-import-text">导入内容</label>
              <button type="button" class="pt-pick-file" :disabled="locked" @click="chooseFile"><PostToolIcon name="folder" />{{ filename ? "更换文件…" : "选择本地文件…" }}</button>
            </div>
            <span v-if="filename" class="pt-hint">{{ filename }}</span>
            <textarea id="pt-import-text" v-model="text" spellcheck="false" placeholder="粘贴 cURL 命令、Postman 集合或 OpenAPI 定义" :disabled="working === 'import'" />
            <p v-if="error" class="pt-error" role="alert">{{ error }}</p>
          </div>
          <footer>
            <span class="pt-import-target">目标项目 <strong>{{ projectName }}</strong></span>
            <button :disabled="locked" @click="close">取消</button>
            <button class="pt-primary" :disabled="locked || !text.trim()" @click="submit">{{ working === 'import' ? '导入中…' : '导入到项目' }}</button>
          </footer>
        </template>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.pt-dialog.pt-import-dialog { width: min(528px, 100%); height: min(360px, 84vh); }
.pt-import-dialog > :deep(.pt-dialog-body) { flex: 1 1 auto; align-content: start; }
.pt-import-heading, .pt-file-row { display: flex; align-items: center; gap: 8px; min-width: 0; }
.pt-import-dialog header .pt-import-back, .pt-import-dialog header .pt-import-close { display: grid; place-content: center; width: 28px; height: 28px; padding: 0; flex: none; }
.pt-import-back :deep(svg) { transform: rotate(180deg); }
.pt-import-dialog :deep(.pt-icon) { width: 16px; height: 16px; flex: none; }
.pt-dialog .pt-source-picker { display: grid; grid-template-rows: max-content 1fr; gap: 12px; }
.pt-import-target { display: flex; align-items: baseline; gap: 8px; min-width: 0; margin: 0; color: var(--ad-muted); font-size: var(--ad-font-sm); }
.pt-import-target strong { min-width: 0; overflow-wrap: anywhere; color: var(--ad-text); font-weight: 600; }
.pt-source-grid { display: grid; gap: 8px; }
.pt-import-dialog .pt-source-card { display: flex; align-items: center; gap: 12px; width: 100%; height: auto; min-height: 60px; padding: 10px 14px; border: 1px solid var(--ad-border-strong); border-radius: var(--ad-radius-control); background: var(--ad-float-inset); color: var(--ad-text); text-align: left; white-space: normal; }
.pt-import-dialog .pt-source-history { background: color-mix(in srgb, var(--ad-accent) 8%, var(--ad-float-inset)); border-color: color-mix(in srgb, var(--ad-accent) 32%, var(--ad-border)); }
.pt-import-dialog .pt-source-card:hover:not(:disabled), .pt-import-dialog .pt-source-card:focus-visible { background: var(--ad-selected); border-color: var(--ad-accent); }
.pt-source-icon { display: grid; place-items: center; width: 34px; height: 34px; flex: none; color: var(--ad-text); background: var(--ad-glass-soft); border: 1px solid var(--ad-border); border-radius: var(--ad-radius-control); }
.pt-source-history .pt-source-icon { background: var(--ad-primary); color: var(--ad-primary-text); border-color: transparent; }
.pt-source-icon :deep(.pt-icon) { width: 18px; height: 18px; }
.pt-source-copy { display: grid; flex: 1; min-width: 0; gap: 2px; }
.pt-source-copy strong { font-size: var(--ad-font); font-weight: 600; }
.pt-source-copy small { color: var(--ad-muted); font-size: var(--ad-font-sm); font-weight: 400; }
.pt-source-card > :deep(svg:last-child) { color: var(--ad-muted); }
.pt-import-content { display: flex; flex-direction: column; gap: 8px; }
.pt-file-row { justify-content: space-between; font-weight: 600; }
.pt-import-dialog .pt-pick-file { display: inline-flex; align-items: center; gap: 6px; min-height: 30px; border: 1px solid var(--ad-border-strong); padding-inline: 10px; color: var(--ad-text); }
.pt-import-content > textarea { flex: 1 0 auto; height: auto; min-height: 100px; margin: 0; }
.pt-import-content p { margin: 0; }
.pt-import-dialog footer .pt-import-target { margin-right: auto; }
</style>
