<script setup lang="ts">
import { computed, defineAsyncComponent, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import CiteTurnDialog from './components/CiteTurnDialog.vue'
import SessionHistoryDialog from './components/SessionHistoryDialog.vue'
import ConfirmDialog from './components/ConfirmDialog.vue'
import AppExitDialog from './components/AppExitDialog.vue'
import DocRail from './components/DocRail.vue'
import LaunchStrip from './components/LaunchStrip.vue'
import MarkdownPreviewDialog from './components/MarkdownPreviewDialog.vue'
import PaneGutter from './components/PaneGutter.vue'
import ProjectDialog from './components/ProjectDialog.vue'
import NewSessionDialog from './components/NewSessionDialog.vue'
import SettingsDrawer from './components/SettingsDrawer.vue'
import BridgePane from './components/BridgePane.vue'
import BridgeSideBar from './components/BridgeSideBar.vue'
import SideBar from './components/SideBar.vue'
import CcswitchDialog from './components/CcswitchDialog.vue'
import AntigravityToolsInstallDialog from './components/AntigravityToolsInstallDialog.vue'
import VersionDrawer from './components/VersionDrawer.vue'
import DeepseekKeyDialog from './components/DeepseekKeyDialog.vue'
import ClaudeAccountDialog from './components/ClaudeAccountDialog.vue'
import AntigravityAccountDialog from './components/AntigravityAccountDialog.vue'
import ClaudeContinueDialog from './components/ClaudeContinueDialog.vue'
import GrokAccountDialog from './components/GrokAccountDialog.vue'
import StatusBar from './components/StatusBar.vue'
import WindowResizeFrame from './components/WindowResizeFrame.vue'
import TitleBar from './components/TitleBar.vue'
import DshWebPane from './components/DshWebPane.vue'
import OmpPane from './components/OmpPane.vue'
import { messageText, ompState, startOmpService, stopOmpService } from './lib/omp'
import { rememberOmpMode } from './lib/ompMode'
import { canBrowseSessionHistory, shouldOpenSessionHistory } from './lib/sessionPromptHistory'
import TerminalPane from './components/TerminalPane.vue'
import TextConvertFab from './components/TextConvertFab.vue'
import UsagePane from './components/UsagePane.vue'
const PostToolWorkspace = defineAsyncComponent(() => import('./components/PostToolWorkspace.vue'))
const postToolOpened = ref(false)
import * as api from './lib/api'
import {
  beginPaneDrag,
  docRailPaneWidth,
  endPaneDrag,
  layout,
  paneDragging,
  resizeDocRail,
  resizeSidebar,
  toggleDocRail
} from './lib/layout'
import { DSH_FIXED_SESSION_ID, DSH_FIXED_SESSION_TITLE, isFixedDshSession } from './lib/dsh'
import { isDshWeb, liveOfProject } from './lib/livePty'
import {
  activeLive,
  emitSessionDone,
  reconcileOmpBindings,
  boot,
  deleteCurrentSession,
  deleteSessions,
  dropProject,
  bindLiveSession,
  findLiveForSession,
  findVisibleSession,
  markPtyExit,
  markWindowBlurred,
  dismissDoneNotice,
  openDoneNotice,
  noteGrokAccountChange,
  pauseDshEmbed,
  refreshAfterWindowFocus,
  refreshSessions,
  rememberOpened,
  renameCurrentSession,
  saveAppSettings,
  saveProject,
  selectProject,
  selectedProject,
  setSessionToolFilter,
  setToolProbes,
  showToast,
  store,
  watchPendingSession
} from './lib/store'
import { isPendingSessionId, resolveOpenTarget } from './lib/liveBind'
import { canPhysicallyDeleteSession } from './lib/sessionBatch'
import { refreshCodexThreads } from './lib/pipeline'
import type { ClaudeContinuation, ProjectDraft, SessionDoc, ToolId, OmpLaunchMode } from './lib/types'
import { appearanceFromSettings, resolvedTheme, systemPrefersLight } from './lib/appearance'
import { startVersionService, stopVersionService } from './lib/versionService'

const projectOpen = ref(false)
watch(() => store.appMode, mode => { if (mode === 'postTool') postToolOpened.value = true }, { immediate: true })
const editing = ref(false)
const settingsOpen = ref(false)
const versionOpen = ref(false)
const ccswitchOpen = ref(false)
const antigravityToolsInstallOpen = ref(false)
const accountOpen = ref(false)
const claudeAccountOpen = ref(false)
const antigravityAccountOpen = ref(false)
const claudeContinuation = ref<{ projectId: string; sessionId: string; title: string } | null>(null)
const deepseekOpen = ref(false)
const ccswitchBusy = ref(false)
const antigravityToolsOpening = ref(false)
const confirmOpen = ref(false)
const confirmMode = ref<'remove' | 'close' | 'delete' | 'delete-many' | 'close-all'>('remove')
const closingProjectId = ref('')
const removingId = ref('')
const closingPtyId = ref('')
const deletingSession = ref<{ sessionId: string; toolId: ToolId; title: string } | null>(null)
const deletingMany = ref<{ sessionId: string; toolId: ToolId; title: string }[]>([])
const renamingId = ref('')
const renameDraft = ref('')

watch(renamingId, (id, prev) => {
  store.renamingSessionId = id
  if (prev && !id) void refreshSessions({ silent: true })
})
const projectDialog = ref<{ stopSave: () => void } | null>(null)
const settingsDialog = ref<{ stopSave: () => void } | null>(null)
const termRef = ref<{ dispose: (id: string) => void; fitActive: (force?: boolean) => void; focusActive: () => void; redrawActive: () => Promise<void>; scrollToBottom: () => void } | null>(null)
const ompRef = ref<{ scrollToBottom: () => Promise<void>; focusComposer: () => void } | null>(null)
const consoleWs = ref<HTMLElement | null>(null)
const bridgeWs = ref<HTMLElement | null>(null)
const paneLoading = ref(false)
const paneLoadingText = ref('正在打开会话')
const newSessionOpen = ref(false)
const ompResume=ref<{sessionId:string;projectId:string;title:string;profileId?:string}|null>(null)
watch(newSessionOpen,open=>{if(!open)ompResume.value=null})
const reopenNewSession = ref(false)
const previewDoc = ref<SessionDoc | null>(null)
const previewOpen = ref(false)
const citeOpen = ref(false)
const citeSession = ref<{ sessionId: string; toolId: ToolId; title: string } | null>(null)
const historyOpen = ref(false)

const activeOmpPrompts = computed(() => {
  const live = activeLive.value
  if (!live || live.kind !== 'ompRpc') return []
  const msgs = ompState.sessions[live.ptyId]?.messages ?? []
  return msgs
    .filter((item) => item.role === 'user')
    .map((item) => messageText(item.content).trim())
    .filter(Boolean)
    .reverse()
})

function hasBlockingModal() {
  return (
    projectOpen.value ||
    settingsOpen.value ||
    versionOpen.value ||
    ccswitchOpen.value ||
    antigravityToolsInstallOpen.value ||
    accountOpen.value ||
    claudeAccountOpen.value ||
    antigravityAccountOpen.value ||
    Boolean(claudeContinuation.value) ||
    deepseekOpen.value ||
    confirmOpen.value ||
    newSessionOpen.value ||
    previewOpen.value ||
    citeOpen.value
  )
}

function openSessionHistory() {
  if (store.appMode !== 'console' || hasBlockingModal()) return
  if (!canBrowseSessionHistory(activeLive.value)) return
  historyOpen.value = true
}

function closeSessionHistory() {
  if (!historyOpen.value) return
  historyOpen.value = false
  void nextTick(() => {
    requestAnimationFrame(() => {
      if (store.appMode !== 'console') return
      if (activeLive.value?.kind === 'ompRpc') ompRef.value?.focusComposer()
      else termRef.value?.focusActive()
    })
  })
}

function onGlobalHistoryKey(event: KeyboardEvent) {
  if (event.defaultPrevented || !shouldOpenSessionHistory(event)) return
  if (historyOpen.value) {
    event.preventDefault()
    closeSessionHistory()
    return
  }
  if (store.appMode !== 'console' || hasBlockingModal() || !canBrowseSessionHistory(activeLive.value)) return
  event.preventDefault()
  openSessionHistory()
}

const removingProject = computed(() => store.projects.find((item) => item.id === removingId.value))

onMounted(() => {
  void boot()
  if(api.isTauri) void startOmpService(s=>{
    if(!s.info.alive){markPtyExit(s.runtimeId);if(s.error)showToast(s.error);return}
    const i=store.live.findIndex(l=>l.ptyId===s.runtimeId);
    const previous=i>=0?store.live[i]:undefined;
    const live={...s.info,runtimeId:s.runtimeId,profileId:s.profileId,busy:!s.settled};
    rememberOmpMode(live);
    if(i>=0) store.live[i]=live; else if(live.alive) store.live.push(live);
    reconcileOmpBindings();
    if(live.sessionId && (previous?.sessionId!==live.sessionId || previous?.title!==live.title)) void refreshSessions({silent:true});
    if(store.activePtyId===s.runtimeId && live.sessionId) store.focusedSession={toolId:'omp',sessionId:live.sessionId,title:live.title};
  },id=>{const live=store.live.find(l=>l.ptyId===id);if(live) void emitSessionDone(live);void refreshSessions({silent:true})})
  void startVersionService()
  void nextTick().then(() => {
    requestAnimationFrame(() => {
      void api.revealMainWindow()
    })
  })
  window.addEventListener('focus', refreshAfterWindowFocus)
  window.addEventListener('blur', markWindowBlurred)
  window.addEventListener('keydown', onGlobalHistoryKey)
})

onUnmounted(() => {
  stopVersionService()
  stopOmpService()
  window.removeEventListener('focus', refreshAfterWindowFocus)
  window.removeEventListener('blur', markWindowBlurred)
  window.removeEventListener('keydown', onGlobalHistoryKey)
})

async function onSelectProject(id: string) {
  await selectProject(id)
  if (store.appMode === 'console') await finishPaneReady()
}

async function onSelectBridgeProject(id: string) {
  await selectProject(id)
  void refreshCodexThreads()
}

function openAdd() {
  editing.value = false
  projectOpen.value = true
}

function onAddProjectFromSession() {
  newSessionOpen.value = false
  reopenNewSession.value = true
  openAdd()
}

function openEdit(id: string) {
  if (store.selectedProjectId !== id) {
    void onSelectProject(id)
  }
  editing.value = true
  projectOpen.value = true
}

async function onSaveProject(draft: ProjectDraft) {
  const editingNow = editing.value
  try {
    await saveProject(draft, editingNow ? selectedProject.value?.id : undefined)
    projectOpen.value = false
    showToast(editingNow ? '项目已保存' : '项目已添加')
    if (store.appMode === 'bridge') void refreshCodexThreads()
    if (!editingNow && reopenNewSession.value) {
      newSessionOpen.value = true
    }
    reopenNewSession.value = false
    void refreshSessions()
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err))
  } finally {
    projectDialog.value?.stopSave()
  }
}

