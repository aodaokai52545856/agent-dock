<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { relativeTime } from '../lib/format'
import { clampOverlayBox, endPaneAnim, layout, sidebarPaneWidth } from '../lib/layout'
import { isFixedDshSession } from '../lib/dsh'
import { copyableSessionId, isPendingSessionId } from '../lib/liveBind'
import { clipboardWrite } from '../lib/api'
import {
  SESSION_GROUP_COLLAPSE_KEY,
  REMOVED_ACCOUNT_GROUPS_KEY,
  accountSessionGroups,
  groupBodyHidden,
  isNamedAccountGroup,
  parseCollapsedGroups,
  parseRemovedAccountGroups,
  serializeCollapsedGroups,
  sessionLiveFilterLabel,
  shouldShowSessionGroupHead,
  toggleCollapsedGroup,
  type SessionGroupId,
  type RemovedAccountGroup
} from '../lib/sessionGroups'
import { liveDotForPty, liveDotTitle, type LiveDotKind } from '../lib/livePulse'
import { isCurrentSession, liveOfProject } from '../lib/livePty'
import {
  allKeysSelected,
  canPhysicallyDeleteSession,
  deletableSessionKeys,
  pruneSessionKeys,
  sessionSelectKey,
  toggleSessionKey,
  toggleVisibleSelection
} from '../lib/sessionBatch'
import { findLiveForSession, isSessionScanning, projectSessionRows, setSessionLiveOnly, setSessionToolFilter, showToast, store, visibleSessions } from '../lib/store'
import { isToolInstalled, sessionFilterBlock, TOOLS, type SessionRow, type SessionToolFilter, type ToolId } from '../lib/types'
import ToolMark from './ToolMark.vue'
import SidebarProjectPicker from './SidebarProjectPicker.vue'
import ConfirmDialog from './ConfirmDialog.vue'

const emit = defineEmits<{
  add: []
  edit: [id: string]
  remove: [id: string]
  select: [id: string]
  create: []
  open: [payload: { sessionId: string; toolId: ToolId }]
  retry: []
  settings: []
  'start-rename': [payload: { sessionId: string; toolId: ToolId }]
  rename: [payload: { sessionId: string; toolId: ToolId }]
  close: [payload: { sessionId: string; toolId: ToolId }]
  'close-all': [projectId?: string]
  delete: [payload: { sessionId: string; toolId: ToolId }]
  'delete-many': [payload: { sessionId: string; toolId: ToolId }[]]
  cite: [payload: { sessionId: string; toolId: ToolId }]
  'continue-claude': [payload: { sessionId: string; toolId: ToolId }]
}>()

defineProps<{
  collapsed: boolean
}>()

const renaming = defineModel<string>('renaming', { default: '' })
const draft = defineModel<string>('draft', { default: '' })
const menu = ref<{ x: number; y: number; sessionId: string; toolId: ToolId; focus: number } | null>(null)
const accountMenu = ref<{ x: number; y: number; group: RemovedAccountGroup } | null>(null)
const removeTarget = ref<RemovedAccountGroup | null>(null)
const revealGroup = ref<SessionGroupId | null>(null)
const archivesOpen = ref(false)
const removedGroups = ref(parseRemovedAccountGroups(typeof localStorage === 'undefined' ? null : localStorage.getItem(REMOVED_ACCOUNT_GROUPS_KEY)))
const removedIds = computed(() => new Set<string>(removedGroups.value.map(group => group.id)))
const MENU_WIDTH = 228
const MENU_HEIGHT = 262
const filterOpen = ref(false)
const filterFocus = ref(0)
const selecting = ref(false)
const selectedKeys = ref<string[]>([])
const collapsedGroups = ref(
  parseCollapsedGroups(typeof localStorage === 'undefined' ? null : localStorage.getItem(SESSION_GROUP_COLLAPSE_KEY))
)

const toolFilterOptions = computed(() => [{ id: 'all' as const, label: '全部' }, ...TOOLS])
const liveFilter = computed(() => store.sessionLiveOnly)
const liveFilterLabel = computed(() => sessionLiveFilterLabel(liveFilter.value))
const filterLabel = computed(
  () => toolFilterOptions.value.find((option) => option.id === store.sessionToolFilter)?.label ?? '全部'
)
const filterToolId = computed(() => {
  const id = store.sessionToolFilter
  return id === 'all' ? undefined : id
})

const visibleTools = computed(() => {
  const listed = (id: ToolId) =>
    projectSessionRows.value.some((row) => row.toolId === id) ||
    Boolean(store.sessionErrors[id]) ||
    store.sessionLoading[id]
  const present = TOOLS.filter(
    (tool) => isToolInstalled(store.probes, tool.id) || listed(tool.id)
  )
  if (liveFilter.value) return present.filter((tool) => listed(tool.id))
  if (store.sessionToolFilter !== 'all' && TOOLS.some((tool) => tool.id === store.sessionToolFilter)) {
    return TOOLS.filter((tool) => tool.id === store.sessionToolFilter)
  }
  return present
})

const groups = computed(() => {
  const sessions = visibleSessions.value
    .filter((item) => !liveFilter.value || isLive(item.id, item.toolId))
    .map((item) => {
      if (item.toolId !== 'antigravity') return item
      const account = findLiveForSession(item.id, item.toolId)?.account
      return account ? { ...item, account } : item
    })
  return visibleTools.value
    .flatMap((tool) => accountSessionGroups(tool.id, sessions.filter((item) => item.toolId === tool.id))
      .map((group) => ({
        ...group,
        tool,
        error: liveFilter.value ? undefined : store.sessionErrors[tool.id]
      })))
    .filter(group => !removedIds.value.has(group.id))
    .filter((group) => group.sessions.length || (!liveFilter.value && (
      group.error || store.sessionLoading[group.tool.id] ||
      (!store.sessionQuery.trim() && store.sessionToolFilter !== 'all')
    )))
})

const showGroupHeads = computed(() =>
  shouldShowSessionGroupHead(visibleTools.value.length, liveFilter.value) ||
  groups.value.some((group) => group.tool.id === 'claude' || isNamedAccountGroup(group.id))
)

