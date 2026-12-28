import assert from 'node:assert/strict'
import {
  antigravityFileInputs,
  attachTermClipboard,
  parseOsc52,
  resolveAntigravityPaste,
  resolveClaudePaste,
  shouldCopySelection,
  shouldInterceptAntigravityPaste,
  shouldInterceptPaste,
  type ClipKeyEvent,
  type ClipMouseEvent
} from './termClipboard.ts'

function test(name: string, fn: () => void) {
  fn()
  console.log(`ok ${name}`)
}

function key(partial: Partial<ClipKeyEvent> & { code: string }): ClipKeyEvent {
  return {
    type: 'keydown',
    key: 'c',
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: false,
    ...partial
  }
}

test('OSC 52 write decodes UTF-8 clipboard payloads', () => {
  assert.deepEqual(parseOsc52('c;SGVsbG8='), { kind: 'write', text: 'Hello' })
  assert.deepEqual(parseOsc52('c;5L2g5aW9'), { kind: 'write', text: '你好' })
  assert.deepEqual(parseOsc52(';YQ=='), { kind: 'write', text: 'a' })
})

test('OSC 52 query and junk are ignored; empty payload clears', () => {
  assert.deepEqual(parseOsc52('c;?'), { kind: 'query' })
  assert.deepEqual(parseOsc52('c;'), { kind: 'clear' })
  assert.deepEqual(parseOsc52('c'), { kind: 'ignore' })
  assert.deepEqual(parseOsc52('c;!!!!'), { kind: 'ignore' })
})

test('Windows Ctrl+C copies only when the terminal has a selection', () => {
  const copy = key({ code: 'KeyC', ctrlKey: true })
  assert.equal(shouldCopySelection(copy, true, false), true)
  assert.equal(shouldCopySelection(copy, false, false), false)
  assert.equal(shouldCopySelection(key({ type: 'keyup', code: 'KeyC', ctrlKey: true }), true, false), false)
})

test('macOS uses Cmd+C for copy and leaves Ctrl+C as interrupt', () => {
  assert.equal(shouldCopySelection(key({ code: 'KeyC', metaKey: true }), true, true), true)
  assert.equal(shouldCopySelection(key({ code: 'KeyC', ctrlKey: true }), true, true), false)
})

test('Ctrl+Shift+C copies a selection on non-mac hosts', () => {
  const chord = key({ code: 'KeyC', ctrlKey: true, shiftKey: true })
  assert.equal(shouldCopySelection(chord, true, false), true)
  assert.equal(shouldCopySelection(chord, false, false), false)
  assert.equal(shouldCopySelection(chord, true, true), false)
})

test('Windows Ctrl+V is a paste chord and macOS leaves it alone', () => {
  const paste = key({ code: 'KeyV', key: 'v', ctrlKey: true })
  assert.equal(shouldInterceptPaste(paste, false), true)
  assert.equal(shouldInterceptPaste(paste, true), false)
  assert.equal(shouldInterceptPaste(key({ code: 'KeyV', key: 'v', ctrlKey: true, repeat: true }), false), false)
  assert.equal(shouldInterceptPaste(key({ type: 'keyup', code: 'KeyV', key: 'v', ctrlKey: true }), false), false)
  assert.equal(shouldInterceptPaste(key({ code: 'KeyV', key: 'v', ctrlKey: true, altKey: true }), false), false)
})

test('Claude paste sends text, or an image chord when the clipboard has only an image', () => {
  assert.deepEqual(resolveClaudePaste({ text: 'hello', hasImage: false }, true), { kind: 'text', text: 'hello' })
  assert.deepEqual(resolveClaudePaste({ text: 'hello', hasImage: true }, true), { kind: 'text', text: 'hello' })
  assert.deepEqual(resolveClaudePaste({ text: '  ', hasImage: true }, true), { kind: 'image', sequence: '\u001bv' })
  assert.deepEqual(resolveClaudePaste({ text: '', hasImage: true }, false), { kind: 'image', sequence: '\u0016' })
  assert.deepEqual(resolveClaudePaste({ text: '', hasImage: false }, true), { kind: 'skip' })
})

