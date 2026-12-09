export const HTML_ZOOM_LEVELS: readonly number[] = [25, 33, 50, 67, 75, 80, 90, 100, 110, 125, 150, 175, 200, 250, 300, 400, 500]
export const MIN_HTML_ZOOM = HTML_ZOOM_LEVELS[0]
export const MAX_HTML_ZOOM = HTML_ZOOM_LEVELS[HTML_ZOOM_LEVELS.length - 1]
export type HtmlZoomCommand = 'in' | 'out' | 'reset'

const shortcuts: Readonly<Record<string, HtmlZoomCommand | undefined>> = {
  '+': 'in', '=': 'in', '-': 'out', '0': 'reset'
}

export function htmlZoomShortcut(event: KeyboardEvent) {
  if (!(event.ctrlKey || event.metaKey) || event.altKey || event.isComposing) return
  return shortcuts[event.key]
}

export function lowerHtmlZoomLevel(percent: number) {
  let lower = MIN_HTML_ZOOM
  for (const level of HTML_ZOOM_LEVELS) {
    if (level > percent) break
    lower = level
  }
  return lower
}

export function stepHtmlZoom(percent: number, command: HtmlZoomCommand) {
  if (command === 'reset') return 100
  const shown = Math.round(percent)
  if (command === 'out') return lowerHtmlZoomLevel(shown - 1)
  return HTML_ZOOM_LEVELS.find(level => level > shown) ?? MAX_HTML_ZOOM
}

let nativeFrameZoom: boolean | undefined

// Some WebKit versions accept CSS zoom on an iframe but only size its box.
// A blank frame's pixel ratio tells us whether the engine also zooms the embedded page.
export function supportsNativeFrameZoom() {
  if (nativeFrameZoom !== undefined) return nativeFrameZoom
  const probe = document.createElement('iframe')
  probe.style.cssText = 'position:fixed;visibility:hidden;width:8px;height:8px;border:0;zoom:2'
  document.body.append(probe)
  try {
    probe.getBoundingClientRect() // The engine propagates frame zoom during layout.
    const ratio = probe.contentWindow?.devicePixelRatio ?? 0
    nativeFrameZoom = Math.abs(ratio / window.devicePixelRatio - 2) < 0.01
    return nativeFrameZoom
  } finally {
    probe.remove()
  }
}

// The opaque report frame only forwards input. The reader owns the zoom level and the frame's size.
export const htmlZoomInput = `<script>
(() => {
  const options = { capture: true, passive: false }
  const shortcuts = ${JSON.stringify(shortcuts)}
  const notch = 40
  let wheelTravel = 0
  let lastWheel = 0
  let pinchScale = 0

  function send(action, event, factor) {
    parent.postMessage({ type: 'ad-html-zoom', action, factor, x: event.clientX, y: event.clientY }, '*')
  }

  window.addEventListener('wheel', event => {
    if (!(event.ctrlKey || event.metaKey)) return
    const pixels = event.deltaMode === 0
    const delta = event.deltaY
    if (!delta) return
    event.preventDefault()
    if (pinchScale) return
    const direction = Math.sign(delta)
    if (event.timeStamp - lastWheel > 180 || direction !== Math.sign(wheelTravel)) wheelTravel = 0
    lastWheel = event.timeStamp
    // One wheel notch advances one preset. Accumulate the smaller deltas from precision touchpads.
    const travel = pixels ? Math.min(notch, Math.abs(delta)) : notch
    wheelTravel += direction * travel
    if (Math.abs(wheelTravel) < notch) return
    wheelTravel -= direction * notch
    send(direction < 0 ? 'in' : 'out', event)
  }, options)

  window.addEventListener('keydown', event => {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.isComposing || !shortcuts[event.key]) return
    event.preventDefault()
    send(shortcuts[event.key], event)
  }, options)

  window.addEventListener('gesturestart', event => {
    event.preventDefault()
    pinchScale = 1
  }, options)
  window.addEventListener('gesturechange', event => {
    if (!pinchScale || !Number.isFinite(event.scale) || event.scale <= 0) return
    event.preventDefault()
    send('pinch', event, event.scale / pinchScale)
    pinchScale = event.scale
  }, options)
  window.addEventListener('gestureend', event => {
    event.preventDefault()
    pinchScale = 0
  }, options)

  window.addEventListener('message', event => {
    const move = event.data
    if (event.source === parent && move?.type === 'ad-html-zoom-scroll' && Number.isFinite(move.x) && Number.isFinite(move.y)) {
      window.scrollBy({ left: move.x, top: move.y, behavior: 'instant' })
    }
  })
})()
</script>`
