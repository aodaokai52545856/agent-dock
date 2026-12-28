export type TermMenuAction = 'copy' | 'paste' | 'selectAll' | 'history'

export type TermMenuItem = {
  id: TermMenuAction
  label: string
  hint: string
  enabled: boolean
}

const FORBIDDEN = new Set(['书写方向', '检查', '语音输入'])

export function termMenuForbidden(label: string) {
  return FORBIDDEN.has(label)
}

export function termMenuItems(opts: { hasSelection: boolean; mac: boolean; canShowHistory?: boolean }): TermMenuItem[] {
  const mod = opts.mac ? '⌘' : 'Ctrl'
  const items: TermMenuItem[] = [
    { id: 'copy', label: '复制', hint: `${mod}+C`, enabled: opts.hasSelection },
    { id: 'paste', label: '粘贴', hint: `${mod}+V`, enabled: true },
    { id: 'selectAll', label: '全选', hint: `${mod}+A`, enabled: true }
  ]
  if (opts.canShowHistory) {
    items.push({ id: 'history', label: '会话输入历史', hint: opts.mac ? '⌥+↑' : 'Alt+↑', enabled: true })
  }
  return items
}