test('Antigravity owns the terminal paste shortcuts on each platform', () => {
  const ctrlV = key({ key: 'v', code: 'KeyV', ctrlKey: true })
  const cmdV = key({ key: 'v', code: 'KeyV', metaKey: true })
  assert.equal(shouldInterceptAntigravityPaste(ctrlV, false), true)
  assert.equal(shouldInterceptAntigravityPaste({ ...ctrlV, shiftKey: true }, false), true)
  assert.equal(shouldInterceptAntigravityPaste(cmdV, true), true)
  assert.equal(shouldInterceptAntigravityPaste(cmdV, false), false)
  assert.equal(shouldInterceptAntigravityPaste({ ...ctrlV, altKey: true }, false), false)
})

test('Antigravity preserves pasted text and routes file and image clipboard data', () => {
  const text = '第一行\nsecond line\n'
  const files = ['C:\\项目 文档\\说明.md', 'C:\\图片\\截图.png']
  assert.deepEqual(resolveAntigravityPaste({ text, hasImage: false }), { kind: 'text', text })
  assert.deepEqual(resolveAntigravityPaste({ text, hasImage: true }), { kind: 'text', text })
  assert.deepEqual(resolveAntigravityPaste({ text: '', hasImage: true }), { kind: 'image', sequence: '\x16' })
  assert.deepEqual(resolveAntigravityPaste({ text, hasImage: true, files }), { kind: 'files', paths: files })
  assert.deepEqual(antigravityFileInputs([...files, 'C:\\bad\nfilename.md'], true), ['@"C:/项目 文档/说明.md" ', 'C:/图片/截图.png'])
})

test('attachTermClipboard writes OSC 52 and host copy, and only copies fresh primary selections on mouseup', () => {
  const osc = new Map<number, (data: string) => boolean>()
  let keyHandler: ((event: ClipKeyEvent) => boolean) | undefined
  let selectionListener: (() => void) | undefined
  let selection = 'picked'
  const listeners = new Map<string, { cb: (event: ClipMouseEvent) => void; capture: boolean }>()
  const written: string[] = []
  const term = {
    parser: {
      registerOscHandler(id: number, callback: (data: string) => boolean) {
        osc.set(id, callback)
        return {
          dispose() {
            osc.delete(id)
          }
        }
      }
    },
    attachCustomKeyEventHandler(handler: (event: ClipKeyEvent) => boolean) {
      keyHandler = handler
    },
    onSelectionChange(callback: () => void) {
      selectionListener = callback
      return {
        dispose() {
          selectionListener = undefined
        }
      }
    },
    getSelection() {
      return selection
    },
    hasSelection() {
      return selection.length > 0
    }
  }
  const el = {
    addEventListener(type: 'mousedown' | 'mouseup', callback: (event: ClipMouseEvent) => void, capture = false) {
      listeners.set(`${type}:${capture}`, { cb: callback, capture })
    },
    removeEventListener(type: 'mousedown' | 'mouseup', callback: (event: ClipMouseEvent) => void, capture = false) {
      const entry = listeners.get(`${type}:${capture}`)
      if (entry?.cb === callback) listeners.delete(`${type}:${capture}`)
    }
  }
  const attached = attachTermClipboard(term, el, {
    write: (text) => written.push(text),
    mac: false
  })
  assert.equal(osc.get(52)?.('c;SGVsbG8='), true)
  assert.equal(keyHandler?.(key({ code: 'KeyC', ctrlKey: true })), false)

  // Stale selection must not overwrite clipboard on right-click or an unchanged left-click.
  listeners.get('mousedown:true')?.cb({ button: 2 })
  listeners.get('mouseup:false')?.cb({ button: 2 })
  listeners.get('mousedown:true')?.cb({ button: 0 })
  listeners.get('mouseup:false')?.cb({ button: 0 })
  assert.deepEqual(written, ['Hello', 'picked'])

  // A programmatic selection change (e.g. Select All) must not trigger on a later plain click.
  selectionListener?.()
  listeners.get('mousedown:true')?.cb({ button: 0 })
  listeners.get('mouseup:false')?.cb({ button: 0 })
  assert.deepEqual(written, ['Hello', 'picked'])

  // A primary-button gesture that updates the selection (drag or double-click) copies on mouseup.
  listeners.get('mousedown:true')?.cb({ button: 0 })
  selection = 'fresh'
  selectionListener?.()
  listeners.get('mouseup:false')?.cb({ button: 0 })
  assert.deepEqual(written, ['Hello', 'picked', 'fresh'])

  // A subsequent click that does not change the selection must not copy again.
  listeners.get('mousedown:true')?.cb({ button: 0 })
  listeners.get('mouseup:false')?.cb({ button: 0 })
  assert.deepEqual(written, ['Hello', 'picked', 'fresh'])

  selection = ''
  selectionListener?.()
  assert.equal(keyHandler?.(key({ code: 'KeyC', ctrlKey: true })), true)
  attached.dispose()
  assert.equal(osc.has(52), false)
  assert.equal(selectionListener, undefined)
  assert.equal(listeners.size, 0)
})