const liveCount = computed(() => liveOfProject(store.live, store.selectedProjectId).length)

function isGroupCollapsed(id: SessionGroupId) {
  return collapsedGroups.value.has(id)
}

function hideGroupBody(id: SessionGroupId) {
  return showGroupHeads.value && groupBodyHidden(isGroupCollapsed(id), store.sessionQuery)
}

function toggleGroup(id: SessionGroupId) {
  collapsedGroups.value = toggleCollapsedGroup(collapsedGroups.value, id)
  localStorage.setItem(SESSION_GROUP_COLLAPSE_KEY, serializeCollapsedGroups(collapsedGroups.value))
}

function onPaneTransitionEnd(event: TransitionEvent) {
  if (event.propertyName !== 'width') return
  if (event.target !== event.currentTarget) return
  endPaneAnim()
}

function isLive(sessionId: string, toolId: ToolId) {
  return Boolean(findLiveForSession(sessionId, toolId))
}

function isCurrent(sessionId: string, toolId: ToolId) {
  return isCurrentSession(sessionId, toolId, {
    activePtyId: store.activePtyId,
    focused: store.focusedSession,
    live: findLiveForSession(sessionId, toolId)
  })
}

const now = ref(Date.now())
let pulseTimer = 0

function sessionDot(sessionId: string, toolId: ToolId): LiveDotKind {
  const live = findLiveForSession(sessionId, toolId)
  return liveDotForPty(live, live ? store.ptyDataAt[live.ptyId] : undefined, now.value)
}

function isPending(sessionId: string) {
  return isPendingSessionId(sessionId)
}

function closeMenu() {
  menu.value = null
  accountMenu.value = null
}

function closeFilter() {
  filterOpen.value = false
}

function closePopovers() {
  closeMenu()
  closeFilter()
}

function toggleFilter(event: MouseEvent) {
  event.stopPropagation()
  closeMenu()
  filterOpen.value = !filterOpen.value
  if (filterOpen.value) {
    filterFocus.value = Math.max(
      0,
      toolFilterOptions.value.findIndex((option) => option.id === store.sessionToolFilter)
    )
  }
}

function filterHint(id: SessionToolFilter) {
  const block = sessionFilterBlock(id, store.probes, {
    hasSessions: id !== 'all' && projectSessionRows.value.some((row) => row.toolId === id),
    scanning: id !== 'all' && (store.sessionLoading[id] || store.sessionRefreshBusy),
    hasError: id !== 'all' && Boolean(store.sessionErrors[id])
  })
  if (block === 'missing') return '未安装'
  if (block === 'empty') return '无会话'
  return ''
}

function isFilterDisabled(id: SessionToolFilter) {
  return filterHint(id) === '未安装'
}

function pickFilter(id: SessionToolFilter) {
  if (isFilterDisabled(id)) return
  void setSessionToolFilter(id)
  closeFilter()
}

function pickLiveFilter() {
  closeFilter()
  setSessionLiveOnly(!store.sessionLiveOnly)
}

function menuBox(event: Pick<MouseEvent, 'clientX' | 'clientY'>, height: number) {
  return clampOverlayBox(
    { x: event.clientX, y: event.clientY, width: MENU_WIDTH, height },
    {
      windowWidth: window.innerWidth,
      windowHeight: window.innerHeight,
      containRight: sidebarPaneWidth()
    }
  )
}

function openMenu(event: MouseEvent, sessionId: string, toolId: ToolId) {
  event.preventDefault()
  event.stopPropagation()
  closeFilter()
  accountMenu.value = null
  const rect = event.type === 'click' ? (event.currentTarget as HTMLElement).getBoundingClientRect() : null
  const pos = menuBox(rect ? { clientX: rect.right, clientY: rect.bottom } : event, MENU_HEIGHT)
  menu.value = {
    x: pos.x,
    y: pos.y,
    sessionId,
    toolId,
    focus: 0
  }
}

function menuLive() {
  return menu.value ? isLive(menu.value.sessionId, menu.value.toolId) : false
}

function menuCanCloseAll() {
  return liveOfProject(store.live, store.selectedProjectId).length > 0
}

function menuPending() {
  return menu.value ? isPending(menu.value.sessionId) : false
}

function menuFixedDsh() {
  return Boolean(menu.value && isFixedDshSession(menu.value.toolId, menu.value.sessionId))
}

function menuCanRename() {
  return Boolean(menu.value && !menuPending() && !menuFixedDsh())
}

function menuCanDelete() {
  return Boolean(menu.value && canPhysicallyDeleteSession(menu.value.toolId, menu.value.sessionId))
}

const visibleDeletable = computed(() => deletableSessionKeys(groups.value.flatMap((group) => group.sessions)))
const allVisiblePicked = computed(() => allKeysSelected(selectedKeys.value, visibleDeletable.value))
const pickedCount = computed(() => selectedKeys.value.length)

function exitSelecting() {
  selecting.value = false
  selectedKeys.value = []
}

function toggleSelecting() {
  if (selecting.value) exitSelecting()
  else selecting.value = true
}

function isPicked(session: { id: string; toolId: ToolId }) {
  return selectedKeys.value.includes(sessionSelectKey(session.toolId, session.id))
}

function togglePick(session: { id: string; toolId: ToolId }) {
  if (!canPhysicallyDeleteSession(session.toolId, session.id)) return
  selectedKeys.value = toggleSessionKey(selectedKeys.value, sessionSelectKey(session.toolId, session.id))
}

function toggleSelectVisible() {
  selectedKeys.value = toggleVisibleSelection(selectedKeys.value, visibleDeletable.value)
}

function onRowActivate(session: { id: string; toolId: ToolId }) {
  if (selecting.value) {
    togglePick(session)
    return
  }
  emit('open', { sessionId: session.id, toolId: session.toolId })
}

function askBatchDelete() {
  const picked = new Set(selectedKeys.value)
  const items = projectSessionRows.value.filter(
    (row) => picked.has(sessionSelectKey(row.toolId, row.id)) && canPhysicallyDeleteSession(row.toolId, row.id)
  )
  if (!items.length) return
  emit(
    'delete-many',
    items.map((row) => ({ sessionId: row.id, toolId: row.toolId }))
  )
}