function askRemove(id: string) {
  removingId.value = id
  confirmMode.value = 'remove'
  confirmOpen.value = true
}

function onSidebarDrag(clientX: number) {
  const el = store.appMode === 'bridge' ? bridgeWs.value : consoleWs.value
  const left = el?.getBoundingClientRect().left ?? 0
  resizeSidebar(clientX - left)
}

function onDocRailDrag(clientX: number) {
  const right = consoleWs.value?.getBoundingClientRect().right ?? 0
  resizeDocRail(right - clientX)
}

function openDocPreview(doc: SessionDoc) {
  previewDoc.value = doc
  previewOpen.value = true
}

function openCiteTurns(payload: { sessionId: string; toolId: ToolId; title?: string }) {
  const session = store.sessions.find((item) => item.id === payload.sessionId && item.toolId === payload.toolId)
  citeSession.value = {
    sessionId: payload.sessionId,
    toolId: payload.toolId,
    title: payload.title || session?.title || payload.sessionId
  }
  citeOpen.value = true
}

watch(
  () => store.appMode,
  async (mode) => {
    if (mode === 'bridge') {
      void refreshCodexThreads()
      return
    }
    await finishPaneReady()
  }
)

watch(
  () => store.activePtyId,
  async (id) => {
    historyOpen.value = false
    if (!id || paneLoading.value || store.appMode !== 'console') return
    await finishPaneReady()
  }
)

