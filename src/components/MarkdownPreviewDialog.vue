<script setup lang="ts">
import { computed, nextTick, onBeforeUnmount, ref, watch } from 'vue'
import '../styles/document-reader.css'
import * as api from '../lib/api'
import {
  DOC_PREVIEW_EDGES,
  docFileFormat,
  htmlPreviewUrl,
  isLocalDocAssetRef,
  loadDocPreviewSize,
  nextDocPreviewSize,
  saveDocPreviewSize,
  type DocPreviewEdge,
  type DocPreviewSize
} from '../lib/docPreview'
import { renderMarkdown } from '../lib/markdown'
import { htmlZoomShortcut } from '../lib/htmlZoom'
import { disposeMermaidDiagrams, pageMermaidTheme, paintMermaidDiagrams } from '../lib/mermaidRender'
import { formatCiteBlock } from '../lib/sessionCite'
import { showToast, store } from '../lib/store'
import type { SessionDoc, SessionDocBody, ToolId } from '../lib/types'
import HtmlReaderToolbar from './HtmlReaderToolbar.vue'
import HtmlPreviewFrame from './HtmlPreviewFrame.vue'

const props = defineProps<{
  open: boolean
  projectId: string
  doc: SessionDoc | null
  toolId: ToolId
  sessionTitle: string
}>()

const emit = defineEmits<{
  close: []
}>()

const body = ref<SessionDocBody | null>(null)
const loading = ref(false)
const error = ref('')
const citing = ref(false)
const openingBrowser = ref(false)
const previewUrl = ref('')
const htmlFrame = ref<InstanceType<typeof HtmlPreviewFrame> | null>(null)
const dialogRef = ref<HTMLElement | null>(null)
const mdRef = ref<HTMLElement | null>(null)
const scrollRef = ref<HTMLElement | null>(null)
const size = ref<DocPreviewSize>(loadDocPreviewSize())
const manuallySized = ref(false)
const maximized = ref(false)
const view = ref<'rendered' | 'source'>('rendered')
const outline = ref<{ id: string; text: string; level: number }[]>([])
const outlineOpen = ref(window.innerWidth >= 1000)
const activeHeading = ref('')
const compact = ref(true)
let loadSeq = 0
let paintSeq = 0
let resizing: {
  edge: DocPreviewEdge
  startX: number
  startY: number
  start: DocPreviewSize
  pointerId: number
  target: HTMLElement
} | null = null

const isHtmlDocument = computed(() => docFileFormat(props.doc?.path || '') === 'HTML')
const filePath = computed(() => body.value?.path || props.doc?.path || '')
const html = computed(() => (body.value && !isHtmlDocument.value ? renderMarkdown(body.value.text) : ''))
const markdownLayout = computed(() => {
  if (/<(?:table|figure|img)\b/i.test(html.value)) return 'wide'
  return (body.value?.text.trim().length ?? 0) <= 360 ? 'brief' : 'prose'
})
const dialogStyle = computed(() => {
  if (maximized.value) return undefined
  const width = size.value.w + 'px'
  const height = size.value.h + 'px'
  if (isHtmlDocument.value || manuallySized.value) return { width, height }
  return { '--reader-width': width, '--reader-height': height }
})
const characterCount = computed(() => body.value?.text.replace(/\s/g, '').length.toLocaleString() || '0')
const updatedAt = computed(() => props.doc?.updatedAt ? new Date(props.doc.updatedAt) : null)
const dateFormat = new Intl.DateTimeFormat('zh-CN', {
  year: 'numeric', month: '2-digit', day: '2-digit', hour: '2-digit', minute: '2-digit'
})

watch(
  () => [props.open, props.doc?.path, props.projectId],
  () => {
    previewUrl.value = ''
    openingBrowser.value = false
    if (!props.open || !props.doc) {
      loadSeq += 1
      paintSeq += 1
      body.value = null
      error.value = ''
      loading.value = false
      maximized.value = false
      outline.value = []
      activeHeading.value = ''
      return
    }
    view.value = 'rendered'
    manuallySized.value = false
    maximized.value = isHtmlDocument.value
    body.value = null
    outline.value = []
    activeHeading.value = ''
    size.value = loadDocPreviewSize(window.innerWidth, window.innerHeight)
    void load()
  },
  { immediate: true }
)