watch(
  () => store.selectedProjectId,
  () => { exitSelecting(); closePopovers() }
)

watch(projectSessionRows, (rows) => {
  selectedKeys.value = pruneSessionKeys(selectedKeys.value, deletableSessionKeys(rows))
})

function menuCanCite() {
  return Boolean(menu.value && !menuPending() && (menu.value.toolId === 'grokbuild' || menu.value.toolId === 'kimi' || menu.value.toolId === 'omp'))
}

function menuCanContinueClaude() {
  return Boolean(menu.value?.toolId === 'claude' && !menuPending())
}

function activateMenu(index: number) {
  if (index === 0 && menuCanRename()) renameSession()
  if (index === 1) void copySessionId()
  if (index === 2 && menuCanContinueClaude()) continueClaudeSession()
  else if (index === 2 && menuCanCite()) citeSession()
  if (index === 3 && menuLive()) closeSession()
  if (index === 4 && menuCanCloseAll()) closeAllSessions()
  if (index === 5 && menuCanDelete()) deleteSession()
}

const menuCopyId = computed(() => {
  if (!menu.value) return null
  const { toolId, sessionId } = menu.value
  const id = isPendingSessionId(sessionId) ? findLiveForSession(sessionId, toolId)?.sessionId : sessionId
  return id ? copyableSessionId(toolId, id) : null
})

async function copySessionId() {
  const id = menuCopyId.value
  if (!id) return
  closeMenu()
  showToast(await clipboardWrite(id) ? '会话 ID 已复制' : '复制会话 ID 失败')
}

function citeSession() {
  const current = menu.value
  closeMenu()
  if (current) emit('cite', { sessionId: current.sessionId, toolId: current.toolId })
}

function continueClaudeSession() {
  if (!menuCanContinueClaude()) return
  const current = menu.value!
  closeMenu()
  emit('continue-claude', { sessionId: current.sessionId, toolId: current.toolId })
}

function closeSession() {
  const current = menu.value
  closeMenu()
  if (current) emit('close', { sessionId: current.sessionId, toolId: current.toolId })
}

function closeAllSessions(projectId?: string) {
  closeMenu()
  emit('close-all', projectId || store.selectedProjectId)
}

function openAccountMenu(event: MouseEvent, id: SessionGroupId, label: string) {
  const wasOpen = accountMenu.value?.group.id === id
  closePopovers()
  if (wasOpen || !isNamedAccountGroup(id)) return
  const rect = (event.currentTarget as HTMLElement).getBoundingClientRect()
  accountMenu.value = {
    ...menuBox({ clientX: rect.right - MENU_WIDTH, clientY: rect.bottom }, 48),
    group: { id, label, projectId: store.selectedProjectId }
  }
  void nextTick(() => document.querySelector<HTMLButtonElement>('.account-menu button')?.focus())
}

function saveRemovedGroups(next: RemovedAccountGroup[]) {
  try {
    localStorage.setItem(REMOVED_ACCOUNT_GROUPS_KEY, JSON.stringify(next))
    removedGroups.value = next
    return true
  } catch {
    showToast('无法保存账号分组设置，请重试')
    return false
  }
}

function removeAccount() {
  const group = removeTarget.value
  if (!group || !saveRemovedGroups([...removedGroups.value.filter(g => g.id !== group.id), group])) return
  exitSelecting()
  removeTarget.value = null
  showToast('分组已移除，可在「已移除」中找回')
}

function rowAccountGroup(row: SessionRow) {
  const account = (row.toolId === 'antigravity' && findLiveForSession(row.id, row.toolId)?.account) || row.account
  return account ? row.toolId + ':' + account.id : null
}

const removeBody = computed(() => {
  const group = removeTarget.value
  if (!group) return ''
  const count = projectSessionRows.value.filter(row => rowAccountGroup(row) === group.id).length
  const running = store.live.filter(item => item.alive && item.toolId + ':' + item.account?.id === group.id).length
  const active = running ? '已打开的 ' + running + ' 个终端会继续运行。' : ''
  return '「' + group.label + '」及其全部会话将从所有项目的侧栏移除。当前项目有 ' + count + ' 个会话。' +
    active + '历史记录保留，可在「会话 → 已移除」恢复。'
})

async function restoreAccount(group: RemovedAccountGroup) {
  if (!saveRemovedGroups(removedGroups.value.filter(g => g.id !== group.id))) return
  archivesOpen.value = false
  const toolId = group.id.split(':')[0] as ToolId
  const inCurrentProject = projectSessionRows.value.some(row => rowAccountGroup(row) === group.id)
  if (!inCurrentProject && store.selectedProjectId !== group.projectId && store.projects.some(p => p.id === group.projectId)) {
    emit('select', group.projectId)
  }
  store.sessionQuery = ''
  setSessionLiveOnly(false)
  if (isGroupCollapsed(group.id)) toggleGroup(group.id)
  await setSessionToolFilter(toolId)
  revealGroup.value = group.id
  showToast('已恢复 ' + group.label)
}

watch([revealGroup, groups], () => {
  const id = revealGroup.value
  if (!id) return
  const el = document.querySelector<HTMLButtonElement>('.group-title[data-group-id="' + CSS.escape(id) + '"]')
  if (!el) return
  el.focus({ preventScroll: true })
  el.scrollIntoView({ block: 'nearest' })
  revealGroup.value = null
}, { flush: 'post' })

function deleteSession() {
  const current = menu.value
  closeMenu()
  if (current) emit('delete', { sessionId: current.sessionId, toolId: current.toolId })
}

function renameSession() {
  const current = menu.value
  closeMenu()
  if (!current) return
  emit('start-rename', { sessionId: current.sessionId, toolId: current.toolId })
  void nextTick(() => {
    const input = document.querySelector<HTMLInputElement>('.rename')
    input?.focus()
    input?.select()
  })
}

