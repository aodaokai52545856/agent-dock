import assert from 'node:assert/strict'
import {
  canBrowseSessionHistory,
  emptyComposerHistoryState,
  filterSessionPrompts,
  mergeSessionPrompts,
  navigateComposerHistory,
  sessionHistoryHint,
  shouldOpenSessionHistory,
  stepPromptSelection
} from './sessionPromptHistory.ts'

function test(name: string, fn: () => void) {
  fn()
  console.log(`ok ${name}`)
}

test('Alt+ArrowUp triggers session history shortcut without catching plain ArrowUp or Ctrl+Alt+Up', () => {
  const base = {
    type: 'keydown',
    key: 'ArrowUp',
    code: 'ArrowUp',
    ctrlKey: false,
    metaKey: false,
    shiftKey: false,
    altKey: true,
    repeat: false
  }
  assert.equal(shouldOpenSessionHistory(base), true)
  assert.equal(shouldOpenSessionHistory({ ...base, altKey: false }), false)
  assert.equal(shouldOpenSessionHistory({ ...base, ctrlKey: true }), false)
  assert.equal(shouldOpenSessionHistory({ ...base, shiftKey: true }), false)
  assert.equal(shouldOpenSessionHistory({ ...base, repeat: true }), false)
  assert.equal(shouldOpenSessionHistory({ ...base, key: 'ArrowDown', code: 'ArrowDown' }), false)
  assert.equal(sessionHistoryHint(false), 'Alt+↑')
  assert.equal(sessionHistoryHint(true), '⌥+↑')
})

test('session history availability includes all CLI/OMP sessions and excludes dsh web or dead sessions', () => {
  assert.equal(canBrowseSessionHistory({ alive: true, toolId: 'antigravity', kind: 'pty' }), true)
  assert.equal(canBrowseSessionHistory({ alive: true, toolId: 'claude', kind: 'pty' }), true)
  assert.equal(canBrowseSessionHistory({ alive: true, toolId: 'omp', kind: 'ompRpc' }), true)
  assert.equal(canBrowseSessionHistory({ alive: true, toolId: 'dsh', kind: 'web' }), false)
  assert.equal(canBrowseSessionHistory({ alive: false, toolId: 'antigravity', kind: 'pty' }), false)
  assert.equal(canBrowseSessionHistory(null), false)
})

test('merges local and remote prompts with newest first, deduplicating identical text', () => {
  const merged = mergeSessionPrompts(
    [
      { id: 'r2', round: 2, excerpt: '修 bug', text: '修 bug', updatedAt: 200 },
      { id: 'r1', round: 1, excerpt: '初始化项目', text: '初始化项目', updatedAt: 100 }
    ],
    ['刚刚发的消息', '修 bug']
  )
  assert.deepEqual(
    merged.map((item) => item.text),
    ['刚刚发的消息', '修 bug', '初始化项目']
  )
})

test('filters prompts by multi-token substring and steps selection within bounds', () => {
  const items = [
    { id: 'a', round: 3, excerpt: '修 Antigravity 历史', text: '修 Antigravity 历史', updatedAt: 3 },
    { id: 'b', round: 2, excerpt: '跑 cargo test', text: '跑 cargo test', updatedAt: 2 },
    { id: 'c', round: 1, excerpt: '修 Claude 历史', text: '修 Claude 历史', updatedAt: 1 }
  ]
  const filtered = filterSessionPrompts(items, '历史 antigravity')
  assert.deepEqual(filtered.map((item) => item.id), ['a'])

  assert.equal(stepPromptSelection('a', items, 1), 'b')
  assert.equal(stepPromptSelection('c', items, 1), 'c')
  assert.equal(stepPromptSelection('a', items, -1), 'a')
  assert.equal(stepPromptSelection('', items, 1), 'a')
})

test('composer history navigates newest-first and restores draft without breaking multiline caret moves', () => {
  const history = ['最新提问', '上一条\n第二行', '最早提问']
  let state = emptyComposerHistoryState()

  // Multiline draft with caret on line 2 should NOT trigger history recall.
  assert.equal(
    navigateComposerHistory({
      direction: 'up',
      value: 'line1\nline2',
      selectionStart: 9,
      selectionEnd: 9,
      history,
      state
    }),
    null
  )

  // Caret on line 1 enters history and preserves draft.
  const step1 = navigateComposerHistory({
    direction: 'up',
    value: '正在写的草稿',
    selectionStart: 2,
    selectionEnd: 2,
    history,
    state
  })
  assert.ok(step1)
  assert.equal(step1.value, '最新提问')
  state = step1.state

  // Stepping up again loads older multiline prompt.
  const step2 = navigateComposerHistory({
    direction: 'up',
    value: step1.value,
    selectionStart: 0,
    selectionEnd: 0,
    history,
    state
  })
  assert.ok(step2)
  assert.equal(step2.value, '上一条\n第二行')
  state = step2.state

  // Pressing down while caret is on first line of multiline history entry lets caret move normally.
  assert.equal(
    navigateComposerHistory({
      direction: 'down',
      value: step2.value,
      selectionStart: 1,
      selectionEnd: 1,
      history,
      state
    }),
    null
  )

  // Pressing down on last line moves forward, then restores original draft.
  const back1 = navigateComposerHistory({
    direction: 'down',
    value: step2.value,
    selectionStart: step2.value.length,
    selectionEnd: step2.value.length,
    history,
    state
  })
  assert.ok(back1)
  assert.equal(back1.value, '最新提问')
  state = back1.state

  const back2 = navigateComposerHistory({
    direction: 'down',
    value: back1.value,
    selectionStart: back1.value.length,
    selectionEnd: back1.value.length,
    history,
    state
  })
  assert.ok(back2)
  assert.equal(back2.value, '正在写的草稿')
  assert.equal(back2.state.cursor, -1)
})
