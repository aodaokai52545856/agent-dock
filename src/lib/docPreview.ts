import { htmlZoomInput } from './htmlZoom.ts'

export const DOC_PREVIEW_SIZE_KEY = 'ad-doc-preview-size'
export const DOC_PREVIEW_MIN_W = 720
export const DOC_PREVIEW_MIN_H = 420
export const DOC_PREVIEW_DEFAULT_W = 1440
export const DOC_PREVIEW_DEFAULT_H = 880

export type DocPreviewSize = { w: number; h: number }
export type DocPreviewEdge = 'n' | 's' | 'e' | 'w' | 'ne' | 'nw' | 'se' | 'sw'

export const DOC_PREVIEW_EDGES: DocPreviewEdge[] = ['n', 's', 'e', 'w', 'ne', 'nw', 'se', 'sw']

export function docFileFormat(path: string) {
  if (/\.html?$/i.test(path)) return 'HTML'
  if (/\.(?:md|markdown)$/i.test(path)) return 'MD'
  return null
}

export function isLocalDocAssetRef(raw: string | null | undefined): boolean {
  const value = (raw || '').trim()
  if (!value || value.startsWith('#') || value.startsWith('//')) return false
  if (/^file:\/\//i.test(value)) return true
  return !/^(?:data|blob|https?|javascript|about|mailto|tel):/i.test(value)
}

// Resolve local relative/file image URLs inside the opaque data: iframe by asking the
// parent reader to load authorized sibling/project images as data:image/* URIs.
export const htmlAssetBridge = `<script>
(() => {
  const cache = new Map()
  const pending = new Map()
  const latestRef = new WeakMap()
  const desc = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, 'src')

  function isLocalRef(raw) {
    const value = String(raw || '').trim()
    if (!value || value.startsWith('#') || value.startsWith('//')) return false
    if (/^file:\\/\\//i.test(value)) return true
    return !/^(?:data|blob|https?|javascript|about|mailto|tel):/i.test(value)
  }

  function applyResolved(img, url) {
    if (!url || !desc?.set) return
    desc.set.call(img, url)
  }

  function requestAsset(img, raw) {
    const ref = String(raw || '').trim()
    if (!isLocalRef(ref)) {
      latestRef.delete(img)
      return false
    }
    latestRef.set(img, ref)
    if (cache.has(ref)) {
      applyResolved(img, cache.get(ref))
      return true
    }
    let waiters = pending.get(ref)
    if (!waiters) {
      waiters = new Set()
      pending.set(ref, waiters)
      parent.postMessage({ type: 'ad-html-asset', ref }, '*')
    }
    waiters.add(img)
    return true
  }

  if (desc?.set && desc?.get) {
    Object.defineProperty(HTMLImageElement.prototype, 'src', {
      configurable: true,
      enumerable: desc.enumerable,
      get() { return desc.get.call(this) },
      set(val) {
        if (!requestAsset(this, val)) desc.set.call(this, val)
      }
    })
  }

  function inspectImg(img) {
    const attr = img.getAttribute('src')
    if (isLocalRef(attr)) requestAsset(img, attr)
  }

  function scan(node) {
    if (!node || node.nodeType !== 1) return
    if (node.tagName === 'IMG') inspectImg(node)
    if (node.querySelectorAll) {
      for (const img of node.querySelectorAll('img[src]')) inspectImg(img)
    }
  }

  const observer = new MutationObserver(records => {
    for (const record of records) {
      if (record.type === 'attributes') {
        if (record.target?.nodeType === 1 && record.target.tagName === 'IMG') inspectImg(record.target)
      } else {
        for (const added of record.addedNodes) scan(added)
      }
    }
  })
  observer.observe(document.documentElement, {
    subtree: true,
    childList: true,
    attributes: true,
    attributeFilter: ['src']
  })
  document.addEventListener('DOMContentLoaded', () => scan(document.documentElement), { once: true })

  window.addEventListener('message', event => {
    const msg = event.data
    if (event.source !== parent || msg?.type !== 'ad-html-asset-result' || typeof msg.ref !== 'string') return
    const url = typeof msg.dataUrl === 'string' && msg.dataUrl.startsWith('data:image/') ? msg.dataUrl : null
    cache.set(msg.ref, url)
    const waiters = pending.get(msg.ref)
    pending.delete(msg.ref)
    if (!waiters || !url) return
    for (const img of waiters) {
      if (latestRef.get(img) === msg.ref) applyResolved(img, url)
    }
  })
})()
</script>`

// A data document has its own opaque origin and resolves fragment links inside the report.
// Place the policy before the reader controls and the report's own inline scripts.
export function htmlPreviewUrl(text: string): Promise<string> {
  const policy = "default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; font-src data:; base-uri 'none'; form-action 'none'"
  const header = `<!doctype html><meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="${policy}">`
  return new Promise((resolve, reject) => {
    const reader = new FileReader()
    reader.onload = () => resolve(reader.result as string)
    reader.onerror = () => reject(new Error('无法加载 HTML 预览。'))
    reader.readAsDataURL(new Blob([header, htmlZoomInput, htmlAssetBridge, text], { type: 'text/html;charset=utf-8' }))
  })
}

export function clampDocPreviewSize(
  w: number,
  h: number,
  viewW = 1280,
  viewH = 800,
  minimum: DocPreviewSize = { w: DOC_PREVIEW_MIN_W, h: DOC_PREVIEW_MIN_H }
): DocPreviewSize {
  const maxW = Math.max(320, Math.round(viewW) - 48)
  const maxH = Math.max(240, Math.round(viewH) - 48)
  const minW = Math.min(minimum.w, maxW)
  const minH = Math.min(minimum.h, maxH)
  const width = Number.isFinite(w) ? Math.round(w) : DOC_PREVIEW_DEFAULT_W
  const height = Number.isFinite(h) ? Math.round(h) : DOC_PREVIEW_DEFAULT_H
  return {
    w: Math.min(maxW, Math.max(minW, width)),
    h: Math.min(maxH, Math.max(minH, height))
  }
}

export function parseDocPreviewSize(
  raw: string | null,
  viewW?: number,
  viewH?: number
): DocPreviewSize {
  if (!raw) {
    return clampDocPreviewSize(DOC_PREVIEW_DEFAULT_W, DOC_PREVIEW_DEFAULT_H, viewW, viewH)
  }
  try {
    const parsed = JSON.parse(raw) as { w?: unknown; h?: unknown }
    return clampDocPreviewSize(Number(parsed.w), Number(parsed.h), viewW, viewH)
  } catch {
    return clampDocPreviewSize(DOC_PREVIEW_DEFAULT_W, DOC_PREVIEW_DEFAULT_H, viewW, viewH)
  }
}

export function nextDocPreviewSize(
  start: DocPreviewSize,
  edge: DocPreviewEdge,
  dx: number,
  dy: number,
  viewW?: number,
  viewH?: number,
  minimum?: DocPreviewSize
) {
  let w = start.w
  let h = start.h
  if (edge.includes('e')) w = start.w + dx
  if (edge.includes('w')) w = start.w - dx
  if (edge.includes('s')) h = start.h + dy
  if (edge.includes('n')) h = start.h - dy
  return clampDocPreviewSize(w, h, viewW, viewH, minimum)
}

export function loadDocPreviewSize(viewW?: number, viewH?: number): DocPreviewSize {
  if (typeof localStorage === 'undefined') {
    return clampDocPreviewSize(DOC_PREVIEW_DEFAULT_W, DOC_PREVIEW_DEFAULT_H, viewW, viewH)
  }
  return parseDocPreviewSize(localStorage.getItem(DOC_PREVIEW_SIZE_KEY), viewW, viewH)
}

export function saveDocPreviewSize(size: DocPreviewSize) {
  if (typeof localStorage === 'undefined') return
  localStorage.setItem(DOC_PREVIEW_SIZE_KEY, JSON.stringify({ w: size.w, h: size.h }))
}