function commitRename(sessionId: string, toolId: ToolId) {
  if (renaming.value !== sessionId) return
  emit('rename', { sessionId, toolId })
}

function onKey(event: KeyboardEvent) {
  if (store.appMode !== 'console') return
  if (event.target instanceof Element && event.target.closest('[aria-modal="true"]')) return
  if (filterOpen.value) {
    if (event.key === 'Escape') {
      closeFilter()
      return
    }
    const options = toolFilterOptions.value
    if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
      event.preventDefault()
      const dir = event.key === 'ArrowDown' ? 1 : -1
      let next = filterFocus.value
      for (let i = 0; i < options.length; i++) {
        next = (next + dir + options.length) % options.length
        if (!isFilterDisabled(options[next].id)) {
          filterFocus.value = next
          return
        }
      }
      return
    }
    if (event.key === 'Enter' || event.key === ' ') {
      event.preventDefault()
      const option = options[filterFocus.value]
      if (option) pickFilter(option.id)
      return
    }
  }
  if (!menu.value) {
    if (selecting.value && event.key === 'Escape') {
      exitSelecting()
      return
    }
    if (accountMenu.value && event.key === 'Escape') closeMenu()
    return
  }
  if (event.key === 'Escape') {
    closeMenu()
    return
  }
  if (event.key === 'ArrowDown' || event.key === 'ArrowUp') {
    event.preventDefault()
    const next = event.key === 'ArrowDown' ? (menu.value.focus + 1) % 6 : (menu.value.focus + 5) % 6
    menu.value = { ...menu.value, focus: next }
    return
  }
  if (event.key === 'Enter') {
    event.preventDefault()
    activateMenu(menu.value.focus)
    return
  }
  if (event.key === 'F2') {
    event.preventDefault()
    if (menuCanRename()) renameSession()
  }
}

watch(
  () => [store.activePtyId, store.focusedSession?.sessionId, store.selectedProjectId] as const,
  async () => {
    await nextTick()
    const rail = document.querySelector<HTMLElement>('.rail[aria-label="工作区"]')
    if (!rail || rail.offsetParent === null) return
    rail.querySelector('.row--current')?.scrollIntoView({ block: 'nearest' })
  }
)

onMounted(() => {
  window.addEventListener('click', closePopovers)
  window.addEventListener('blur', closePopovers)
  window.addEventListener('keydown', onKey)
  pulseTimer = window.setInterval(() => {
    now.value = Date.now()
  }, 500)
})

onUnmounted(() => {
  window.removeEventListener('click', closePopovers)
  window.removeEventListener('blur', closePopovers)
  window.removeEventListener('keydown', onKey)
  window.clearInterval(pulseTimer)
})
</script>