watch(
  () => [props.open, html.value, view.value, store.settings.uiTheme] as const,
  async () => {
    const seq = ++paintSeq
    if (mdRef.value) disposeMermaidDiagrams(mdRef.value)
    if (!props.open || !html.value || view.value !== 'rendered') return
    await nextTick()
    if (seq !== paintSeq || !mdRef.value) return
    if (!outline.value.length) outlineOpen.value = (dialogRef.value?.clientWidth ?? 0) > 760
    outline.value = Array.from(mdRef.value.querySelectorAll<HTMLElement>('h1, h2, h3')).map((heading, index) => {
      heading.id = `ad-doc-heading-${index}`
      return { id: heading.id, text: heading.textContent || '', level: Number(heading.tagName[1]) }
    })
    updateActiveHeading()
    if (filePath.value) void resolveMarkdownImages(mdRef.value, props.projectId, filePath.value, seq)
    try {
      await paintMermaidDiagrams(mdRef.value, pageMermaidTheme())
      if (seq === paintSeq) updateActiveHeading()
    } catch {
      if (seq === paintSeq) showToast('图表加载失败，可切换 Markdown 原文查看')
    }
  }
)

async function resolveMarkdownImages(container: HTMLElement, projectId: string, docPath: string, seq: number) {
  const imgs = Array.from(container.querySelectorAll<HTMLImageElement>('img[src]'))
  const cache = new Map<string, Promise<string | null>>()
  await Promise.all(
    imgs.map(async img => {
      const raw = img.getAttribute('src')
      if (!raw || !isLocalDocAssetRef(raw)) return
      let task = cache.get(raw)
      if (!task) {
        task = api.readSessionDocAsset(projectId, docPath, raw).catch(() => null)
        cache.set(raw, task)
      }
      const dataUrl = await task
      if (seq === paintSeq && dataUrl && img.isConnected) img.src = dataUrl
    })
  )
}

function updateActiveHeading() {
  if (!scrollRef.value || !mdRef.value) return
  const top = scrollRef.value.getBoundingClientRect().top + 48
  let current = outline.value[0]?.id || ''
  for (const item of outline.value) {
    const heading = mdRef.value.querySelector<HTMLElement>(`#${item.id}`)
    if (heading && heading.getBoundingClientRect().top <= top) current = item.id
  }
  activeHeading.value = current
}

function goToHeading(id: string) {
  activeHeading.value = id
  const reducedMotion = window.matchMedia('(prefers-reduced-motion: reduce)').matches
  mdRef.value?.querySelector<HTMLElement>(`#${id}`)?.scrollIntoView({ behavior: reducedMotion ? 'instant' : 'smooth', block: 'start' })
  if ((scrollRef.value?.parentElement?.clientWidth ?? Infinity) <= 760) outlineOpen.value = false
}

function onTabKey(event: KeyboardEvent) {
  const tabs = (event.currentTarget as HTMLElement).querySelectorAll<HTMLButtonElement>('[role="tab"]')
  const selected = view.value === 'rendered' ? 0 : 1
  let index: number
  switch (event.key) {
    case 'ArrowLeft':
    case 'ArrowRight': index = 1 - selected; break
    case 'Home': index = 0; break
    case 'End': index = 1; break
    default: return
  }
  event.preventDefault()
  tabs[index].focus()
  view.value = index === 0 ? 'rendered' : 'source'
}

function onReaderZoomKey(event: KeyboardEvent) {
  if (!htmlFrame.value || view.value !== 'rendered') return
  const command = htmlZoomShortcut(event)
  if (!command) return
  event.preventDefault()
  htmlFrame.value.command(command)
}

async function load() {
  if (!props.doc) return
  const seq = ++loadSeq
  loading.value = true
  error.value = ''
  try {
    const next = await api.readSessionDoc(props.projectId, props.doc.path)
    if (seq !== loadSeq) return
    if (isHtmlDocument.value && next.text.trim()) {
      const url = await htmlPreviewUrl(next.text)
      if (seq !== loadSeq) return
      previewUrl.value = url
    }
    body.value = next
  } catch (err) {
    if (seq !== loadSeq) return
    error.value = err instanceof Error ? err.message : String(err)
    body.value = null
  } finally {
    if (seq === loadSeq) loading.value = false
  }
}