function liveForSession(sessionId: string, toolId: ToolId) {
  return findLiveForSession(sessionId, toolId)
}

function askClose() {
  closingPtyId.value = store.activePtyId
  confirmMode.value = 'close'
  confirmOpen.value = true
}

function onExitWindowClosed(id: string) {
  termRef.value?.dispose(id)
  if (store.live.some(item => item.ptyId === id)) markPtyExit(id, { userClosed: true, skipRefresh: true })
}

function askCloseSession(sessionId: string, toolId: ToolId) {
  const live = liveForSession(sessionId, toolId)
  if (!live) {
    showToast('这个会话没有打开的窗口')
    return
  }
  closingPtyId.value = live.ptyId
  confirmMode.value = 'close'
  confirmOpen.value = true
}

function askCloseAll(projectId?: string) {
  const id = projectId || store.selectedProjectId
  const items = liveOfProject(store.live, id)
  if (!items.length) {
    showToast('这个项目没有打开的会话')
    return
  }
  closingProjectId.value = id
  confirmMode.value = 'close-all'
  confirmOpen.value = true
}

function askDeleteSession(sessionId: string, toolId: ToolId) {
  if (isFixedDshSession(toolId, sessionId)) {
    showToast('DeepSeek 入口不能删除')
    return
  }
  if (isPendingSessionId(sessionId)) {
    showToast('这个会话还在写入磁盘，关掉终端即可')
    return
  }
  const session = store.sessions.find((item) => item.id === sessionId && item.toolId === toolId)
  deletingSession.value = {
    sessionId,
    toolId,
    title: session?.title ?? sessionId
  }
  confirmMode.value = 'delete'
  confirmOpen.value = true
}

function askDeleteSessions(items: { sessionId: string; toolId: ToolId }[]) {
  const rows = items
    .map((item) => {
      const session = store.sessions.find((row) => row.id === item.sessionId && row.toolId === item.toolId)
      return {
        sessionId: item.sessionId,
        toolId: item.toolId,
        title: session?.title ?? item.sessionId
      }
    })
    .filter((item) => canPhysicallyDeleteSession(item.toolId, item.sessionId))
  if (!rows.length) {
    showToast('没有可以删除的会话')
    return
  }
  deletingMany.value = rows
  confirmMode.value = 'delete-many'
  confirmOpen.value = true
}