<template>
  <aside
    class="rail"
    :class="{ 'rail--collapsed': collapsed }"
    :style="{ width: sidebarPaneWidth() + 'px' }"
    aria-label="工作区"
    @transitionend="onPaneTransitionEnd"
    @contextmenu.prevent
  >
    <div class="body" :style="{ width: layout.sidebarWidth + 'px' }" :aria-hidden="collapsed">
      <div class="head">
        <p class="kicker">工作区</p>
      </div>

      <button type="button" class="start-btn" @click="$emit('create')">
        <span class="start-plus" aria-hidden="true">+</span>
        新建会话
      </button>

      <div class="block project-block">
        <SidebarProjectPicker :now="now" @add="emit('add')" @edit="emit('edit', $event)" @remove="emit('remove', $event)"
          @select="emit('select', $event)" @close-all="closeAllSessions" />
      </div>

      <div class="block block--sessions">
        <div class="block-head session-head">
          <div class="block-head-start">
            <p class="kicker">会话</p>
            <div class="tool-picker" @click.stop>
              <button
                type="button"
                class="tool-picker-btn"
                :class="{ 'is-open': filterOpen }"
                aria-haspopup="listbox"
                :aria-expanded="filterOpen"
                :aria-label="'筛选会话工具，当前' + filterLabel"
                :title="filterLabel"
                @click="toggleFilter"
              >
                <span v-if="filterToolId" class="tool-picker-mark" aria-hidden="true">
                  <ToolMark :id="filterToolId" />
                </span>
                <span class="tool-picker-label">{{ filterLabel }}</span>
                <svg class="tool-picker-chevron" viewBox="0 0 12 12" aria-hidden="true">
                  <path d="M2.4 4.2L6 7.8l3.6-3.6" />
                </svg>
              </button>
              <div v-if="filterOpen" class="ad-menu tool-picker-menu" role="listbox" aria-label="会话工具">
                <button
                  v-for="(option, index) in toolFilterOptions"
                  :key="option.id"
                  type="button"
                  class="ad-menu-item"
                  :class="{
                    'is-active': store.sessionToolFilter === option.id,
                    'is-focus': filterFocus === index
                  }"
                  role="option"
                  :aria-selected="store.sessionToolFilter === option.id"
                  :disabled="isFilterDisabled(option.id)"
                  @mouseenter="filterFocus = index"
                  @click="pickFilter(option.id)"
                >
                  <span>{{ option.label }}</span>
                  <span v-if="filterHint(option.id)" class="ad-menu-hint">{{ filterHint(option.id) }}</span>
                  <span v-else-if="store.sessionToolFilter === option.id" class="tool-picker-check" aria-hidden="true">
                    ✓
                  </span>
                </button>
              </div>
            </div>
            <button
              type="button"
              class="live-filter"
              :class="{ 'is-on': liveFilter }"
              role="switch"
              :aria-checked="liveFilter"
              :aria-label="liveFilterLabel"
              :title="liveFilterLabel"
              @click="pickLiveFilter"
            >
              <span class="live-filter-switch" aria-hidden="true">
                <span class="live-filter-thumb" />
              </span>
              <span class="live-filter-label">{{ liveFilterLabel }}</span>
              <span v-if="liveCount" class="live-filter-count">{{ liveCount }}</span>
            </button>
          </div>
          <button type="button" class="text-btn archive-btn" aria-label="已移除的账号分组" @click="closePopovers(); archivesOpen = true">
            已移除<span v-if="removedGroups.length"> {{ removedGroups.length }}</span>
          </button>
          <button
            type="button"
            class="text-btn batch-btn"
            :class="{ 'is-on': selecting }"
            :aria-pressed="selecting"
            aria-label="批量选择会话"
            @click="toggleSelecting"
          >
            <span class="batch-label">批量</span>
          </button>
          <button
            type="button"
            class="text-btn refresh-btn"
            :class="{ 'is-scanning': isSessionScanning() }"
            :disabled="isSessionScanning()"
            aria-label="刷新"
            @click="$emit('retry')"
          >
            <svg class="refresh-icon" viewBox="0 0 16 16" aria-hidden="true">
              <path d="M13.2 8A5.2 5.2 0 1 1 11.7 4.4" />
              <path d="M13.2 2.8v3.1h-3.1" />
            </svg>
            <span class="refresh-label">刷新</span>
          </button>
        </div>
        <div class="toolbar">
          <input v-model="store.sessionQuery" class="search" type="search" placeholder="搜索会话" aria-label="搜索会话" />
          <div v-if="selecting" class="batch-bar">
            <button type="button" class="text-btn" :disabled="!visibleDeletable.length" @click="toggleSelectVisible">
              {{ allVisiblePicked ? '取消全选' : '全选' }}
            </button>
            <span class="batch-count">已选 {{ pickedCount }}</span>
            <button type="button" class="text-btn batch-delete" :disabled="!pickedCount" @click="askBatchDelete">
              删除
            </button>
            <button type="button" class="text-btn" @click="exitSelecting">取消</button>
          </div>
        </div>

        <div v-if="store.sessionStatus === 'error' && !liveFilter" class="state">
          <p>{{ store.sessionError }}</p>
          <div class="state-actions">
            <button v-if="store.sessionErrorKind === 'cli_missing'" type="button" class="btn btn-primary btn-small" @click="$emit('settings')">
              去检查安装
            </button>
            <button type="button" class="btn btn-ghost btn-small" @click="$emit('retry')">重试</button>
          </div>
        </div>

        <div v-else-if="!store.selectedProjectId" class="muted pad">点上面的项目，或新建会话时再选。</div>
        <div v-else-if="!groups.length" class="muted session-empty" role="status">
          <p>{{ store.sessionQuery.trim() ? '未找到匹配的会话' : liveFilter ? '还没有打开的会话' : '暂无会话' }}</p>
          <button v-if="store.sessionQuery.trim()" type="button" class="btn btn-ghost btn-small" @click="store.sessionQuery = ''">清除搜索</button>
          <button v-else-if="removedGroups.length" type="button" class="btn btn-ghost btn-small" @click="archivesOpen = true">查看已移除分组</button>
          <button v-else type="button" class="btn btn-ghost btn-small" @click="$emit('create')">新建会话</button>
        </div>

        <div v-else class="session-pane" :class="{ 'is-busy': store.sessionRefreshBusy }">
        <div class="groups">
          <section v-for="group in groups" :key="group.id" class="group">
            <div v-if="showGroupHeads" class="group-head">
              <button
                type="button"
                class="group-title"
                :data-group-id="group.id"
                :aria-expanded="!hideGroupBody(group.id)"
                :title="isGroupCollapsed(group.id) ? '展开 ' + group.label : '折叠 ' + group.label"
                @click="toggleGroup(group.id)"
              >
                <svg class="fold-caret" :class="{ 'is-closed': hideGroupBody(group.id) }" viewBox="0 0 16 16" aria-hidden="true">
                  <path d="M6 4.5 10 8l-4 3.5" />
                </svg>
                <span class="group-mark" aria-hidden="true">
                  <ToolMark :id="group.tool.id" />
                </span>
                <span class="group-label">{{ group.label }}</span>
                <span class="group-count">{{ group.sessions.length }}</span>
              </button>
              <button v-if="isNamedAccountGroup(group.id)" type="button" class="group-more" aria-haspopup="menu"
                :aria-label="group.label + ' 的分组操作'" :aria-expanded="accountMenu?.group.id === group.id"
                title="账号分组操作" @click.stop="openAccountMenu($event, group.id, group.label)">⋯</button>
            </div>
            <div v-if="!hideGroupBody(group.id) && group.error" class="group-error">
              <p>{{ group.error.message }}</p>
              <button
                v-if="group.error.kind === 'cli_missing'"
                type="button"
                class="text-btn"
                @click="$emit('settings')"
              >
                去检查安装
              </button>
            </div>
            <ul v-else-if="!hideGroupBody(group.id) && group.sessions.length" class="sessions" :class="{ 'sessions--nested': showGroupHeads }">
              <li v-for="session in group.sessions" :key="session.id">
                <div
                  class="row"
                  :class="{
                    'row--live': isLive(session.id, session.toolId),
                    'row--busy': sessionDot(session.id, session.toolId) === 'busy',
                    'row--current': isCurrent(session.id, session.toolId),
                    'row--picked': selecting && isPicked(session)
                  }"
                  @contextmenu="openMenu($event, session.id, session.toolId)"
                >
                  <label
                    v-if="selecting && canPhysicallyDeleteSession(session.toolId, session.id)"
                    class="row-check"
                    @click.stop
                  >
                    <input
                      type="checkbox"
                      :checked="isPicked(session)"
                      :aria-label="'选择 ' + session.title"
                      @change="togglePick(session)"
                    />
                  </label>
                  <button
                    type="button"
                    class="row-main"
                    :title="[session.account?.name, session.title, liveDotTitle(sessionDot(session.id, session.toolId), 'session')].filter(Boolean).join(' · ')"
                    :aria-current="isCurrent(session.id, session.toolId) ? 'true' : undefined"
                    @click="onRowActivate(session)"
                  >
                    <span v-if="renaming !== session.id" class="row-title">{{ session.title }}</span>
                    <input
                      v-else
                      v-model="draft"
                      class="rename"
                      maxlength="80"
                      @click.stop
                      @keydown.enter.prevent="commitRename(session.id, session.toolId)"
                      @keydown.esc.prevent="renaming = ''"
                      @blur="commitRename(session.id, session.toolId)"
                    />
                    <span class="row-time" :title="session.updatedAt ? '最近对话：' + new Date(session.updatedAt).toLocaleString() : '暂无对话时间'">{{ relativeTime(session.updatedAt) }}</span>
                  </button>
                  <button
                    v-if="!selecting && renaming !== session.id"
                    type="button"
                    class="row-more"
                    :aria-label="'会话操作：' + session.title"
                    aria-haspopup="menu"
                    :aria-expanded="menu?.sessionId === session.id && menu?.toolId === session.toolId"
                    title="会话操作"
                    @click="openMenu($event, session.id, session.toolId)"
                  >
                    <svg viewBox="0 0 16 16" aria-hidden="true"><circle cx="3" cy="8" r="1" /><circle cx="8" cy="8" r="1" /><circle cx="13" cy="8" r="1" /></svg>
                  </button>
                </div>
              </li>
            </ul>
            <p v-else-if="!hideGroupBody(group.id)" class="muted group-empty">{{ store.sessionLoading[group.tool.id] ? '正在读取…' : '暂无会话' }}</p>
          </section>
        </div>
          <div v-if="store.sessionRefreshBusy" class="session-mask" role="status" aria-live="polite">
            <span class="scan-spin" aria-hidden="true" />
            <span>正在刷新会话</span>
          </div>
        </div>
      </div>
    </div>

    <Teleport to="body">
      <div
        v-if="menu"
        class="ad-menu menu"
        role="menu"
        :style="{ left: menu.x + 'px', top: menu.y + 'px', width: MENU_WIDTH + 'px' }"
        @click.stop
        @contextmenu.prevent
      >
        <button
          type="button"
          role="menuitem"
          class="ad-menu-item"
          :class="{ 'is-focus': menu.focus === 0 }"
          :disabled="!menuCanRename()"
          @mouseenter="menu.focus = 0"
          @click="renameSession"
        >
          <span>重命名</span>
          <span class="ad-menu-hint">F2</span>
        </button>
        <button
          type="button"
          role="menuitem"
          class="ad-menu-item"
          :class="{ 'is-focus': menu.focus === 1 }"
          :disabled="!menuCopyId"
          :title="menuCopyId ?? (menuPending() ? '终端尚未报告会话 ID' : '此工具没有独立会话 ID')"
          @mouseenter="menu.focus = 1"
          @click="copySessionId"
        >
          <span>复制会话 ID</span>
        </button>
        <div class="ad-menu-sep" role="separator" />
        <button
          type="button"
          role="menuitem"
          class="ad-menu-item"
          :class="{ 'is-focus': menu.focus === 2 }"
          :disabled="!(menuCanCite() || menuCanContinueClaude())"
          @mouseenter="menu.focus = 2"
          @click="menu.toolId === 'claude' ? continueClaudeSession() : citeSession()"
        >
          <span>{{ menu.toolId === 'claude' ? '用其他账号继续…' : '引用片段' }}</span>
        </button>
        <div class="ad-menu-sep" role="separator" />
        <button
          type="button"
          role="menuitem"
          class="ad-menu-item"
          :class="{ 'is-focus': menu.focus === 3 }"
          :disabled="!menuLive()"
          @mouseenter="menu.focus = 3"
          @click="closeSession"
        >
          <span>关闭会话</span>
        </button>
        <button
          type="button"
          role="menuitem"
          class="ad-menu-item"
          :class="{ 'is-focus': menu.focus === 4 }"
          :disabled="!menuCanCloseAll()"
          @mouseenter="menu.focus = 4"
          @click="closeAllSessions()"
        >
          <span>关闭所有会话</span>
        </button>
        <div class="ad-menu-sep" role="separator" />
        <button
          type="button"
          role="menuitem"
          class="ad-menu-item ad-menu-item--danger"
          :class="{ 'is-focus': menu.focus === 5 }"
          :disabled="!menuCanDelete()"
          :title="menu.toolId === 'antigravity' ? '在 Antigravity 终端输入 /resume 管理会话' : undefined"
          @mouseenter="menu.focus = 5"
          @click="deleteSession"
        >
          <span>删除会话</span>
        </button>
      </div>
    </Teleport>
    <Teleport to="body">
      <div v-if="accountMenu" class="ad-menu menu account-menu" role="menu"
        :style="{ left: accountMenu.x + 'px', top: accountMenu.y + 'px', width: MENU_WIDTH + 'px' }" @click.stop>
        <button type="button" role="menuitem" class="ad-menu-item" @click="removeTarget = accountMenu.group; closeMenu()">从侧栏移除这个账号</button>
      </div>
      <ConfirmDialog :open="!!removeTarget" title="从侧栏移除账号分组？" :body="removeBody"
        action="移除分组" danger @close="removeTarget = null" @confirm="removeAccount" />
      <div v-if="archivesOpen" class="ad-mask" @click.self="archivesOpen = false">
        <section v-modal="() => archivesOpen = false" class="ad-dialog archive-dialog" role="dialog" aria-modal="true" aria-label="已移除的账号分组">
          <h2>已移除的账号分组</h2>
          <p v-if="!removedGroups.length" class="muted">这里还没有已移除的账号分组。</p>
          <ul v-else>
            <li v-for="group in removedGroups" :key="group.id">
              <span>{{ group.label }}</span>
              <button type="button" class="btn btn-ghost btn-small" @click="restoreAccount(group)">恢复并查看</button>
            </li>
          </ul>
          <button type="button" class="btn btn-ghost" data-modal-initial @click="archivesOpen = false">完成</button>
        </section>
      </div>
    </Teleport>
  </aside>