test('Ctrl+V asks the host to paste only while that host owns the chord', () => {
  let keyHandler: ((event: ClipKeyEvent) => boolean) | undefined
  let pastes = 0
  let enabled = true
  const term = {
    parser: {
      registerOscHandler() {
        return { dispose() {} }
      }
    },
    attachCustomKeyEventHandler(handler: (event: ClipKeyEvent) => boolean) {
      keyHandler = handler
    },
    onSelectionChange() {
      return { dispose() {} }
    },
    getSelection() {
      return ''
    },
    hasSelection() {
      return false
    }
  }
  const el = {
    addEventListener() {},
    removeEventListener() {}
  }
  const pasteKey = key({ code: 'KeyV', key: 'v', ctrlKey: true })
  attachTermClipboard(term, el, {
    write() {},
    mac: false,
    onPaste() {
      pastes += 1
    },
    interceptPaste: event => enabled && shouldInterceptAntigravityPaste(event, false)
  })
  assert.equal(keyHandler?.(pasteKey), false)
  assert.equal(keyHandler?.({ ...pasteKey, repeat: true }), false)
  enabled = false
  assert.equal(keyHandler?.(pasteKey), true)
  assert.equal(keyHandler?.(key({ type: 'keyup', code: 'KeyV', key: 'v', ctrlKey: true })), true)
  assert.equal(pastes, 1)
})

test('Alt+ArrowUp can be intercepted for per-session history without leaking to the PTY', () => {
  let keyHandler: ((event: ClipKeyEvent) => boolean) | undefined
  let opened = 0
  const term = {
    parser: {
      registerOscHandler() {
        return { dispose() {} }
      }
    },
    attachCustomKeyEventHandler(handler: (event: ClipKeyEvent) => boolean) {
      keyHandler = handler
    },
    onSelectionChange() {
      return { dispose() {} }
    },
    getSelection() {
      return ''
    },
    hasSelection() {
      return false
    }
  }
  const el = {
    addEventListener() {},
    removeEventListener() {}
  }
  attachTermClipboard(term, el, {
    write() {},
    mac: false,
    onSessionHistory() {
      opened += 1
    },
    interceptSessionHistory: (event) => event.type === 'keydown' && event.altKey && event.key === 'ArrowUp'
  })
  assert.equal(keyHandler?.(key({ key: 'ArrowUp', code: 'ArrowUp', altKey: true })), false)
  assert.equal(keyHandler?.(key({ key: 'ArrowUp', code: 'ArrowUp', altKey: true, repeat: true })), false)
  assert.equal(keyHandler?.(key({ key: 'ArrowUp', code: 'ArrowUp', altKey: false })), true)
  assert.equal(opened, 1)
})
