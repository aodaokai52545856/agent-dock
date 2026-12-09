<script setup lang="ts">
import { ref } from 'vue'
import { MAX_HTML_ZOOM, MIN_HTML_ZOOM, type HtmlZoomCommand } from '../lib/htmlZoom'

defineProps<{
  title: string
  zoom?: number
  path: string
  updatedAt?: number
  characters: string
  loaded: boolean
  opening: boolean
  citing: boolean
  hasRelativePath: boolean
}>()

const view = defineModel<'rendered' | 'source'>('view', { required: true })
const maximized = defineModel<boolean>('maximized', { required: true })
const emit = defineEmits<{
  zoom: [command: HtmlZoomCommand]
  openBrowser: []
  copyPath: []
  copyText: []
  cite: [includeBody: boolean]
  close: []
}>()
const menu = ref<HTMLDetailsElement | null>(null)

function dismissMenu(restoreFocus = false) {
  if (!menu.value?.open) return
  menu.value.open = false
  if (restoreFocus) menu.value.querySelector('summary')?.focus()
}

function onMenuBlur(event: FocusEvent) {
  if (!menu.value?.contains(event.relatedTarget as Node | null)) dismissMenu()
}

function onMenuMouseDown(event: MouseEvent) {
  // WebKit can focus the dialog and dismiss the menu before the button receives its click.
  if (event.target instanceof Element && event.target.closest('button')) event.preventDefault()
}

function onMenuKey(event: KeyboardEvent) {
  if (event.key !== 'Escape' || !menu.value?.open) return
  event.preventDefault()
  event.stopPropagation()
  dismissMenu(true)
}
</script>

<template>
  <header class="html-bar">
    <h2 :title="path || title">{{ title }}</h2>
    <div class="html-tabs" role="tablist" aria-label="阅读模式">
      <button id="doc-rendered-tab" type="button" role="tab" :aria-selected="view === 'rendered'" aria-controls="doc-reading-content" @click="view = 'rendered'">阅读</button>
      <button id="doc-source-tab" type="button" role="tab" :aria-selected="view === 'source'" aria-controls="doc-reading-content" @click="view = 'source'">HTML 原文</button>
    </div>
    <div v-if="view === 'rendered' && zoom !== undefined" class="zoom-controls" role="group" aria-label="文档缩放">
      <button type="button" aria-label="缩小文档" title="缩小（Ctrl/⌘ −）" :disabled="zoom <= MIN_HTML_ZOOM" @click="emit('zoom', 'out')">−</button>
      <button type="button" class="zoom-value" :aria-label="`当前缩放 ${zoom}%，恢复到 100%`" title="恢复到 100%（Ctrl/⌘ 0）" @click="emit('zoom', 'reset')">{{ zoom }}%</button>
      <button type="button" aria-label="放大文档" title="放大（Ctrl/⌘ +）" :disabled="zoom >= MAX_HTML_ZOOM" @click="emit('zoom', 'in')">+</button>
    </div>
    <div class="html-tools">
      <button type="button" class="tool" title="用浏览器打开" aria-label="用浏览器打开" :disabled="!path || opening" @click="emit('openBrowser')">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M9 2h5v5m0-5L7 9M6 3H3a1 1 0 0 0-1 1v9a1 1 0 0 0 1 1h9a1 1 0 0 0 1-1v-3"/></svg>
        <span>用浏览器打开</span>
      </button>
      <button type="button" class="tool" title="复制完整文件路径" aria-label="复制路径" :disabled="!path" @click="emit('copyPath')">
        <svg viewBox="0 0 16 16" aria-hidden="true"><rect x="5" y="5" width="8" height="9" rx="1.4"/><path d="M10 3.5V3a1 1 0 0 0-1-1H3a1 1 0 0 0-1 1v7a1 1 0 0 0 1 1h.5"/></svg>
        <span>复制路径</span>
      </button>
      <details ref="menu" class="html-more" @focusout="onMenuBlur" @keydown="onMenuKey">
        <summary class="tool" aria-label="更多文档操作" title="更多文档操作">⋯</summary>
        <div class="ad-menu more-list" @mousedown="onMenuMouseDown" @click="dismissMenu(true)">
          <button type="button" class="ad-menu-item" :disabled="!loaded" @click="emit('copyText')">复制正文</button>
          <button v-if="hasRelativePath" type="button" class="ad-menu-item" :disabled="!loaded || citing" @click="emit('cite', false)">引用路径</button>
          <button type="button" class="ad-menu-item" :disabled="!loaded || citing" @click="emit('cite', true)">引用到当前终端</button>
          <div v-if="loaded" class="file-info">
            <span>{{ characters }} 字符</span>
            <time v-if="updatedAt">{{ new Date(updatedAt).toLocaleString() }}</time>
          </div>
        </div>
      </details>
      <button type="button" class="tool" :title="maximized ? '还原' : '全屏阅读'" :aria-label="maximized ? '还原' : '全屏阅读'" :aria-pressed="maximized" @click="maximized = !maximized">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path :d="maximized ? 'M2 6h4V2m8 8h-4v4' : 'M2 6V2h4m8 8v4h-4'"/></svg>
      </button>
      <button type="button" class="tool" aria-label="关闭" title="关闭" @click="emit('close')">
        <svg viewBox="0 0 16 16" aria-hidden="true"><path d="m4 4 8 8m0-8-8 8"/></svg>
      </button>
    </div>
  </header>