</template>

<style scoped>
.rail {
  position: relative;
  flex-shrink: 0;
  background: var(--ad-sidebar);
  min-width: 0;
  overflow: hidden;
}

.body {
  height: 100%;
  display: flex;
  flex-direction: column;
  min-height: 0;
}

.head,
.block-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  flex-wrap: nowrap;
}

.head {
  height: 36px;
  padding: 0 8px 0 12px;
}

.start-btn {
  display: flex;
  align-items: center;
  gap: 8px;
  width: calc(100% - 16px);
  height: 32px;
  margin: 0 8px 8px;
  padding: 0 10px;
  border-radius: 8px;
  color: var(--ad-text);
  text-align: left;
}

.start-btn:hover {
  background: var(--ad-hover);
}

.start-plus {
  width: 16px;
  color: var(--ad-muted);
}

.block {
  padding: 0 0 8px;
  border-bottom: 1px solid var(--ad-border);
}

.block--sessions {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  border-bottom: none;
}

.project-block { padding-bottom:0; }
.project-block:has([aria-expanded='true']) { border-bottom-color: transparent; }

.block-head {
  padding: 0 12px;
  height: 32px;
}

.session-head {
  display: grid;
  grid-template-columns: minmax(0, 1fr) auto auto auto;
  height: auto;
  min-height: 64px;
  flex-shrink: 0;
  column-gap: 8px;
  row-gap: 0;
}