async function copyText() {
  const text = body.value?.text
  if (!text) return
  showToast(await api.clipboardWrite(text) ? '已复制文档' : '复制失败，请手动选择文本')
}

async function copyPath() {
  if (!filePath.value) return
  showToast(await api.clipboardWrite(filePath.value) ? '已复制完整文件路径' : '复制路径失败，请重试')
}

async function openInBrowser() {
  if (!props.doc || openingBrowser.value) return
  const seq = loadSeq
  openingBrowser.value = true
  try {
    await api.openSessionHtml(props.projectId, filePath.value)
  } catch (err) {
    if (seq === loadSeq) showToast(err instanceof Error ? err.message : String(err))
  } finally {
    if (seq === loadSeq) openingBrowser.value = false
  }
}

function citePayload(includeBody: boolean) {
  return formatCiteBlock({
    toolId: props.toolId,
    sessionTitle: props.sessionTitle,
    relPath: body.value?.relPath ?? props.doc?.relPath,
    body: includeBody ? body.value?.text : null
  })
}

async function cite(includeBody: boolean) {
  if (!store.activePtyId) {
    showToast('先打开目标会话')
    return
  }
  citing.value = true
  try {
    await api.writeSessionText(store.activePtyId, citePayload(includeBody))
    showToast('已写入当前终端，未发送')
    emit('close')
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err))
  } finally {
    citing.value = false
  }
}

function onResizeMove(event: PointerEvent) {
  if (!resizing || event.pointerId !== resizing.pointerId) return
  manuallySized.value = true
  size.value = nextDocPreviewSize(
    resizing.start,
    resizing.edge,
    event.clientX - resizing.startX,
    event.clientY - resizing.startY,
    window.innerWidth,
    window.innerHeight,
    isHtmlDocument.value ? undefined : { w: 320, h: 144 }
  )
}

function onResizeUp(event: PointerEvent) {
  if (!resizing || event.pointerId !== resizing.pointerId) return
  const { target, pointerId } = resizing
  resizing = null
  document.documentElement.classList.remove('ad-resizing')
  target.removeEventListener('pointermove', onResizeMove)
  target.removeEventListener('pointerup', onResizeUp)
  target.removeEventListener('pointercancel', onResizeUp)
  if (target.hasPointerCapture(pointerId)) target.releasePointerCapture(pointerId)
  if (manuallySized.value && (isHtmlDocument.value || markdownLayout.value !== 'brief')) saveDocPreviewSize(size.value)
}

function beginResize(edge: DocPreviewEdge, event: PointerEvent) {
  if (event.button !== 0 || !dialogRef.value) return
  event.preventDefault()
  event.stopPropagation()
  const target = event.currentTarget as HTMLElement
  resizing = {
    edge,
    startX: event.clientX,
    startY: event.clientY,
    start: { w: dialogRef.value.offsetWidth, h: dialogRef.value.offsetHeight },
    pointerId: event.pointerId,
    target
  }
  document.documentElement.classList.add('ad-resizing')
  target.setPointerCapture(event.pointerId)
  target.addEventListener('pointermove', onResizeMove)
  target.addEventListener('pointerup', onResizeUp)
  target.addEventListener('pointercancel', onResizeUp)
}

onBeforeUnmount(() => {
  paintSeq += 1
  if (mdRef.value) disposeMermaidDiagrams(mdRef.value)
  if (!resizing) return
  document.documentElement.classList.remove('ad-resizing')
  resizing.target.removeEventListener('pointermove', onResizeMove)
  resizing.target.removeEventListener('pointerup', onResizeUp)
  resizing.target.removeEventListener('pointercancel', onResizeUp)
  resizing = null
})
</script>

