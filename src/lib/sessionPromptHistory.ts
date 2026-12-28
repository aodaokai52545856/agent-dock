import type { ClipKeyEvent } from './termClipboard'
import type { LivePtyInfo, SessionPrompt } from './types'

export function sessionHistoryHint(mac: boolean) {
  return mac ? '⌥+↑' : 'Alt+↑'
}

export function shouldOpenSessionHistory(event: Pick<ClipKeyEvent, 'type' | 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'shiftKey' | 'altKey' | 'repeat'>) {
  if (event.type !== 'keydown' || event.repeat) return false
  if (!event.altKey || event.ctrlKey || event.metaKey || event.shiftKey) return false
  return event.key === 'ArrowUp' || event.code === 'ArrowUp'
}

export function canBrowseSessionHistory(live: Pick<LivePtyInfo, 'alive' | 'toolId' | 'kind'> | null | undefined) {
  if (!live || live.alive === false) return false
  return live.toolId !== 'dsh' && live.kind !== 'web'
}

export function summarizePrompt(text: string, maxChars = 120) {
  const singleLine = text.trim().replace(/\s+/g, ' ')
  if (singleLine.length <= maxChars) return singleLine
  return `${singleLine.slice(0, Math.max(1, maxChars - 1))}…`
}

export function mergeSessionPrompts(
  remote: SessionPrompt[],
  localTexts: string[] = []
): SessionPrompt[] {
  const out: SessionPrompt[] = []
  const seen = new Set<string>()
  const push = (item: SessionPrompt) => {
    const text = item.text.trim()
    if (!text || seen.has(text)) return
    seen.add(text)
    out.push({ ...item, text, excerpt: item.excerpt?.trim() || summarizePrompt(text) })
  }
  const maxRound = remote.reduce((max, item) => Math.max(max, item.round || 0), 0)
  // Local texts are newest-first so unsaved turns surface immediately at the top.
  localTexts.forEach((raw, index) => {
    const text = raw.trim()
    if (!text) return
    push({
      id: `local-${index}`,
      round: maxRound + localTexts.length - index,
      excerpt: summarizePrompt(text),
      text,
      updatedAt: 0
    })
  })
  for (const item of remote) push(item)
  return out
}

export function filterSessionPrompts(prompts: SessionPrompt[], query: string): SessionPrompt[] {
  const tokens = query
    .trim()
    .toLowerCase()
    .split(/\s+/)
    .filter(Boolean)
  if (!tokens.length) return prompts
  return prompts.filter((item) => {
    const haystack = item.text.toLowerCase()
    return tokens.every((token) => haystack.includes(token))
  })
}

export function stepPromptSelection(currentId: string, items: SessionPrompt[], delta: 1 | -1): string {
  if (!items.length) return ''
  const index = items.findIndex((item) => item.id === currentId)
  if (index === -1) return delta > 0 ? items[0].id : items[items.length - 1].id
  const next = Math.min(items.length - 1, Math.max(0, index + delta))
  return items[next].id
}

export function isCursorOnFirstLine(text: string, selectionStart: number, selectionEnd: number) {
  if (selectionStart !== selectionEnd) return false
  return text.lastIndexOf('\n', Math.max(0, selectionStart - 1)) === -1 || selectionStart === 0
}

export function isCursorOnLastLine(text: string, selectionStart: number, selectionEnd: number) {
  if (selectionStart !== selectionEnd) return false
  return text.indexOf('\n', selectionStart) === -1
}

export type ComposerHistoryState = {
  cursor: number
  draft: string
}

export function emptyComposerHistoryState(): ComposerHistoryState {
  return { cursor: -1, draft: '' }
}

/**
 * Steps through newest-first session prompt history inside a textarea composer.
 * Returns null when the arrow key should keep its normal caret movement behavior.
 */
export function navigateComposerHistory(opts: {
  direction: 'up' | 'down'
  value: string
  selectionStart: number
  selectionEnd: number
  history: string[]
  state: ComposerHistoryState
}): { value: string; state: ComposerHistoryState } | null {
  const { direction, value, selectionStart, selectionEnd, history, state } = opts
  if (!history.length) return null

  if (direction === 'up') {
    const canEnter = state.cursor >= 0
      ? isCursorOnFirstLine(value, selectionStart, selectionEnd)
      : value.length === 0 || isCursorOnFirstLine(value, selectionStart, selectionEnd)
    if (!canEnter) return null
    const nextCursor = state.cursor < 0 ? 0 : Math.min(history.length - 1, state.cursor + 1)
    if (nextCursor === state.cursor) return { value: history[nextCursor], state }
    return {
      value: history[nextCursor],
      state: {
        cursor: nextCursor,
        draft: state.cursor < 0 ? value : state.draft
      }
    }
  }

  if (state.cursor < 0) return null
  if (!isCursorOnLastLine(value, selectionStart, selectionEnd)) return null
  const nextCursor = state.cursor - 1
  if (nextCursor < 0) {
    return {
      value: state.draft,
      state: emptyComposerHistoryState()
    }
  }
  return {
    value: history[nextCursor],
    state: {
      cursor: nextCursor,
      draft: state.draft
    }
  }
}