</template>

<style scoped>
.reader-mask .dialog > .html-bar {
  position: relative;
  z-index: 2;
  display: flex;
  flex-wrap: nowrap;
  align-items: center;
  gap: 14px;
  min-width: 0;
  min-height: 40px;
  padding: 0 10px 0 14px;
  border-bottom: 1px solid var(--doc-line);
}
.html-bar h2 {
  flex: 1;
  min-width: 0;
  margin: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  font-size: 13px;
  line-height: 20px;
  font-weight: 600;
}
.reader-mask .html-tabs { flex-shrink: 0; gap: 12px; }
.zoom-controls { display: flex; flex: none; align-items: center; padding: 1px; border: 1px solid var(--doc-line); border-radius: 5px; }
.zoom-controls button { min-width: 24px; height: 24px; padding: 0 3px; border-radius: 3px; color: var(--doc-muted); font-size: 15px; }
.zoom-controls .zoom-value { min-width: 44px; color: var(--doc-ink); font-size: 12px; font-variant-numeric: tabular-nums; }
.zoom-controls button:hover:enabled { background: var(--doc-tint); color: var(--doc-ink); }
.zoom-controls button:disabled { opacity: .4; }
.html-tools, .tool { display: flex; align-items: center; }
.html-tools { flex-shrink: 0; gap: 2px; }
.tool {
  justify-content: center;
  min-width: 28px;
  height: 28px;
  gap: 6px;
  padding: 0 6px;
  border-radius: 4px;
  color: var(--doc-muted);
  font-size: 12px;
  white-space: nowrap;
  cursor: pointer;
}
.tool:hover, .html-more[open] summary { background: var(--doc-tint); color: var(--doc-ink); }
.tool:disabled { opacity: .45; cursor: default; }
.tool svg { width: 15px; height: 15px; fill: none; stroke: currentColor; stroke-width: 1.5; stroke-linecap: round; stroke-linejoin: round; }
.html-more { position: relative; }
.html-more summary { list-style: none; font-size: 18px; }
.html-more summary::-webkit-details-marker { display: none; }
.more-list { position: absolute; top: calc(100% + 4px); right: 0; min-width: 164px; background: var(--ad-float-solid); }
.file-info { display: grid; gap: 2px; margin-top: 4px; padding: 6px 8px 2px; border-top: 1px solid var(--doc-line); color: var(--doc-muted); font-size: 11px; }
@container (max-width: 650px) {
  .reader-mask .dialog > .html-bar { gap: 8px; padding-inline: 6px; }
  .tool span { display: none; }
}
@container (max-width: 520px) {
  .reader-mask .dialog > .html-bar { gap: 4px; padding-inline: 4px; }
  .reader-mask .html-tabs { gap: 4px; }
  .html-tabs button { padding-inline: 3px; }
  .html-tools { gap: 0; }
  .tool { min-width: 24px; padding-inline: 3px; }
}
</style>