.session-head .block-head-start { display: contents; }
.session-head .kicker { grid-area: 1 / 1; overflow: visible; }
.session-head .archive-btn { grid-area: 1 / 2; white-space:nowrap; }
.session-head .batch-btn { grid-area: 1 / 3; }
.session-head .refresh-btn { grid-area: 1 / 4; }
.session-head .tool-picker { grid-area: 2 / 1 / 3 / 3; }
.session-head .live-filter { grid-area: 2 / 3 / 3 / 5; justify-self: end; }
.session-head .tool-picker-btn { width: 100%; padding-left: 0; }


.fold-caret {
  width: 12px;
  height: 12px;
  flex-shrink: 0;
  fill: none;
  stroke: var(--ad-muted);
  stroke-width: 1.6;
  stroke-linecap: round;
  stroke-linejoin: round;
  transform: rotate(90deg);
}

.fold-caret.is-closed {
  transform: rotate(0deg);
}

.block-head-start {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  flex-wrap: nowrap;
}

.tool-picker {
  position: relative;
  min-width: 0;
}

.live-filter {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 28px;
  padding: 0 8px 0 6px;
  border-radius: var(--ad-radius-control);
  color: var(--ad-muted);
  font-size: 12px;
  line-height: 20px;
  flex-shrink: 0;
}

.live-filter:hover {
  color: var(--ad-text);
  background: var(--ad-hover);
}

.live-filter.is-on {
  color: var(--ad-text);
}

.live-filter-switch {
  width: 28px;
  height: 16px;
  padding: 2px;
  border-radius: 999px;
  background: var(--ad-faint);
  flex-shrink: 0;
  display: flex;
  align-items: center;
}

.live-filter.is-on .live-filter-switch {
  background: var(--ad-success);
}

.live-filter-thumb {
  width: 12px;
  height: 12px;
  border-radius: 50%;
  background: #fff;
  transform: translateX(0);
  transition: transform var(--ad-transition);
}

.live-filter.is-on .live-filter-thumb {
  transform: translateX(12px);
}

.live-filter-label {
  white-space: nowrap;
}

.live-filter-count {
  min-width: 16px;
  height: 16px;
  padding: 0 5px;
  border-radius: 999px;
  background: rgba(61, 154, 106, 0.16);
  color: var(--ad-success);
  font-size: 11px;
  line-height: 16px;
  text-align: center;
  font-variant-numeric: tabular-nums;
}

.tool-picker-btn {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  min-width: 0;
  max-width: 100%;
  height: 28px;
  padding: 0 8px 0 10px;
  border: 1px solid transparent;
  border-radius: var(--ad-radius-control);
  color: var(--ad-text);
  font-size: 12px;
  line-height: 20px;
  white-space: nowrap;
}

.tool-picker-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.tool-picker-mark {
  width: 16px;
  height: 16px;
  flex-shrink: 0;
}

.tool-picker-btn:hover,
.tool-picker-btn.is-open {
  background: var(--ad-hover);
}

.tool-picker-chevron {
  width: 10px;
  height: 10px;
  flex-shrink: 0;
  fill: none;
  stroke: var(--ad-muted);
  stroke-width: 1.4;
  stroke-linecap: square;
  stroke-linejoin: miter;
  transition: transform var(--ad-transition);
}

.tool-picker-btn.is-open .tool-picker-chevron {
  transform: rotate(180deg);
}

.tool-picker-menu {
  position: absolute;
  top: calc(100% + 6px);
  left: 0;
  z-index: 50;
  min-width: 148px;
  animation: ad-rise 140ms ease;
}

@media (prefers-reduced-motion: reduce) {
  .tool-picker-menu {
    animation: none;
  }
}

.tool-picker-check {
  color: var(--ad-muted);
  font-size: 12px;
}

.kicker {
  margin: 0;
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
  white-space: nowrap;
}

.text-btn {
  padding: 0 4px;
  height: 28px;
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
}

.batch-btn {
  min-width: 28px;
}

.batch-label {
  white-space: nowrap;
}

.batch-btn.is-on {
  color: var(--ad-text);
}

.refresh-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  min-width: 28px;
  overflow: hidden;
}

.refresh-icon {
  width: 0;
  height: 14px;
  opacity: 0;
  flex-shrink: 0;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
  overflow: hidden;
  transition:
    width var(--ad-transition),
    opacity var(--ad-transition);
}

.refresh-label {
  overflow: hidden;
  max-width: 3em;
  white-space: nowrap;
  transition:
    max-width var(--ad-transition),
    opacity var(--ad-transition);
}

.refresh-btn.is-scanning .refresh-icon {
  width: 14px;
  opacity: 1;
  animation: ad-scan-spin 700ms linear infinite;
}

.text-btn:hover:not(:disabled) {
  color: var(--ad-text);
}


