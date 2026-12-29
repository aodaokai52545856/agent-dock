import assert from 'node:assert/strict'
import { HTML_ZOOM_LEVELS, lowerHtmlZoomLevel, stepHtmlZoom } from './htmlZoom.ts'
import {
  DOC_PREVIEW_DEFAULT_H,
  DOC_PREVIEW_DEFAULT_W,
  clampDocPreviewSize,
  docFileFormat,
  htmlAssetBridge,
  isLocalDocAssetRef,
  nextDocPreviewSize,
  parseDocPreviewSize
} from './docPreview.ts'

function test(name: string, fn: () => void) {
  fn()
  console.log(`ok ${name}`)
}

test('uses the file extension for format badges and the HTML reader', () => {
  assert.equal(docFileFormat('C:\\项目\\报告 #50%.HTM'), 'HTML')
  assert.equal(docFileFormat('/tmp/spec.html'), 'HTML')
  assert.equal(docFileFormat('/docs.html/AGENTS.Md'), 'MD')
  assert.equal(docFileFormat('notes.markdown'), 'MD')
  assert.equal(docFileFormat('agent-dock:round:session/r2'), null)
  assert.equal(docFileFormat('notes.html.bak'), null)
})

test('wheel and keyboard steps follow browser levels, including after a pinch', () => {
  for (const [index, level] of HTML_ZOOM_LEVELS.entries()) {
    assert.equal(stepHtmlZoom(level, 'in'), HTML_ZOOM_LEVELS[index + 1] ?? 500)
    assert.equal(stepHtmlZoom(level, 'out'), HTML_ZOOM_LEVELS[index - 1] ?? 25)
    assert.equal(stepHtmlZoom(level, 'reset'), 100)
  }
  assert.equal(lowerHtmlZoomLevel(117), 110)
  assert.equal(stepHtmlZoom(117, 'out'), 110)
  assert.equal(stepHtmlZoom(117, 'in'), 125)
})

test('default size is wider than the old 880 dialog', () => {
  assert.equal(DOC_PREVIEW_DEFAULT_W >= 1100, true)
  assert.equal(DOC_PREVIEW_DEFAULT_H >= 640, true)
  const size = clampDocPreviewSize(DOC_PREVIEW_DEFAULT_W, DOC_PREVIEW_DEFAULT_H, 1600, 1000)
  assert.equal(size.w, DOC_PREVIEW_DEFAULT_W)
  assert.equal(size.h, DOC_PREVIEW_DEFAULT_H)
})

test('clamps to the viewport with a 48px gutter', () => {
  const size = clampDocPreviewSize(2000, 2000, 1000, 700)
  assert.equal(size.w, 952)
  assert.equal(size.h, 652)
})

test('tiny windows shrink below the usual minimum', () => {
  const size = clampDocPreviewSize(1120, 720, 400, 300)
  assert.equal(size.w, 352)
  assert.equal(size.h, 252)
})

test('parses stored size and ignores junk', () => {
  assert.equal(parseDocPreviewSize('{"w":980,"h":640}', 1400, 900).w, 980)
  assert.equal(parseDocPreviewSize('nope', 1600, 1000).w, DOC_PREVIEW_DEFAULT_W)
  assert.equal(parseDocPreviewSize(null, 1600, 1000).h, DOC_PREVIEW_DEFAULT_H)
})

test('se and w edges grow and shrink from the drag delta', () => {
  const start = { w: 1000, h: 600 }
  assert.deepEqual(nextDocPreviewSize(start, 'se', 40, 20, 1600, 1000), { w: 1040, h: 620 })
  assert.deepEqual(nextDocPreviewSize(start, 'w', 80, 0, 1600, 1000), { w: 920, h: 600 })
})

test('detects local document image references without touching data or web URLs', () => {
  assert.equal(isLocalDocAssetRef('./proto-b-signal-harbor.png'), true)
  assert.equal(isLocalDocAssetRef('assets/demo.svg'), true)
  assert.equal(isLocalDocAssetRef('../images/shot.webp?v=2'), true)
  assert.equal(isLocalDocAssetRef('file:///C:/Users/test/a.png'), true)
  assert.equal(isLocalDocAssetRef('data:image/png;base64,AAA'), false)
  assert.equal(isLocalDocAssetRef('blob:null/123'), false)
  assert.equal(isLocalDocAssetRef('https://example.com/a.png'), false)
  assert.equal(isLocalDocAssetRef('http://localhost/a.png'), false)
  assert.equal(isLocalDocAssetRef('//cdn.example.com/a.png'), false)
  assert.equal(isLocalDocAssetRef('#section'), false)
  assert.equal(isLocalDocAssetRef(''), false)
  assert.equal(htmlAssetBridge.includes('ad-html-asset'), true)
})
