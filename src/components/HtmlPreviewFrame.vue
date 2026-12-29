<script setup lang="ts">
import { computed, onBeforeUnmount, onMounted, ref, watch } from 'vue'
import * as api from '../lib/api'
import { isLocalDocAssetRef } from '../lib/docPreview'
import { lowerHtmlZoomLevel, MAX_HTML_ZOOM, MIN_HTML_ZOOM, stepHtmlZoom, supportsNativeFrameZoom, type HtmlZoomCommand } from '../lib/htmlZoom'

type ZoomAnchor = { x: number; y: number } | 'center' | null

const props = defineProps<{
  src: string
  title: string
  visible: boolean
  projectId?: string
  docPath?: string
}>()
const frame = ref<HTMLIFrameElement | null>(null)
const percent = ref(100)
const layoutPercent = ref(100)
const settledPercent = ref(100)
const nativeZoom = ref(false)
let requested = 100
let pointer: ZoomAnchor = null
let paintFrame = 0
let settleTimer = 0
let assetSeq = 0
const assetCache = new Map<string, Promise<string | null>>()

watch(
  () => [props.projectId, props.docPath, props.src],
  () => {
    assetSeq += 1
    assetCache.clear()
  }
)

function resolveAsset(assetRef: string): Promise<string | null> {
  if (!props.projectId || !props.docPath || !isLocalDocAssetRef(assetRef)) return Promise.resolve(null)
  const cached = assetCache.get(assetRef)
  if (cached) return cached
  const task = api
    .readSessionDocAsset(props.projectId, props.docPath, assetRef)
    .catch(() => null)
  assetCache.set(assetRef, task)
  return task
}

// Keep the laid-out surface while the gesture is moving. At rest its logical viewport
// matches the new scale, including media queries, fixed elements and the native scrollbars.
const frameStyle = computed(() => {
  const pagePercent = nativeZoom.value ? settledPercent.value : 100
  const size = `${100 * pagePercent / layoutPercent.value}%`
  const scale = percent.value / pagePercent
  return {
    width: size, height: size,
    zoom: nativeZoom.value ? pagePercent / 100 : undefined,
    transform: scale === 1 ? 'none' : `scale(${scale})`,
    willChange: percent.value === settledPercent.value ? undefined : 'transform'
  }
})

function paint() {
  paintFrame = 0
  const previous = percent.value
  const next = Math.round(requested)
  if (next === previous) return
  // On the way out, expose enough of the document to keep the whole viewport filled.
  if (next < layoutPercent.value) layoutPercent.value = lowerHtmlZoomLevel(next)
  percent.value = next
  if (pointer) {
    const viewport = frame.value?.parentElement
    const previousScale = previous / 100
    const x = pointer === 'center' ? (viewport?.clientWidth ?? 0) / 2 / previousScale : pointer.x
    const y = pointer === 'center' ? (viewport?.clientHeight ?? 0) / 2 / previousScale : pointer.y
    const delta = 1 - previous / next
    frame.value?.contentWindow?.postMessage({ type: 'ad-html-zoom-scroll', x: x * delta, y: y * delta }, '*')
  }
  window.clearTimeout(settleTimer)
  settleTimer = window.setTimeout(() => {
    layoutPercent.value = next
    settledPercent.value = next
  }, 140)
}

function requestZoom(value: number, anchor: ZoomAnchor) {
  requested = Math.min(MAX_HTML_ZOOM, Math.max(MIN_HTML_ZOOM, value))
  pointer = anchor
  if (!paintFrame && Math.round(requested) !== percent.value) paintFrame = requestAnimationFrame(paint)
}

function command(action: HtmlZoomCommand) {
  requestZoom(stepHtmlZoom(requested, action), null)
}

function onFrameMessage(event: MessageEvent) {
  if (event.source !== frame.value?.contentWindow || event.origin !== 'null') return
  const data = event.data
  if (data?.type === 'ad-html-asset' && typeof data.ref === 'string') {
    const seq = assetSeq
    const ref = data.ref
    void resolveAsset(ref).then(dataUrl => {
      if (seq !== assetSeq) return
      frame.value?.contentWindow?.postMessage({ type: 'ad-html-asset-result', ref, dataUrl }, '*')
    })
    return
  }
  if (!props.visible || data?.type !== 'ad-html-zoom') return
  const anchor = Number.isFinite(data.x) && Number.isFinite(data.y) ? { x: data.x, y: data.y } : null
  if (data.action === 'in' || data.action === 'out' || data.action === 'reset') {
    requestZoom(stepHtmlZoom(requested, data.action), anchor)
  } else if (data.action === 'pinch' && Number.isFinite(data.factor) && data.factor > 0) {
    requestZoom(requested * data.factor, anchor ?? 'center')
  }
}

onMounted(() => {
  nativeZoom.value = supportsNativeFrameZoom()
  window.addEventListener('message', onFrameMessage)
})
onBeforeUnmount(() => {
  assetSeq += 1
  assetCache.clear()
  window.removeEventListener('message', onFrameMessage)
  cancelAnimationFrame(paintFrame)
  window.clearTimeout(settleTimer)
})

defineExpose({ percent, command })
</script>

<template>
  <div v-show="visible" class="html-viewport">
    <iframe ref="frame" class="html-preview" :style="frameStyle" sandbox="allow-scripts"
      referrerpolicy="no-referrer" :src="src" :title="title" />
  </div>
</template>

<style scoped>
.html-viewport { position: absolute; inset: 0; overflow: hidden; overflow: clip; background: white; }
.html-preview { display: block; max-width: none; max-height: none; border: 0; background: white; transform-origin: top left; }
</style>