async function onConfirm() {
  const closingAll = confirmMode.value === 'close-all'
  const closingOne = confirmMode.value === 'close'
  const closeAllItems = closingAll ? liveOfProject(store.live, closingProjectId.value) : []
  const deletingLive =
    confirmMode.value === 'delete' && deletingSession.value
      ? liveForSession(deletingSession.value.sessionId, deletingSession.value.toolId)
      : null
  const deletingManyLives =
    confirmMode.value === 'delete-many'
      ? deletingMany.value.map((item) => liveForSession(item.sessionId, item.toolId))
      : []
  const closingDsh =
    (closingAll && closeAllItems.some((item) => isDshWeb(item))) ||
    (closingOne &&
      isDshWeb(store.live.find((item) => item.ptyId === (closingPtyId.value || store.activePtyId)))) ||
    isDshWeb(deletingLive) ||
    deletingManyLives.some((item) => isDshWeb(item))
  if (closingDsh) {
    pauseDshEmbed()
    await api.dshEmbedClose()
  }
  confirmOpen.value = false
  if (confirmMode.value === 'remove' && removingProject.value) {
    const name = removingProject.value.name
    try {
      await dropProject(removingProject.value.id)
      showToast(`已移除 ${name}`)
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err))
    }
    return
  }
  if (confirmMode.value === 'close') {
    const id = closingPtyId.value || store.activePtyId
    if (!id) return
    await api.ptyKill(id)
    termRef.value?.dispose(id)
    markPtyExit(id, { userClosed: true })
    closingPtyId.value = ''
    if (closingDsh) await api.dshEmbedClose()
    return
  }
  if (confirmMode.value === 'close-all') {
    const items = closeAllItems
    closingProjectId.value = ''
    for (const item of items) {
      await api.ptyKill(item.ptyId)
      termRef.value?.dispose(item.ptyId)
      markPtyExit(item.ptyId, { userClosed: true })
    }
    await api.dshEmbedClose()
    showToast(items.length ? `已关闭 ${items.length} 个会话` : '没有打开的会话')
    return
  }
  if (confirmMode.value === 'delete' && deletingSession.value) {
    const target = deletingSession.value
    deletingSession.value = null
    const live = liveForSession(target.sessionId, target.toolId)
    if (live) {
      await api.ptyKill(live.ptyId)
      termRef.value?.dispose(live.ptyId)
      markPtyExit(live.ptyId, { userClosed: true, skipRefresh: true })
      if (isDshWeb(live)) await api.dshEmbedClose()
    }
    const session = store.sessions.find((item) => item.id === target.sessionId && item.toolId === target.toolId)
    if (!session) {
      showToast('这个会话已经不在列表里')
      return
    }
    try {
      await deleteCurrentSession(session)
    } catch (err) {
      showToast(err instanceof Error ? err.message : String(err))
    }
    return
  }
  if (confirmMode.value === 'delete-many' && deletingMany.value.length) {
    const targets = deletingMany.value.slice()
    deletingMany.value = []
    for (const target of targets) {
      const live = liveForSession(target.sessionId, target.toolId)
      if (!live) continue
      try {
        await api.ptyKill(live.ptyId)
        termRef.value?.dispose(live.ptyId)
        markPtyExit(live.ptyId, { userClosed: true, skipRefresh: true })
        if (isDshWeb(live)) await api.dshEmbedClose()
      } catch {
        /* 终端关不掉也继续删磁盘上的会话 */
      }
    }
    const sessions = targets
      .map((target) => store.sessions.find((item) => item.id === target.sessionId && item.toolId === target.toolId))
      .filter((item): item is NonNullable<typeof item> => Boolean(item))
    if (!sessions.length) {
      showToast('这些会话已经不在列表里')
      return
    }
    const result = await deleteSessions(sessions)
    if (!result.deleted && result.failed.length) {
      showToast(result.failed[0]?.message ?? '删除失败')
      return
    }
    if (result.failed.length) {
      showToast(`已从磁盘删除 ${result.deleted} 个，${result.failed.length} 个失败：${result.failed[0]?.message ?? ''}`)
      return
    }
    showToast(`已从磁盘删除 ${result.deleted} 个会话`)
  }
}

function startRename(payload: { sessionId: string; toolId: ToolId }) {
  if (isFixedDshSession(payload.toolId, payload.sessionId)) return
  const session = findVisibleSession(payload.sessionId, payload.toolId)
  renamingId.value = payload.sessionId
  store.renamingSessionId = payload.sessionId
  renameDraft.value = session?.title ?? ''
}

async function commitRename(payload: { sessionId: string; toolId: ToolId }) {
  const session = findVisibleSession(payload.sessionId, payload.toolId)
  const title = renameDraft.value.trim()
  renamingId.value = ''
  store.renamingSessionId = ''
  if (!session || !title || title === session.title) return
  try {
    await renameCurrentSession(session, title)
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err))
  }
}

function waitPaint() {
  return new Promise<void>((resolve) => {
    requestAnimationFrame(() => requestAnimationFrame(() => resolve()))
  })
}

async function finishPaneReady() {
  await nextTick()
  await waitPaint()
  termRef.value?.fitActive(true)
}

async function redrawTerminal() {
  try { await termRef.value?.redrawActive() }
  catch (error) { showToast(error instanceof Error ? error.message : String(error)) }
}

function scrollOmpToBottom() {
  if (activeLive.value?.toolId !== 'omp') return
  if (activeLive.value.kind === 'ompRpc') void ompRef.value?.scrollToBottom()
  else termRef.value?.scrollToBottom()
}

let openRequest = 0