<template>
  <div v-if="open" class="ad-mask reader-mask" :class="[isHtmlDocument ? 'html-reader' : 'markdown-reader', { maximized }]" @click.self="emit('close')">
    <div
      ref="dialogRef"
      class="ad-dialog dialog"
      v-modal="() => emit('close')"
      role="dialog"
      aria-modal="true"
      aria-label="文档阅读"
      :data-density="compact ? 'compact' : 'comfortable'"
      :data-layout="isHtmlDocument ? undefined : markdownLayout"
      :style="dialogStyle"
      @keydown.capture="onReaderZoomKey"
    >
      <HtmlReaderToolbar
        v-if="isHtmlDocument"
        v-model:view="view" v-model:maximized="maximized"
        :title="doc?.title || body?.title || 'HTML 文档'" :path="filePath"
        :zoom="htmlFrame?.percent" @zoom="htmlFrame?.command($event)"
        :updated-at="doc?.updatedAt" :characters="characterCount" :loaded="!!body"
        :opening="openingBrowser" :citing="citing" :has-relative-path="!!(body?.relPath || doc?.relPath)"
        @open-browser="openInBrowser" @copy-path="copyPath" @copy-text="copyText" @cite="cite" @close="emit('close')"
      />
      <header v-else class="note-toolbar">
        <div class="note-heading">
          <svg class="note-symbol" aria-hidden="true" viewBox="0 0 24 24"><path d="M6 3.5h11a1.5 1.5 0 0 1 1.5 1.5v14a1.5 1.5 0 0 1-1.5 1.5H6a1.5 1.5 0 0 1-1.5-1.5V5A1.5 1.5 0 0 1 6 3.5Z M8.5 3.5v17 M11.5 8h4 M11.5 11h3"/></svg>
          <div>
            <span class="note-kind" :title="doc?.kind === 'summary' ? sessionTitle : filePath">{{ doc?.kind === 'summary' ? '会话总结' : (body?.relPath || doc?.relPath || 'Markdown 文档') }}</span>
            <h2 :title="doc?.title || body?.title">{{ doc?.title || body?.title || '文档' }}</h2>
          </div>
        </div>
        <div v-if="view === 'rendered' && body?.text.trim()" class="note-tools">
          <button v-if="outline.length > 1" type="button" aria-label="目录" title="显示或收起目录" :aria-expanded="outlineOpen" aria-controls="doc-outline" @click="outlineOpen = !outlineOpen">
            <svg aria-hidden="true" viewBox="0 0 20 20"><path d="M3 4.5h14v11H3z M7.5 4.5v11"/></svg>
          </button>
          <button type="button" aria-label="紧凑" title="紧凑排版" :aria-pressed="compact" @click="compact = !compact">
            <svg aria-hidden="true" viewBox="0 0 20 20"><path d="M3.5 5h13 M3.5 8.5h9 M3.5 12h13 M3.5 15.5h9"/></svg>
          </button>
        </div>
        <div class="note-tabs" role="tablist" aria-label="阅读模式" @keydown="onTabKey">
          <button id="doc-rendered-tab" type="button" role="tab" :tabindex="view === 'rendered' ? 0 : -1" :aria-selected="view === 'rendered'" aria-controls="doc-reading-content" @click="view = 'rendered'">阅读</button>
          <button id="doc-source-tab" type="button" role="tab" aria-label="Markdown 原文" title="Markdown 原文" :tabindex="view === 'source' ? 0 : -1" :aria-selected="view === 'source'" aria-controls="doc-reading-content" @click="view = 'source'">原文</button>
        </div>
        <div class="note-tools">
          <button type="button" :title="maximized ? '还原' : '全屏阅读'" :aria-label="maximized ? '还原' : '全屏阅读'" :aria-pressed="maximized" @click="maximized = !maximized">
            <svg aria-hidden="true" viewBox="0 0 20 20"><path :d="maximized ? 'M3 8h5V3m9 9h-5v5' : 'M3 8V3h5m9 9v5h-5'"/></svg>
          </button>
          <button type="button" aria-label="关闭" title="关闭" @click="emit('close')"><svg aria-hidden="true" viewBox="0 0 20 20"><path d="m5 5 10 10m0-10L5 15"/></svg></button>
        </div>
      </header>
      <div v-if="loading" class="state muted" role="status">正在打开文档…</div>
      <div v-else-if="error" class="state">
        <p>{{ error }}</p>
        <button type="button" class="btn btn-ghost btn-small" @click="load">重试</button>
      </div>
      <div v-else-if="body && !body.text.trim()" class="state muted">这份文档暂无内容。</div>
      <div v-else id="doc-reading-content" class="reading" role="tabpanel" :aria-labelledby="view === 'rendered' ? 'doc-rendered-tab' : 'doc-source-tab'">
        <nav v-if="view === 'rendered' && outline.length > 1 && outlineOpen" id="doc-outline" class="outline" aria-label="文档目录">
          <h3>目录 <span>{{ outline.length }}</span></h3>
          <button v-for="item in outline" :key="item.id" type="button" :class="[`level-${item.level}`, { active: activeHeading === item.id }]" :aria-current="activeHeading === item.id ? 'location' : undefined" :title="item.text" @click="goToHeading(item.id)">{{ item.text }}</button>
        </nav>
        <HtmlPreviewFrame v-if="isHtmlDocument && previewUrl" ref="htmlFrame" :key="doc?.path"
          :src="previewUrl" :visible="view === 'rendered'" :title="doc?.title || 'HTML 文档'"
          :project-id="projectId" :doc-path="filePath" />
        <div v-if="!isHtmlDocument || view === 'source'" ref="scrollRef" class="reading-scroll" @scroll.passive="updateActiveHeading"><article v-if="view === 'rendered'" ref="mdRef" class="md" v-html="html" /><pre v-else class="source">{{ body?.text }}</pre></div>
      </div>

      <footer v-if="!isHtmlDocument" class="actions">
        <div class="reading-meta">
          <time v-if="updatedAt" :datetime="updatedAt.toISOString()" :title="updatedAt.toLocaleString()">{{ dateFormat.format(updatedAt) }}</time>
          <span v-if="body">{{ characterCount }} 字符</span>
        </div>
        <button type="button" class="btn btn-ghost" :disabled="!body" @click="copyText">
          <svg aria-hidden="true" viewBox="0 0 16 16"><rect x="5.5" y="5.5" width="7.5" height="8" rx="1.5"/><path d="M10.5 3.5V3A1 1 0 0 0 9.5 2H3a1 1 0 0 0-1 1v6.5a1 1 0 0 0 1 1h.5"/></svg>复制
        </button>
        <button
          v-if="body?.relPath || doc?.relPath"
          type="button"
          class="btn btn-ghost"
          :disabled="citing || !body"
          @click="cite(false)"
        >
          引用路径
        </button>
        <button type="button" class="btn btn-primary" :disabled="citing || !body" @click="cite(true)">
          <svg aria-hidden="true" viewBox="0 0 16 16"><path d="m2.5 4.5 3.5 3.5-3.5 3.5 M8 11.5h5.5"/></svg>
          {{ citing ? '写入中…' : '引用到当前终端' }}
        </button>
      </footer>

      <span
        v-for="edge in maximized ? [] : DOC_PREVIEW_EDGES"
        :key="edge"
        class="grip"
        :class="edge"
        :title="edge === 'se' ? '拖动调整大小' : undefined"
        @pointerdown="beginResize(edge, $event)"
      />
    </div>
  </div>
