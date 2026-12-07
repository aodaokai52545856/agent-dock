import { TOOLS, toolLabel, type ToolId, type SessionRow } from './types.ts'

export const SESSION_GROUP_COLLAPSE_KEY = 'ad-session-group-collapsed'
export const REMOVED_ACCOUNT_GROUPS_KEY = 'ad-removed-account-groups'

const TOOL_IDS = new Set(TOOLS.map((tool) => tool.id))
const ACCOUNT_GROUP_TOOLS = ['claude', 'omp', 'antigravity'] as const

type AccountGroupId = `${(typeof ACCOUNT_GROUP_TOOLS)[number]}:${string}`
export type SessionGroupId = ToolId | AccountGroupId

export interface RemovedAccountGroup {
  id: AccountGroupId
  label: string
  projectId: string
}

export function isNamedAccountGroup(id: string): id is AccountGroupId {
  return ACCOUNT_GROUP_TOOLS.some(tool => {
    const prefix = tool + ':'
    return id.startsWith(prefix) && id.length > prefix.length && id !== prefix + 'unknown'
  })
}

export function parseRemovedAccountGroups(raw: string | null): RemovedAccountGroup[] {
  try {
    const entries: unknown = JSON.parse(raw || '[]')
    if (!Array.isArray(entries)) return []
    const result = new Map<AccountGroupId, RemovedAccountGroup>()
    for (const entry of entries) {
      if (entry && typeof entry.id === 'string' && isNamedAccountGroup(entry.id) &&
          typeof entry.label === 'string' && typeof entry.projectId === 'string') {
        result.set(entry.id, { id: entry.id, label: entry.label, projectId: entry.projectId })
      }
    }
    return [...result.values()]
  } catch {
    return []
  }
}

export function compareSessionRecency(a: SessionRow, b: SessionRow) {
  return b.updatedAt - a.updatedAt || a.toolId.localeCompare(b.toolId) || a.id.localeCompare(b.id)
}

export function accountSessionGroups(toolId: ToolId, sessions: SessionRow[]) {
  if (!ACCOUNT_GROUP_TOOLS.some((tool) => tool === toolId) || !sessions.length) {
    return [{ id: toolId as SessionGroupId, label: toolLabel(toolId), sessions }]
  }
  const buckets = new Map<string, SessionRow[]>()
  for (const session of sessions) {
    const id = session.account?.id || 'unknown'
    if (!buckets.has(id)) buckets.set(id, [])
    buckets.get(id)!.push(session)
  }
  // Account groups stay put when messages arrive, terminals open, or the default account changes.
  return [...buckets].sort(([a], [b]) =>
    a === b ? 0 : a === 'system' ? -1 : b === 'system' ? 1 : a.localeCompare(b)
  ).map(([id, rows]) => ({
    id: `${toolId}:${id}` as SessionGroupId,
    label: `${toolId === 'claude' ? 'Claude' : toolLabel(toolId)} · ${rows[0].account?.name || '归属未知'}`,
    sessions: [...rows].sort(compareSessionRecency)
  }))
}

export function parseCollapsedGroups(raw: string | null | undefined): Set<SessionGroupId> {
  if (!raw?.trim()) return new Set()
  try {
    const value = JSON.parse(raw)
    if (!Array.isArray(value)) return new Set()
    return new Set(value.filter((id): id is SessionGroupId => typeof id === 'string' && (
      TOOL_IDS.has(id as ToolId) ||
      ACCOUNT_GROUP_TOOLS.some((tool) => id.startsWith(`${tool}:`) && Boolean(id.split(':')[1]) && id.length <= 200)
    )))
  } catch {
    return new Set()
  }
}

export function serializeCollapsedGroups(ids: Iterable<SessionGroupId>) {
  return JSON.stringify([...ids])
}

export function toggleCollapsedGroup(ids: Set<SessionGroupId>, toolId: SessionGroupId): Set<SessionGroupId> {
  const next = new Set(ids)
  if (next.has(toolId)) next.delete(toolId)
  else next.add(toolId)
  return next
}

export function groupBodyHidden(collapsed: boolean, query = '') {
  if (query.trim()) return false
  return collapsed
}

export function shouldShowSessionGroupHead(groupCount: number, liveOnly = false) {
  return liveOnly || groupCount > 1
}

export function sessionLiveFilterLabel(liveOnly: boolean) {
  return liveOnly ? '已开对话' : '全部会话'
}