async function openSession(sessionId?: string, toolId?: ToolId, profileId?: string, ompMode?:OmpLaunchMode) {
  const project = selectedProject.value
  if (!project) {
    newSessionOpen.value = true
    return
  }
  const tool = toolId ?? store.selectedTool
  const request = ++openRequest
  const stillSelected = () => request === openRequest && store.selectedProjectId === project.id
  paneLoading.value = false
  const requestedId = tool === 'dsh' ? DSH_FIXED_SESSION_ID : sessionId
  const session = requestedId ? store.sessions.find((item) => item.id === requestedId && item.toolId === tool) : undefined
  const target = resolveOpenTarget(store.live, {
    projectId: project.id,
    toolId: tool,
    sessionId: requestedId ?? null,
    sessionUpdatedAt: session?.updatedAt,
    account: session?.account
  })
  if (target.action === 'gone') {
    showToast('这个终端已关闭，请从全部会话打开已保存的记录')
    return
  }
  if (target.action === 'switch' ||
      (target.action === 'bind-and-switch' && await bindLiveSession(target.ptyId, target.sessionId, session?.title))) {
    const existing = store.live.find((item) => item.ptyId === target.ptyId)
    if (!existing || !stillSelected()) return
    if (!sessionId) void setSessionToolFilter(tool)
    if (existing.ptyId === store.activePtyId && target.action === 'switch') return
    rememberOpened(existing)
    await finishPaneReady()
    return
  }
  if(tool==='omp'&&!ompMode){
    store.selectedTool='omp'
    ompResume.value=target.sessionId?{sessionId:target.sessionId,projectId:project.id,title:session?.title||'OMP 会话',profileId:session?.profileId||session?.account?.id}:null
    newSessionOpen.value=true
    return
  }
  paneLoadingText.value = tool === 'dsh' ? '正在打开 DeepSeek Web' : '正在打开会话'
  paneLoading.value = true
  try {
    const opened = await api.ptyOpen({
      projectId: project.id,
      toolId: tool,
      profileId,
      ompMode,
      sessionId: target.sessionId,
      title: session?.title ?? (tool === 'dsh' ? DSH_FIXED_SESSION_TITLE : '新会话'),
      cols: 120,
      rows: 32,
      uiTheme: resolvedTheme(
        appearanceFromSettings(store.settings).theme,
        systemPrefersLight()
      )
    })
    rememberOpened({
      ptyId: opened.ptyId,
      key: opened.key,
      projectId: project.id,
      toolId: tool,
      sessionId: opened.sessionId ?? target.sessionId,
      title: tool === 'antigravity' ? session?.title ?? opened.title : opened.title,
      account: opened.account,
      sessionUpdatedAt: session?.updatedAt,
      alive: true,
      openedAt: opened.openedAt ?? Date.now(),
      kind: opened.kind ?? (tool === 'dsh' ? 'web' : 'pty'),
      url: opened.url ?? null
    }, stillSelected())
    if (!target.sessionId) watchPendingSession(opened.ptyId)
    if (stillSelected()) {
      if (!sessionId) void setSessionToolFilter(tool)
      await finishPaneReady()
    }
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err))
  } finally {
    if (request === openRequest) paneLoading.value = false
  }
}

function openClaudeContinuation(payload: { sessionId: string; toolId: ToolId }) {
  if (payload.toolId !== 'claude' || !store.selectedProjectId) return
  const session = store.sessions.find(row => row.id === payload.sessionId && row.toolId === 'claude')
  claudeContinuation.value = { projectId: store.selectedProjectId, sessionId: payload.sessionId, title: session?.title || 'Claude 会话' }
}

async function onClaudeContinued(result: ClaudeContinuation & { projectId: string }) {
  claudeContinuation.value = null
  await refreshSessions({ silent: true })
  showToast(`已复制会话，将使用「${result.accountName}」继续。`)
  if (store.selectedProjectId === result.projectId) await openSession(result.sessionId, 'claude')
}

function onAppContextMenu(event: MouseEvent) {
  const el = event.target as HTMLElement | null
  if (el?.closest('input, textarea, [contenteditable="true"]')) return
  event.preventDefault()
}

async function onEmptyStart(toolId?: ToolId) {
  if (!selectedProject.value) {
    if (!store.projects.length) {
      openAdd()
      return
    }
    newSessionOpen.value = true
    return
  }
  if (toolId) {
    await openSession(undefined, toolId)
    return
  }
  newSessionOpen.value = true
}

async function onCreateSession(payload: { projectId: string; toolId: ToolId; profileId?: string; ompMode?:OmpLaunchMode; sessionId?:string }) {
  newSessionOpen.value = false
  store.selectedTool = payload.toolId
  if (store.selectedProjectId !== payload.projectId) {
    const request = openRequest
    await selectProject(payload.projectId)
    if (request !== openRequest || store.selectedProjectId !== payload.projectId) return
  }
  await openSession(payload.sessionId, payload.toolId, payload.profileId, payload.ompMode)
}

async function onSaveSettings(settings: typeof store.settings) {
  const antigravityPathChanged = settings.antigravityPath !== store.settings.antigravityPath
  try {
    await saveAppSettings(settings)
    settingsOpen.value = false
    showToast('设置已保存')
    if (api.isTauri && antigravityPathChanged) {
      void api.probeTools().then(setToolProbes).catch(() => {})
      void refreshSessions({ silent: true })
    }
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err))
  } finally {
    settingsDialog.value?.stopSave()
  }
}

async function onCcswitchOpen() {
  if (ccswitchBusy.value) return
  ccswitchBusy.value = true
  try {
    if (!api.isTauri) {
      showToast('请在桌面端打开 CC Switch')
      ccswitchOpen.value = true
      return
    }
    const probe = await api.probeCcswitch()
    if (probe.found && probe.path) {
      await api.launchCcswitch(probe.path)
      showToast('已打开 CC Switch')
      return
    }
    showToast('未找到 CC Switch，请先安装或选择程序')
    ccswitchOpen.value = true
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err))
    ccswitchOpen.value = true
  } finally {
    ccswitchBusy.value = false
  }
}