</template>

<style scoped>
.grip {
  position: absolute;
  z-index: 2;
  touch-action: none;
}

.grip.n,
.grip.s {
  left: 12px;
  right: 12px;
  height: 6px;
  cursor: ns-resize;
}

.grip.n {
  top: 0;
}

.grip.s {
  bottom: 0;
}

.grip.e,
.grip.w {
  top: 12px;
  bottom: 12px;
  width: 6px;
  cursor: ew-resize;
}

.grip.e {
  right: 0;
}

.grip.w {
  left: 0;
}

.grip.ne,
.grip.nw,
.grip.se,
.grip.sw {
  width: 12px;
  height: 12px;
}

.grip.ne {
  top: 0;
  right: 0;
  cursor: nesw-resize;
}

.grip.nw {
  top: 0;
  left: 0;
  cursor: nwse-resize;
}

.grip.se {
  right: 0;
  bottom: 0;
  cursor: nwse-resize;
}

.grip.sw {
  left: 0;
  bottom: 0;
  cursor: nesw-resize;
}

.grip.se::after {
  content: '';
  position: absolute;
  right: 4px;
  bottom: 4px;
  width: 8px;
  height: 8px;
  border-right: 2px solid var(--ad-muted);
  border-bottom: 2px solid var(--ad-muted);
  pointer-events: none;
}
.markdown-reader .grip.se::after {
  border-width: 0 1px 1px 0;
  opacity: .45;
}
</style>