.muted,
.group-empty,
.group-error p {
  font-size: 12px;
  line-height: 18px;
  color: var(--ad-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}


.toolbar {
  display: flex;
  flex-direction: column;
  gap: 8px;
  padding: 4px 12px 0;
}

.search,
.toolbar .btn {
  width: 100%;
}

.search {
  border-radius: var(--ad-radius-control);
}

.batch-bar {
  display: flex;
  align-items: center;
  gap: 4px;
  min-height: 28px;
}

.batch-count {
  flex: 1;
  min-width: 0;
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
  font-variant-numeric: tabular-nums;
}

.batch-delete {
  color: var(--ad-error);
}

.batch-delete:disabled,
.batch-bar .text-btn:disabled {
  opacity: 0.4;
}

.row-check {
  display: flex;
  align-items: center;
  justify-content: center;
  width: 28px;
  height: 38px;
  flex-shrink: 0;
  margin-left: 4px;
}

.row-check input {
  width: 14px;
  height: 14px;
  margin: 0;
  accent-color: var(--ad-text);
}

.row--picked {
  background: var(--ad-hover);
}

.session-empty {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
  gap: 8px;
  align-items: center;
  justify-content: center;
  padding: 12px;
  text-align: center;
  white-space: normal;
}

.session-empty p { margin: 0; }

.session-pane {
  position: relative;
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.groups {
  flex: 1;
  min-height: 0;
  overflow: auto;
  padding: 8px 12px 16px;
}

.session-mask {
  position: absolute;
  bottom: 8px;
  left: 50%;
  transform: translateX(-50%);
  z-index: 2;
  display: flex;
  align-items: center;
  justify-content: center;
  gap: 8px;
  padding: 8px 12px;
  border: 1px solid var(--ad-border);
  border-radius: var(--ad-radius-control);
  background: var(--ad-float-solid);
  white-space: nowrap;
  pointer-events: none;
  color: var(--ad-muted);
  font-size: 12px;
  line-height: 18px;
}

.session-mask .scan-spin {
  width: 12px;
  height: 12px;
}

.group {
  margin-bottom: 12px;
}

.group-head { display:flex; align-items:center; margin:0 4px 4px 8px; }
.group-more { flex-shrink:0; height:24px; width:24px; color:var(--ad-muted); border-radius:4px; }
.group-more:hover { background:var(--ad-hover); color:var(--ad-text); }
.group-title {
  display: flex;
  align-items: center;
  gap: 6px;
  flex: 1;
  min-width: 0;
  height: 24px;
  padding: 0 4px;
  border-radius: var(--ad-radius-control);
  font-size: 11px;
  line-height: 20px;
  color: var(--ad-muted);
}

.group-title:hover {
  color: var(--ad-text);
  background: var(--ad-hover);
}

.group-title .fold-caret {
  width: 10px;
  height: 10px;
}

.group-mark {
  width: 14px;
  height: 14px;
  flex-shrink: 0;
}

.group-label {
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.group-count {
  margin-left: auto;
  font-variant-numeric: tabular-nums;
  color: var(--ad-faint);
}

.scan-spin {
  width: 12px;
  height: 12px;
  border: 1.5px solid var(--ad-border-strong);
  border-top-color: var(--ad-text);
  border-radius: 50%;
  animation: ad-scan-spin 700ms linear infinite;
}

@keyframes ad-scan-spin {
  to {
    transform: rotate(360deg);
  }
}

@media (prefers-reduced-motion: reduce) {
  .scan-spin {
    animation: none;
    border-color: var(--ad-muted);
  }
}

.group-error,
.group-empty,
.pad {
  padding: 0 12px;
}

.sessions {
  list-style: none;
  margin: 0;
  padding: 0;
}

.sessions--nested {
  padding-left: 36px;
}

.row {
  display: flex;
  align-items: center;
  margin-bottom: 3px;
  border-radius: 10px;
}

.row:hover {
  background: var(--ad-hover);
}

.row--current {
  background: var(--ad-selected);
  box-shadow: inset 0 0 0 1px var(--ad-selected-ring);
}

.row--current .row-title {
  color: var(--ad-selected-ink);
}



.row-main {
  flex: 1;
  min-width: 0;
  display: flex;
  align-items: center;
  gap: 10px;
  height: 38px;
  padding: 0 12px;
  text-align: left;
}

.row-title {
  flex: 1;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.row-time {
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
  font-variant-numeric: tabular-nums;
  flex-shrink: 0;
  white-space: nowrap;
}

.row-more { flex-shrink: 0; width: 24px; height: 28px; margin-right: 4px; padding: 4px; border-radius: 4px; opacity: 0; color: var(--ad-muted); }
.row-more svg { width: 16px; height: 16px; fill: currentColor; }
.row:hover .row-more, .row:focus-within .row-more { opacity: 1; }
.row-more:hover { color: var(--ad-text); background: var(--ad-hover); }
.group-error p { white-space: normal; overflow-wrap: anywhere; }
@media (hover: none) { .row-more { opacity: 1; } }

.rename {
  flex: 1;
  min-width: 0;
  height: 30px;
  padding: 0 8px;
}

.state,
.skel {
  padding: 16px;
}

.state p {
  margin: 0 0 16px;
  color: var(--ad-muted);
}

.state-actions {
  display: flex;
  gap: 8px;
}

.skel-row {
  height: 28px;
  margin-bottom: 8px;
  border-radius: 8px;
  background: var(--ad-hover);
}

.icon-btn {
  width: 28px;
  height: 28px;
  color: var(--ad-muted);
  border-radius: 8px;
}

.icon-btn:hover {
  color: var(--ad-text);
  background: var(--ad-hover);
}

.collapsed-label {
  writing-mode: vertical-rl;
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
  letter-spacing: 2px;
}

.menu {
  position: fixed;
  z-index: 80;
}
.archive-dialog { width:440px; max-width:calc(100vw - 32px); }
.archive-dialog ul { list-style:none; margin:12px 0; padding:0; max-height:50vh; overflow:auto; }
.archive-dialog li { display:flex; align-items:center; justify-content:space-between; gap:12px; padding:6px 0; border-bottom:1px solid var(--ad-border); }
.archive-dialog li span { overflow-wrap:anywhere; min-width:0; }
.archive-dialog li button { flex-shrink:0; }
.archive-dialog > button { display:block; margin:12px 0 0 auto; }
</style>