function onCcswitchInstall() {
  ccswitchOpen.value = true
}

function onAntigravityToolsInstall() {
  antigravityAccountOpen.value = false
  antigravityToolsInstallOpen.value = true
}

async function onAntigravityToolsOpen() {
  if (antigravityToolsOpening.value) return
  antigravityToolsOpening.value = true
  try {
    await api.launchAntigravityManager()
    showToast('已打开 Antigravity Tools')
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err))
    onAntigravityToolsInstall()
  } finally {
    antigravityToolsOpening.value = false
  }
}

async function onGrokSwitched() {
  noteGrokAccountChange()
  const grokLive = store.live.filter((item) => item.toolId === 'grokbuild')
  for (const item of grokLive) {
    await api.ptyKill(item.ptyId)
    termRef.value?.dispose(item.ptyId)
    markPtyExit(item.ptyId)
  }
  if (grokLive.length) {
    showToast('已切换 Grok 账号，并关掉旧终端')
  } else {
    showToast('已切换 Grok 账号')
  }
  if (store.selectedTool === 'grokbuild') {
    void refreshSessions()
  }
}

async function onClaudeSwitched() {
  showToast('已更新 Claude 默认账号，新会话使用此账号')
  if (store.selectedTool === 'claude') {
    void refreshSessions()
  }
}

const antigravityDeleteNote = 'Antigravity 会一并删除所选会话下的子会话。'

const confirmCopy = () => {
  if (confirmMode.value === 'remove') {
    const name = removingProject.value?.name ?? '该项目'
    return {
      title: '移除项目',
      body: `移除项目 ${name} 后，只是从列表拿掉，不会删除磁盘上的代码或 CLI 会话。`,
      action: '移除项目'
    }
  }
  if (confirmMode.value === 'delete') {
    const name = deletingSession.value?.title ?? '该会话'
    const note = deletingSession.value?.toolId === 'antigravity' ? antigravityDeleteNote : ''
    return {
      title: '删除会话',
      body: `删除「${name}」后，磁盘上的对话也会删掉，不能再打开。若终端正开着，会先关掉。${note}`,
      action: '删除会话'
    }
  }
  if (confirmMode.value === 'delete-many') {
    const titles = deletingMany.value.map((item) => item.title)
    const preview = titles
      .slice(0, 5)
      .map((title) => `「${title}」`)
      .join('、')
    const extra = titles.length > 5 ? ` 等 ${titles.length} 个` : ''
    const note = deletingMany.value.some(item => item.toolId === 'antigravity') ? antigravityDeleteNote : ''
    return {
      title: '批量删除会话',
      body: `将从磁盘删除 ${preview}${extra}。对话记录会一并去掉，不能再打开。正在运行的终端会先关掉。${note}`,
      action: `删除 ${titles.length} 个`
    }
  }
  if (confirmMode.value === 'close-all') {
    const count = liveOfProject(store.live, closingProjectId.value).length
    return {
      title: '关闭所有会话',
      body: `将关闭本项目下 ${count} 个已打开的终端。对话还在磁盘上，可以再点会话打开。`,
      action: '全部关闭'
    }
  }
  const closing = store.live.find((item) => item.ptyId === closingPtyId.value)
  if (isDshWeb(closing)) {
    return {
      title: '关闭会话',
      body: '关闭后 DeepSeek Web 会结束。对话还在磁盘上，可以再点会话打开。',
      action: '关闭'
    }
  }
  return {
    title: '关闭会话',
    body: '关闭后这个终端会结束。对话还在磁盘上，可以再点会话打开。',
    action: '关闭会话'
  }
}
</script>

