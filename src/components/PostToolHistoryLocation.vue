<script setup lang="ts">
import { computed, onMounted, ref } from "vue";
import { open } from "@tauri-apps/plugin-dialog";
import { modal as vModal } from "../lib/modal";
import { showToast } from "../lib/store";
import { getHistoryLocation, setHistoryLocation, type HistoryLocation } from "../lib/posttool/api";
import PostToolIcon from "./PostToolIcon.vue";

const emit = defineEmits<{ close: [] }>();
const location = ref<HistoryLocation>();
const selected = ref<string | null>(null);
const working = ref<"" | "loading" | "choosing" | "saving">("loading");
const error = ref("");
const directory = computed(() => selected.value ?? location.value?.defaultDirectory);
const changed = computed(() => location.value && selected.value !== (location.value.custom ? location.value.directory : null));

async function load() {
  working.value = "loading";
  error.value = "";
  try {
    location.value = await getHistoryLocation();
    selected.value = location.value.custom ? location.value.directory : null;
  } catch (e) {
    error.value = String(e);
  } finally {
    working.value = "";
  }
}
onMounted(load);

function close() {
  if (working.value !== "saving" && working.value !== "choosing") emit("close");
}
async function choose() {
  if (working.value || !location.value) return;
  error.value = "";
  working.value = "choosing";
  try {
    const result = await open({ directory: true, multiple: false, title: "选择历史存储目录", defaultPath: directory.value });
    if (typeof result === "string") selected.value = result === location.value.defaultDirectory ? null : result;
  } catch (e) {
    error.value = String(e);
  } finally {
    working.value = "";
  }
}
async function save() {
  if (working.value || !changed.value) return;
  working.value = "saving";
  error.value = "";
  try {
    await setHistoryLocation(selected.value);
    showToast("历史存储目录已更新");
    emit("close");
  } catch (e) {
    error.value = String(e);
  } finally {
    working.value = "";
  }
}
</script>

<template>
  <Teleport to="body">
    <div class="ad-mask history-location-mask" @mousedown.self="close">
      <section v-modal="close" class="ad-dialog history-location" role="dialog" aria-modal="true" aria-label="历史存储设置">
        <header>
          <h2>历史存储设置</h2>
          <button type="button" class="close-location" aria-label="关闭弹窗" :disabled="working === 'saving' || working === 'choosing'" @click="close"><PostToolIcon name="close" /></button>
        </header>
        <div class="location-body">
          <p v-if="working === 'loading'" role="status">正在读取历史目录…</p>
          <template v-if="location">
            <div class="location-label">
              <strong>{{ changed ? '将保存到' : '当前目录' }}</strong>
              <span>{{ selected === null ? '随程序存放' : '自定义目录' }}</span>
            </div>
            <div class="location-path">
              <PostToolIcon name="folder" />
              <output aria-label="历史存储目录">{{ directory }}</output>
            </div>
            <div class="location-actions">
              <button type="button" class="btn btn-ghost btn-small" :disabled="!!working" @click="choose">选择目录…</button>
              <button v-if="selected !== null" type="button" class="btn btn-ghost btn-small" :disabled="!!working" @click="selected = null; error = ''">恢复默认目录</button>
            </div>
            <p>所有项目的发送历史和导入历史都保存在这里。更改目录时，已有历史会一起迁移。</p>
          </template>
          <p v-if="error" class="field-error" role="alert">{{ error }}</p>
          <button v-if="!location && error" type="button" class="btn btn-ghost btn-small" @click="load">重新读取</button>
        </div>
        <footer>
          <button type="button" class="btn btn-ghost btn-small" :disabled="working === 'saving' || working === 'choosing'" @click="close">取消</button>
          <button type="button" class="btn btn-primary btn-small" :disabled="!!working || !changed" @click="save">{{ working === 'saving' ? '正在迁移…' : '保存目录' }}</button>
        </footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.history-location-mask { z-index: 501; }
.history-location { width: min(464px, 100%); padding: 0; color: var(--ad-text); font-family: var(--ad-sans); }
.history-location header, .history-location footer { display: flex; align-items: center; gap: 8px; padding: 14px 20px; }
.history-location header { justify-content: space-between; border-bottom: 1px solid var(--ad-border); }
.history-location h2 { margin: 0; font: 600 calc(var(--ad-font) + 3px)/1.4 var(--ad-display); }
.close-location { display: grid; place-items: center; width: 28px; height: 28px; border-radius: var(--ad-radius-control); color: var(--ad-muted); }
.close-location:hover { background: var(--ad-hover); color: var(--ad-text); }
.history-location :deep(svg) { width: 16px; height: 16px; flex: none; }
.location-body { display: grid; gap: 12px; padding: 20px; min-width: 0; }
.location-body p { margin: 0; color: var(--ad-muted); font-size: var(--ad-font-sm); }
.location-body .field-error { color: var(--ad-error); }
.location-label, .location-actions { display: flex; align-items: center; gap: 8px; flex-wrap: wrap; }
.location-label { justify-content: space-between; }
.location-label span { color: var(--ad-muted); font-size: var(--ad-font-sm); }
.location-path { display: flex; align-items: flex-start; gap: 10px; padding: 12px; background: var(--ad-float-inset); border: 1px solid var(--ad-border); border-radius: var(--ad-radius-control); }
.location-path :deep(svg) { margin-top: 2px; color: var(--ad-muted); }
.location-path output { overflow-wrap: anywhere; font: var(--ad-font-sm)/1.55 var(--ad-mono); user-select: text; }
.history-location footer { justify-content: flex-end; border-top: 1px solid var(--ad-border); }
</style>