<template>
  <div class="app" @contextmenu="onAppContextMenu">
    <WindowResizeFrame />
    <TitleBar
      @versions="versionOpen = true"
      @accounts="accountOpen = true"
      @claude-accounts="claudeAccountOpen = true"
      @antigravity-accounts="antigravityAccountOpen = true"
      @deepseek="deepseekOpen = true"
      @ccswitch-open="onCcswitchOpen"
      @ccswitch-install="onCcswitchInstall"
      @antigravity-tools-open="onAntigravityToolsOpen"
      @antigravity-tools-install="onAntigravityToolsInstall"
    />
    <div class="workspaces">
      <div v-show="store.appMode === 'console'" ref="consoleWs" class="workspace">
        <SideBar
          :collapsed="layout.sidebarCollapsed"
          v-model:renaming="renamingId"
          v-model:draft="renameDraft"
          @add="openAdd"
          @edit="openEdit"
          @remove="askRemove"
          @select="onSelectProject"
          @create="newSessionOpen = true"
          @open="(payload) => openSession(payload.sessionId, payload.toolId)"
          @retry="refreshSessions"
          @settings="settingsOpen = true"
          @start-rename="startRename"
          @rename="commitRename"
          @close="(payload) => askCloseSession(payload.sessionId, payload.toolId)"
          @close-all="askCloseAll"
          @delete="(payload) => askDeleteSession(payload.sessionId, payload.toolId)"
          @delete-many="askDeleteSessions"
          @cite="openCiteTurns"
          @continue-claude="openClaudeContinuation"
        />
        <PaneGutter
          label="调整工作区宽度"
          :can-toggle="false"
          @start="beginPaneDrag"
          @drag="onSidebarDrag"
          @end="endPaneDrag"
        />
        <div class="main">
          <LaunchStrip
            :loading="paneLoading"
            :loading-text="paneLoadingText"
            @close="askClose"
            @redraw="redrawTerminal"
            @scroll-bottom="scrollOmpToBottom"
            @history="openSessionHistory"
          />
          <div class="term-stack">
            <div class="term-under" :class="{ 'is-covered': isDshWeb(activeLive) || activeLive?.kind === 'ompRpc' }">
              <TerminalPane
                ref="termRef"
                :loading="paneLoading"
                :loading-text="paneLoadingText"
                :font-size="store.settings.terminalFontSize"
                @start="onEmptyStart"
                @history="openSessionHistory"
              />
            </div>
            <div v-if="activeLive?.kind === 'ompRpc'" class="omp-over" :style="{right:docRailPaneWidth()+'px'}"><OmpPane ref="ompRef" :runtime-id="activeLive.ptyId" /></div>
            <div v-if="isDshWeb(activeLive)" class="dsh-over">
              <DshWebPane :url="activeLive?.url || ''" />
            </div>
            <div
              class="doc-layer"
              :class="{ 'is-collapsed': layout.docRailCollapsed, 'is-static': paneDragging }"
              :style="{ width: docRailPaneWidth() + 'px' }"
              :aria-hidden="layout.docRailCollapsed"
            >
              <PaneGutter
                v-show="!layout.docRailCollapsed"
                label="调整文档栏宽度"
                @start="beginPaneDrag"
                @drag="onDocRailDrag"
                @end="endPaneDrag"
                @toggle="toggleDocRail"
              />
              <DocRail
                :collapsed="layout.docRailCollapsed"
                @open="openDocPreview"
                @cite="openCiteTurns"
              />
            </div>
          </div>
        </div>
      </div>
      <div v-show="store.appMode === 'bridge'" ref="bridgeWs" class="workspace">
        <BridgeSideBar
          :collapsed="layout.sidebarCollapsed"
          @add="openAdd"
          @edit="openEdit"
          @remove="askRemove"
          @select="onSelectBridgeProject"
        />
        <PaneGutter
          label="调整工作区宽度"
          :can-toggle="false"
          @start="beginPaneDrag"
          @drag="onSidebarDrag"
          @end="endPaneDrag"
        />
        <BridgePane />
      </div>
      <div v-show="store.appMode === 'usage'" class="workspace usage-ws">
        <UsagePane @antigravity-accounts="antigravityAccountOpen = true" />
      </div>
      <div v-if="postToolOpened" v-show="store.appMode === 'postTool'" class="workspace usage-ws">
        <PostToolWorkspace :active="store.appMode === 'postTool'" />
      </div>
    </div>
    <StatusBar
      :docs-open="!layout.docRailCollapsed"
      @settings="settingsOpen = true"
      @refresh="refreshCodexThreads"
      @docs="toggleDocRail"
    />

    <NewSessionDialog
      :open="newSessionOpen"
      :resume="ompResume"
      @close="newSessionOpen = false"
      @create="onCreateSession"
      @add-project="onAddProjectFromSession"
    />
    <ProjectDialog
      ref="projectDialog"
      :visible="projectOpen"
      :project="editing ? selectedProject : null"
      :default-proxy-url="store.settings.defaultProxyUrl"
      @close="projectOpen = false; reopenNewSession = false"
      @save="onSaveProject"
    />
    <VersionDrawer
      :open="versionOpen"
      @close="versionOpen = false"
    />
    <CcswitchDialog
      :open="ccswitchOpen"
      @close="ccswitchOpen = false"
      @launched="showToast('已打开 CC Switch')"
    />
    <AntigravityToolsInstallDialog
      :open="antigravityToolsInstallOpen"
      @close="antigravityToolsInstallOpen = false"
    />
    <GrokAccountDialog
      :open="accountOpen"
      @close="accountOpen = false"
      @switched="onGrokSwitched"
    />
    <ClaudeAccountDialog
      :open="claudeAccountOpen"
      @close="claudeAccountOpen = false"
      @switched="onClaudeSwitched"
    />
    <AntigravityAccountDialog
      :open="antigravityAccountOpen"
      @close="antigravityAccountOpen = false"
      @install="onAntigravityToolsInstall"
    />
    <DeepseekKeyDialog :open="deepseekOpen" @close="deepseekOpen = false" />
    <ClaudeContinueDialog
      :open="!!claudeContinuation"
      :project-id="claudeContinuation?.projectId || ''"
      :session-id="claudeContinuation?.sessionId || ''"
      :title="claudeContinuation?.title || ''"
      @close="claudeContinuation = null"
      @accounts="claudeContinuation = null; claudeAccountOpen = true"
      @continued="onClaudeContinued"
    />
    <SettingsDrawer
      ref="settingsDialog"
      :open="settingsOpen"
      :settings="store.settings"
      @close="settingsOpen = false"
      @save="onSaveSettings"
    />
    <MarkdownPreviewDialog
      :open="previewOpen"
      :project-id="store.selectedProjectId"
      :doc="previewDoc"
      :tool-id="store.focusedSession?.toolId ?? store.selectedTool"
      :session-title="store.focusedSession?.title ?? ''"
      @close="previewOpen = false"
    />
    <CiteTurnDialog
      :open="citeOpen"
      :project-id="store.selectedProjectId"
      :tool-id="citeSession?.toolId ?? 'grokbuild'"
      :session-id="citeSession?.sessionId ?? ''"
      :session-title="citeSession?.title ?? ''"
      @close="citeOpen = false"
    />
    <SessionHistoryDialog
      :open="historyOpen"
      :project-id="activeLive?.projectId || store.selectedProjectId"
      :pty-id="activeLive?.ptyId || ''"
      :tool-id="activeLive?.toolId ?? store.selectedTool"
      :session-id="activeLive?.sessionId || ''"
      :session-title="activeLive?.title || ''"
      :local-prompts="activeOmpPrompts"
      @close="closeSessionHistory"
    />
    <ConfirmDialog
      :open="confirmOpen"
      :title="confirmCopy().title"
      :body="confirmCopy().body"
      :action="confirmCopy().action"
      danger
      @close="confirmOpen = false"
      @confirm="onConfirm"
    />
    <AppExitDialog @closed="onExitWindowClosed" />
    <TextConvertFab v-show="store.appMode === 'console'" />
    <div v-if="store.toast" class="toast" role="status">{{ store.toast }}</div>
    <button
      v-if="store.doneNotice"
      type="button"
      class="done-toast"
      aria-live="polite"
      :title="'打开 ' + store.doneNotice.title"
      @click="openDoneNotice"
    >
      <span class="done-toast-copy">
        <span class="done-toast-kicker">{{ store.doneNotice.toolLabel }}</span>
        <span class="done-toast-title">{{ store.doneNotice.title }} 已完成</span>
        <span v-if="store.doneNotice.projectName" class="done-toast-meta">{{ store.doneNotice.projectName }}</span>
      </span>
      <span
        class="done-toast-close"
        role="button"
        tabindex="-1"
        aria-label="关闭"
        @click.stop="dismissDoneNotice"
      >
        ×
      </span>
    </button>
  </div>
</template>

<style scoped>
.app {
  height: 100%;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: transparent;
}

.workspaces {
  flex: 1;
  min-height: 0;
  display: flex;
  flex-direction: column;
}

.workspace {
  flex: 1;
  min-height: 0;
  display: flex;
  overflow: hidden;
}

.usage-ws {
  overflow: hidden;
  background: var(--ad-ink);
}

.main {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  background: transparent;
}

.term-stack {
  position: relative;
  z-index: 0;
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
  isolation: isolate;
}

.term-under {
  flex: 1;
  min-width: 0;
  min-height: 0;
  display: flex;
  flex-direction: column;
  overflow: hidden;
}

.term-under.is-covered {
  visibility: hidden;
  pointer-events: none;
}

.dsh-over {
  position: absolute;
  inset: 0;
  z-index: 2;
  display: flex;
  min-width: 0;
  min-height: 0;
}

.doc-layer {
  position: absolute;
  top: 0;
  right: 0;
  bottom: 0;
  z-index: 4;
  max-width: 100%;
  display: flex;
  overflow: hidden;
  background: var(--ad-sidebar);
  border-left: 1px solid var(--ad-border);
  box-shadow: -8px 0 24px rgba(0, 0, 0, 0.4);
  transition: width var(--ad-pane-move);
}

.doc-layer.is-collapsed {
  border-left: none;
  box-shadow: none;
  pointer-events: none;
}

.doc-layer.is-static {
  transition: none;
}

.toast {
  position: fixed;
  top: 52px;
  left: 50%;
  transform: translateX(-50%);
  max-width: calc(100vw - 32px);
  max-height: calc(100vh - 80px);
  overflow: auto;
  overflow-wrap: anywhere;
  background: var(--ad-float-solid);
  border: 1px solid var(--ad-border-strong);
  border-radius: var(--ad-radius-pill);
  box-shadow: var(--ad-shadow-menu);
  padding: 8px 16px;
  font-size: 13px;
  z-index: 100;
}

.done-toast {
  position: fixed;
  right: 16px;
  bottom: 44px;
  z-index: 40;
  display: flex;
  align-items: flex-start;
  gap: 12px;
  width: 280px;
  padding: 12px 12px 12px 14px;
  text-align: left;
  background: var(--ad-float);
  border: 1px solid var(--ad-border);
  border-radius: var(--ad-radius-card);
  box-shadow: var(--ad-shadow-menu);
  color: var(--ad-text);
}

.done-toast:hover {
  background: var(--ad-hover);
}

.done-toast-copy {
  min-width: 0;
  flex: 1;
  display: flex;
  flex-direction: column;
  gap: 2px;
}

.done-toast-kicker {
  font-size: 11px;
  line-height: 16px;
  color: var(--ad-muted);
}

.done-toast-title {
  font-size: 13px;
  line-height: 20px;
}

.done-toast-meta {
  font-size: 12px;
  line-height: 18px;
  color: var(--ad-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.done-toast-close {
  width: 20px;
  height: 20px;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  flex-shrink: 0;
  border-radius: 6px;
  color: var(--ad-muted);
  font-size: 16px;
  line-height: 1;
}

.done-toast-close:hover {
  color: var(--ad-text);
  background: var(--ad-selected);
}
</style>

<style scoped>
.omp-over{position:absolute;inset:0;z-index:2;min-height:0;}
</style>
