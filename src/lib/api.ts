import { version as appPackageVersion } from '../../package.json'
import { isOmpRuntime, ompCommand, ompDraft, ompState } from './omp'
import { invoke } from '@tauri-apps/api/core'
import type { ClipboardPaste } from './termClipboard'
import { previewSpend } from './grokSpend'
import { emptyUsageDashboard, emptyUsageLogs } from './usage'
import type {
  AntigravityManagerState,
  AntigravityToolsInstallResult,
  AppSettings,
  AppState,
  AppUpdateInfo,
  AppUpgradeResult,
  CcswitchInstallResult,
  CcswitchLatest,
  CcswitchProbe,
  CodexProbe,
  CodexThreadList,
  DshBalance,
  DshKeyBundle,
  DshKeyStatus,
  CursorDevResult,
  GitSnapshot,
  ClaudeAccountList,
  ClaudeSessionAccounts,
  ClaudeContinuation,
  GrokAccountList,
  GrokSpend,
  GrokUsage,
  LivePtyInfo,
  ProjectDraft,
  PtyOpened,
  RenameKind,
  ReviewStartResult,
  ReviewTargetKind,
  SessionDoc,
  SessionDocBody,
  SessionListResult,
  SessionPrompt,
  SessionTurn,
  ToolId,
  ToolProbeMap,
  ToolVersionInfo,
  UpgradeResult,
  VersionAction,
  VersionTaskSnapshot,
  UsageDashboard,
  UsageExportResult,
  UsageLogPage,
  UsageQuery,
  UsageSyncResult
} from './types'

export const isTauri = typeof window !== 'undefined' && !!(window as Window & { __TAURI_INTERNALS__?: unknown }).__TAURI_INTERNALS__

export async function loadAppState(): Promise<AppState> {
  return invoke('load_app_state')
}

export async function saveSettings(settings: AppSettings): Promise<AppState> {
  return invoke('save_settings', { settings })
}

export async function addProject(draft: ProjectDraft): Promise<AppState> {
  return invoke('add_project', { draft })
}

export async function updateProject(draft: ProjectDraft & { id: string }): Promise<AppState> {
  return invoke('update_project', { draft })
}

export async function removeProject(projectId: string): Promise<AppState> {
  return invoke('remove_project', { projectId })
}

export async function folderLabel(path: string): Promise<string> {
  return invoke('folder_label', { path })
}

export async function clipboardWrite(text: string): Promise<boolean> {
  if (!text) return false
  if (isTauri) {
    try {
      await invoke('clipboard_write', { text })
      return true
    } catch {
      /* fall through to the web clipboard */
    }
  }
  if (typeof navigator !== 'undefined' && navigator.clipboard?.writeText) {
    try {
      await navigator.clipboard.writeText(text)
      return true
    } catch {
      /* copy is best-effort */
    }
  }
  return false
}

export async function clipboardRead(): Promise<string> {
  if (isTauri) {
    try {
      return await invoke('clipboard_read')
    } catch {
      /* fall through to the web clipboard */
    }
  }
  if (typeof navigator !== 'undefined' && navigator.clipboard?.readText) {
    try {
      return await navigator.clipboard.readText()
    } catch {
      return ''
    }
  }
  return ''
}

export async function clipboardReadContents(): Promise<ClipboardPaste> {
  if (isTauri) {
    try {
      return await invoke('clipboard_read_contents')
    } catch {
      /* fall through to text-only */
    }
  }
  return { text: await clipboardRead(), hasImage: false }
}

export async function revealMainWindow(): Promise<void> {
  if (!isTauri) return
  await invoke('reveal_main_window')
}

export async function notifyDesktop(title: string, body: string): Promise<boolean> {
  if (!isTauri || !title.trim()) return false
  try {
    const { isPermissionGranted, requestPermission, sendNotification } = await import(
      '@tauri-apps/plugin-notification'
    )
    let granted = await isPermissionGranted()
    if (!granted) granted = (await requestPermission()) === 'granted'
    if (!granted) return false
    sendNotification({ title, body })
    return true
  } catch {
    return false
  }
}

export async function setWindowFrost(frost: number): Promise<void> {
  if (!isTauri) return
  await invoke('set_window_frost', { frost })
}

export async function probeTools(): Promise<ToolProbeMap> {
  return invoke('probe_tools')
}

export async function listSessions(projectId: string, toolId: ToolId): Promise<SessionListResult> {
  return invoke('list_sessions', { projectId, toolId })
}

function previewDocs(toolId: ToolId): SessionDoc[] {
  if (toolId === 'dsh') return []
  const now = Date.now()
  const summary: SessionDoc = {
    kind: 'summary',
    title: '第 2 轮 · 优化文档阅读与会话归档',
    path: `agent-dock:round:${toolId}/preview/round-2`,
    relPath: null,
    updatedAt: now - 30000,
    source: toolId,
    round: 2,
    excerpt: '文档栏支持加宽和搜索；每轮总结独立保存，可通过目录和全屏阅读回看完整内容。',
    exists: true
  }
  const summaries = [summary, { ...summary, title: '第 1 轮 · 阅读项目文档并梳理实现计划', path: `agent-dock:round:${toolId}/preview/round-1`, round: 1, updatedAt: now - 600000, excerpt: '已阅读项目 Markdown 文档，整理了实现计划和需要验证的场景。' }]
  if (toolId === 'kimi') {
    return [
      ...summaries,
      {
        kind: 'plan',
        title: '写状态栏文案',
        path: 'D:\\preview\\kimi\\plans\\status-bar.md',
        relPath: null,
        updatedAt: now - 180000,
        source: 'kimi'
      }
    ]
  }
  return [
    ...summaries,
    {
      kind: 'plan',
      title: 'Plan',
      path: 'D:\\preview\\grok\\plan.md',
      relPath: null,
      updatedAt: now - 60000,
      source: 'grokbuild'
    },
    {
      kind: 'plan',
      title: '2026-09-11-cite-rail',
      path: 'D:\\idea_jidian_projects\\aitools\\docs\\superpowers\\plans\\2026-09-11-cite-rail.md',
      relPath: 'docs/superpowers/plans/2026-09-11-cite-rail.md',
      updatedAt: now - 120000,
      source: 'grokbuild'
    }
  ]
}

function previewDocBody(path: string): SessionDocBody {
  if (path.startsWith('agent-dock:summary:') || path.startsWith('agent-dock:round:')) {
    return {
      path,
      title: path.endsWith('round-1') ? '第 1 轮总结' : '第 2 轮总结',
      relPath: null,
      text: path.endsWith('round-1')
        ? '# 项目文档梳理\n\n已阅读项目 Markdown 文档，并整理实现计划。\n\n## 待验证\n\n- 会话中提到的路径和链接\n- 每轮总结的独立保存\n'
        : '# 文档体验优化\n\n文档栏支持加宽和搜索，点击卡片可阅读全文。\n\n## 每轮总结\n\n完整输出按会话和轮次独立保存，后续输出不会覆盖前面的记录。\n\n## 阅读方式\n\n支持目录定位、全屏阅读和 Markdown 原文切换。\n'
    }
  }
  if (path.endsWith('cite-rail.md')) {
    return {
      path,
      title: '2026-09-11-cite-rail',
      relPath: 'docs/superpowers/plans/2026-09-11-cite-rail.md',
      text: [
        '# 跨 CLI 引用',
        '',
        '- 右侧列出本 session 提到、读取和写入的 Markdown',
        '- 弹窗预览后写入目标终端提示行',
        '',
        '```mermaid',
        'flowchart TD',
        '  A[文档栏] --> B[预览 Markdown]',
        '  B --> C[引用到终端]',
        '```',
        ''
      ].join('\n')
    }
  }
  if (path.includes('kimi')) {
    return {
      path,
      title: '写状态栏文案',
      relPath: null,
      text: '# 状态栏\n\n用量一行：`Grok 剩 58% · 9/15 09:53 重置`。\n'
    }
  }
  return {
    path,
    title: 'Plan',
    relPath: null,
    text: [
      '# 修窗口圆角',
      '',
      '1. 先改 token',
      '2. 再核对毛玻璃',
      '',
      '```flowchart',
      'TD',
      '  Start[开始] --> Token[改 token]',
      '  Token --> Glass[核对毛玻璃]',
      '```',
      ''
    ].join('\n')
  }
}

function previewTurns(toolId: ToolId): SessionTurn[] {
  if (toolId === 'opencode') return []
  const user = toolId === 'kimi' ? '把状态栏文案写短一点' : '修窗口圆角和毛玻璃'
  const assistant = toolId === 'kimi' ? '用量一行放在状态栏右侧，失败时保留上次结果。' : '已经把圆角和透明度改到现有 token。'
  return [
    { id: 't-0', role: 'user', excerpt: user, text: user },
    { id: 't-1', role: 'assistant', excerpt: assistant, text: assistant }
  ]
}

function previewPrompts(toolId: ToolId): SessionPrompt[] {
  if (toolId === 'dsh') return []
  const now = Date.now()
  return [
    {
      id: 'p-2',
      round: 2,
      excerpt: '把状态栏文案写短一点，顺便补上单元测试',
      text: '把状态栏文案写短一点，顺便补上单元测试',
      updatedAt: now - 30_000
    },
    {
      id: 'p-1',
      round: 1,
      excerpt: '排查窗口圆角和毛玻璃在浅色主题下的对比度问题',
      text: '排查窗口圆角和毛玻璃在浅色主题下的对比度问题\n重点看侧栏与悬浮框边界',
      updatedAt: now - 180_000
    }
  ]
}

export async function listSessionDocs(
  projectId: string,
  toolId: ToolId,
  sessionId: string
): Promise<SessionDoc[]> {
  if (!isTauri) return previewDocs(toolId)
  return invoke('list_session_docs', { projectId, toolId, sessionId })
}

export async function readSessionDoc(projectId: string, path: string): Promise<SessionDocBody> {
  if (!isTauri) return previewDocBody(path)
  return invoke('read_session_doc', { projectId, path })
}

export async function readSessionDocAsset(
  projectId: string,
  docPath: string,
  assetRef: string
): Promise<string> {
  if (!isTauri) throw new Error('浏览器预览模式不支持读取本地图片。')
  return invoke('read_session_doc_asset', { projectId, docPath, assetRef })
}

export async function openSessionHtml(projectId: string, path: string): Promise<void> {
  if (!isTauri) throw new Error('请在 Agent Dock 桌面端打开本地文件。')
  return invoke('open_session_html', { projectId, path })
}

export async function listSessionTurns(
  projectId: string,
  toolId: ToolId,
  sessionId: string
): Promise<SessionTurn[]> {
  if (!isTauri) return previewTurns(toolId)
  return invoke('list_session_turns', { projectId, toolId, sessionId })
}

export async function listSessionPrompts(
  projectId: string,
  toolId: ToolId,
  sessionId: string
): Promise<SessionPrompt[]> {
  if (!isTauri) return previewPrompts(toolId)
  return invoke('list_session_prompts', { projectId, toolId, sessionId })
}

export async function renameSession(
  projectId: string,
  toolId: ToolId,
  sessionId: string,
  title: string
): Promise<{ kind: RenameKind }> {
  return invoke('rename_session', { projectId, toolId, sessionId, title })
}

export async function deleteSession(projectId: string, toolId: ToolId, sessionId: string): Promise<void> {
  return invoke('delete_session', { projectId, toolId, sessionId })
}

export async function ptyOpen(payload: {
  projectId: string
  toolId: ToolId
  sessionId?: string | null
  title: string
  cols: number
  rows: number
  uiTheme?: 'light' | 'dark'
  profileId?: string
  ompMode?: import('./types').OmpLaunchMode
}): Promise<PtyOpened> {
  return invoke('pty_open', payload)
}

export async function ptyWrite(ptyId: string, data: string): Promise<void> {
  if (!isTauri) return
  if (isOmpRuntime(ptyId)) {
    const submit=data.endsWith('\r'); const text=data.replace(/^\x1b\[200~/,'').replace(/\x1b\[201~\r?$/,'');
    return writeSessionText(ptyId,text,submit);
  }
  return invoke('pty_write', { ptyId, data })
}

export async function ptyAck(ptyId: string, bytes: number): Promise<void> {
  if (!isTauri) return
  return invoke('pty_ack', { ptyId, bytes })
}

export async function ptyResetOutput(): Promise<void> {
  if (!isTauri) return
  return invoke('pty_reset_output')
}

export async function ptyResize(ptyId: string, cols: number, rows: number): Promise<void> {
  if (!isTauri) return
  if (isOmpRuntime(ptyId)) return
  return invoke('pty_resize', { ptyId, cols, rows })
}

export async function ptyKill(ptyId: string): Promise<void> {
  if (!isTauri) return
  return invoke('pty_kill', { ptyId })
}

export interface ExitWindow {
  id: string
  title: string
  projectId: string | null
  account: string | null
}

export const pendingAppExit = () => invoke<ExitWindow[] | null>('pending_app_exit')
export const cancelAppExit = () => invoke<void>('cancel_app_exit')
export const finishAppExit = () => invoke<ExitWindow[]>('finish_app_exit')

export type DshEmbedBounds = {
  x: number
  y: number
  width: number
  height: number
}

export async function dshEmbedOpen(
  url: string,
  bounds: DshEmbedBounds,
  themeScript?: string
): Promise<void> {
  if (!isTauri) return
  return invoke('dsh_embed_open', { url, bounds, themeScript })
}

export async function dshEmbedSetBounds(bounds: DshEmbedBounds): Promise<void> {
  if (!isTauri) return
  return invoke('dsh_embed_set_bounds', { bounds })
}

export async function dshEmbedSetVisible(visible: boolean): Promise<void> {
  if (!isTauri) return
  return invoke('dsh_embed_set_visible', { visible })
}

export async function dshEmbedClose(): Promise<void> {
  if (!isTauri) return
  return invoke('dsh_embed_close')
}

export async function dshEmbedApplyTheme(script: string): Promise<void> {
  if (!isTauri) return
  return invoke('dsh_embed_apply_theme', { script })
}

export type FlowScriptResult = { exitCode: number | null; output: string; timedOut: boolean; canceled: boolean }

export async function flowScriptRun(args: { runId: string; projectId: string; command: string; timeoutSecs: number }): Promise<FlowScriptResult> {
  return invoke('flow_script_run', args)
}

export async function flowScriptStop(runId: string): Promise<void> {
  return invoke('flow_script_stop', { runId })
}

export async function ptySwitchSession(ptyId: string, sessionId: string): Promise<LivePtyInfo> {
  return invoke('pty_switch_session', { ptyId, sessionId })
}

export async function ptyBindSession(
  ptyId: string,
  sessionId: string,
  title?: string | null
): Promise<LivePtyInfo> {
  if (!isTauri) {
    return {
      ptyId,
      key: '',
      projectId: '',
      toolId: 'grokbuild',
      sessionId,
      title: title || '新会话',
      alive: true,
      openedAt: Date.now()
    }
  }
  return invoke('pty_bind_session', { ptyId, sessionId, title: title ?? null })
}

export async function listLivePtys(): Promise<LivePtyInfo[]> {
  return invoke<LivePtyInfo[]>('list_live_ptys').then(rows=>rows.map(row=>({...row,runtimeId:row.ptyId,profileId:row.toolId==='omp'?row.account?.id:undefined,busy:row.kind==='ompRpc'?!(ompState.sessions[row.ptyId]?.settled??true):undefined})))
}

export async function appVersion(): Promise<string> {
  if (!isTauri) return appPackageVersion
  return invoke('app_version')
}

export async function checkAppUpdate(proxyUrl?: string): Promise<AppUpdateInfo> {
  if (!isTauri) {
    return {
      localVersion: appPackageVersion,
      latestVersion: appPackageVersion,
      compare: '已是最新',
      kind: 'win-setup',
      kindLabel: 'Windows 安装包',
      assetName: `AgentDock-${appPackageVersion}-Setup.exe`,
      htmlUrl: 'https://github.com/aodaokai52545856/agent-dock/releases/latest'
    }
  }
  return invoke('check_app_update', { proxyUrl: proxyUrl ?? null })
}

export async function versionTaskState(): Promise<VersionTaskSnapshot> {
  if (!isTauri) return { revision: 0, batchId: '', readyVersion: null, tasks: [] }
  return invoke('version_task_state')
}

export async function startVersionTasks(targets: string[], action: VersionAction, proxyUrl: string): Promise<VersionTaskSnapshot> {
  if (!isTauri) throw new Error('浏览器预览不能安装或升级本机软件，请在桌面端操作。')
  return invoke('start_version_tasks', { targets, action, proxyUrl })
}

export async function upgradeApp(proxyUrl?: string): Promise<AppUpgradeResult> {
  if (!isTauri) return { ok: false, log: '浏览器预览无法更新桌面客户端。', restart: false }
  return invoke('upgrade_app', { proxyUrl: proxyUrl || null })
}

export async function hostPlatform(): Promise<'macos' | 'windows' | 'linux'> {
  if (!isTauri) return detectBrowserOs()
  return invoke('host_platform')
}

function detectBrowserOs(): 'macos' | 'windows' | 'linux' {
  const ua = typeof navigator === 'undefined' ? '' : navigator.userAgent
  if (/Mac|iPhone|iPad/.test(ua) && !/Win/.test(ua)) return 'macos'
  if (/Win/.test(ua)) return 'windows'
  return 'linux'
}

export async function listToolVersions(proxyUrl?: string, toolId?: ToolId): Promise<ToolVersionInfo[]> {
  if (!isTauri) {
    const rows: ToolVersionInfo[] = [
      { toolId: 'opencode', name: 'OpenCode', found: true, path: 'C:\\Users\\me\\AppData\\Roaming\\npm\\opencode.cmd', localVersion: '1.18.30', latestVersion: '1.18.30', compare: '已是最新' },
      { toolId: 'grokbuild', name: 'Grok Build', found: true, path: 'C:\\Users\\me\\.grok\\bin\\grok.exe', localVersion: '1.0.25', latestVersion: '1.0.25', compare: '已是最新' },
      { toolId: 'kimi', name: 'Kimi', found: true, path: 'C:\\Users\\me\\.kimi-code\\bin\\kimi.exe', localVersion: '0.34.0', latestVersion: '0.42.0', compare: '可更新' },
      { toolId: 'claude', name: 'Claude Code', found: true, path: 'C:\\Users\\me\\.local\\bin\\claude.exe', localVersion: '2.1.269', latestVersion: '2.1.269', compare: '已是最新' },
      { toolId: 'omp', name: 'OMP', found: false, localVersion: '未安装', latestVersion: '-', compare: '未安装' },
      { toolId: 'pi', name: 'Pi', found: false, localVersion: '未安装', latestVersion: '0.85.1', compare: '未安装' },
      { toolId: 'dsh', name: 'DeepSeek Harness', found: false, localVersion: '未安装', latestVersion: '0.1.0', compare: '未安装' },
      { toolId: 'antigravity', name: 'Antigravity', found: false, localVersion: '未安装', latestVersion: '-', compare: '未安装' }
    ]
    return toolId ? rows.filter((row) => row.toolId === toolId) : rows
  }
  return invoke('list_tool_versions', { proxyUrl: proxyUrl ?? null, toolId: toolId ?? null })
}

export async function upgradeTool(toolId: ToolId, proxyUrl?: string): Promise<UpgradeResult> {
  if (!isTauri) {
    return { ok: false, log: '请在桌面端升级 CLI。', localVersion: '—' }
  }
  return invoke('upgrade_tool', { toolId, proxyUrl: proxyUrl ?? null })
}

export async function uninstallTool(toolId: ToolId): Promise<UpgradeResult> {
  if (!isTauri) {
    return { ok: false, log: '请在桌面端卸载 CLI。', localVersion: '—' }
  }
  return invoke('uninstall_tool', { toolId })
}

export async function probeCcswitch(): Promise<CcswitchProbe> {
  if (!isTauri) {
    return { found: false, path: null, downloadDir: '', installDir: '' }
  }
  return invoke('probe_ccswitch')
}

export async function ccswitchLatest(proxyUrl?: string): Promise<CcswitchLatest> {
  if (!isTauri) {
    return {
      version: '3.20.3',
      tag: 'v3.20.3',
      assetName: 'CC-Switch-v3.20.3-Windows-Portable.zip',
      size: 13_658_645,
      url: 'https://github.com/farion1231/cc-switch/releases/latest',
      homepage: 'https://ccswitch.io',
      releasesUrl: 'https://github.com/farion1231/cc-switch/releases'
    }
  }
  return invoke('ccswitch_latest', { proxyUrl: proxyUrl ?? null })
}

export async function installCcswitch(payload: {
  downloadDir: string
  installDir: string
  proxyUrl?: string
}): Promise<CcswitchInstallResult> {
  if (!isTauri) {
    return { ok: false, path: '', version: '', log: '请在桌面端下载安装 CC Switch。' }
  }
  return invoke('install_ccswitch', {
    downloadDir: payload.downloadDir,
    installDir: payload.installDir,
    proxyUrl: payload.proxyUrl ?? null
  })
}

export async function launchCcswitch(path?: string | null): Promise<void> {
  if (!isTauri) return
  return invoke('launch_ccswitch', { path: path ?? null })
}

export async function rememberCcswitchPath(path: string): Promise<AppState> {
  return invoke('remember_ccswitch_path', { path })
}

const emptyDshBundle = (): DshKeyBundle => ({
  status: {
    configured: false,
    writable: true,
    source: 'none',
    masked: '',
    dshHome: '~/.dsh',
    credentialsPath: '~/.dsh/.credentials.yaml',
    envBlocks: false
  },
  keys: isTauri
    ? []
    : [
        { id: 'preview-work', name: '工作号', masked: 'sk-ab…wxyz', updatedAt: '', active: true, managed: true },
        { id: 'preview-home', name: '个人号', masked: 'sk-cd…1234', updatedAt: '', active: false, managed: true }
      ]
})

export async function dshKeyStatus(projectPath?: string | null): Promise<DshKeyStatus> {
  if (!isTauri) return emptyDshBundle().status
  return invoke('dsh_key_status', { projectPath: projectPath ?? null })
}

export async function dshListKeys(projectPath?: string | null): Promise<DshKeyBundle> {
  if (!isTauri) return emptyDshBundle()
  return invoke('dsh_list_keys', { projectPath: projectPath ?? null })
}

export async function dshAddKey(name: string, key: string, projectPath?: string | null): Promise<DshKeyBundle> {
  return invoke('dsh_add_key', { name, key, projectPath: projectPath ?? null })
}

export async function dshSwitchKey(id: string, projectPath?: string | null): Promise<DshKeyBundle> {
  return invoke('dsh_switch_key', { id, projectPath: projectPath ?? null })
}

export async function dshDeleteKey(id: string, projectPath?: string | null): Promise<DshKeyBundle> {
  return invoke('dsh_delete_key', { id, projectPath: projectPath ?? null })
}

export async function dshRenameKey(id: string, name: string, projectPath?: string | null): Promise<DshKeyBundle> {
  return invoke('dsh_rename_key', { id, name, projectPath: projectPath ?? null })
}

const previewBalance = (): DshBalance => ({
  ok: true,
  available: true,
  currency: 'CNY',
  totalBalance: 110,
  grantedBalance: 10,
  toppedUpBalance: 100,
  fetchedAt: new Date().toISOString(),
  message: null
})

export async function dshBalance(projectId?: string | null): Promise<DshBalance> {
  if (!isTauri) return previewBalance()
  return invoke('dsh_balance', { projectId: projectId || null })
}

export async function openExternal(url: string): Promise<void> {
  if (!isTauri) {
    window.open(url, '_blank', 'noopener')
    return
  }
  return invoke('open_external', { url })
}

const emptyAccounts = (): GrokAccountList => ({
  loggedIn: false,
  currentEmail: '',
  currentName: '',
  accounts: []
})

export async function listGrokAccounts(): Promise<GrokAccountList> {
  if (!isTauri) return emptyAccounts()
  return invoke('list_grok_accounts')
}

export async function saveGrokAccount(name: string): Promise<GrokAccountList> {
  if (!isTauri) return emptyAccounts()
  return invoke('save_grok_account', { name })
}

export async function switchGrokAccount(accountId: string): Promise<GrokAccountList> {
  if (!isTauri) return emptyAccounts()
  return invoke('switch_grok_account', { accountId })
}

export async function deleteGrokAccount(accountId: string): Promise<GrokAccountList> {
  if (!isTauri) return emptyAccounts()
  return invoke('delete_grok_account', { accountId })
}

export async function loginGrokAccount(): Promise<GrokAccountList> {
  if (!isTauri) return emptyAccounts()
  return invoke('login_grok_account')
}

const emptyClaudeAccounts = (): ClaudeAccountList => ({
  loggedIn: false,
  currentEmail: '',
  currentName: '',
  accounts: []
})

export async function listClaudeAccounts(): Promise<ClaudeAccountList> {
  if (!isTauri) return emptyClaudeAccounts()
  return invoke('list_claude_accounts')
}

export async function saveClaudeAccount(name: string): Promise<ClaudeAccountList> {
  if (!isTauri) return emptyClaudeAccounts()
  return invoke('save_claude_account', { name })
}

export async function switchClaudeAccount(accountId: string): Promise<ClaudeAccountList> {
  if (!isTauri) return emptyClaudeAccounts()
  return invoke('switch_claude_account', { accountId })
}

export async function deleteClaudeAccount(accountId: string): Promise<ClaudeAccountList> {
  if (!isTauri) return emptyClaudeAccounts()
  return invoke('delete_claude_account', { accountId })
}

export async function clearClaudeCredentials(accountId: string): Promise<ClaudeAccountList> {
  return invoke('clear_claude_credentials', { accountId })
}

export async function repairClaudeSystemIdentity(): Promise<ClaudeAccountList> {
  return invoke('repair_claude_system_identity')
}

export async function claudeSessionAccounts(projectId: string, sessionId: string): Promise<ClaudeSessionAccounts> {
  return invoke('claude_session_accounts', { projectId, sessionId })
}

export async function continueClaudeSession(projectId: string, sessionId: string, accountId: string, title: string): Promise<ClaudeContinuation> {
  return invoke('continue_claude_session', { projectId, sessionId, accountId, title })
}

export async function loginClaudeAccount(accountId: string): Promise<ClaudeAccountList> {
  if (!isTauri) return emptyClaudeAccounts()
  return invoke('login_claude_account', { accountId })
}

export async function createClaudeAccount(name: string, proxy: string): Promise<ClaudeAccountList> {
  if (!isTauri) return emptyClaudeAccounts()
  return invoke('create_claude_account', { name, proxy })
}

export async function verifyClaudeAccount(accountId: string): Promise<ClaudeAccountList> {
  if (!isTauri) return emptyClaudeAccounts()
  return invoke('verify_claude_account', { accountId })
}

export async function cancelClaudeLogin(): Promise<void> {
  if (isTauri) await invoke('cancel_claude_login')
}

export async function updateClaudeAccount(accountId: string, name: string, proxy: string): Promise<ClaudeAccountList> {
  if (!isTauri) return emptyClaudeAccounts()
  return invoke('update_claude_account', { accountId, name, proxy })
}

export async function listAntigravityManagerAccounts(): Promise<AntigravityManagerState> {
  if (!isTauri) return { accounts: [], canSwitch: false }
  return invoke('antigravity_manager_list')
}

export async function switchAntigravityManagerAccount(accountId: string): Promise<AntigravityManagerState> {
  return invoke('antigravity_manager_switch', { accountId })
}

export async function launchAntigravityManager(): Promise<void> {
  if (!isTauri) throw new Error('请在桌面端打开 Antigravity Tools')
  return invoke('antigravity_manager_launch')
}

export async function antigravityToolsLatest(proxyUrl?: string): Promise<CcswitchLatest> {
  return invoke('antigravity_tools_latest', { proxyUrl: proxyUrl ?? null })
}

export async function installAntigravityTools(proxyUrl?: string): Promise<AntigravityToolsInstallResult> {
  return invoke('antigravity_tools_install', { proxyUrl: proxyUrl ?? null })
}

const previewUsage = (): GrokUsage => {
  const resets = new Date()
  resets.setDate(resets.getDate() + 4)
  resets.setHours(9, 53, 0, 0)
  return {
    ok: true,
    usedPercent: 42,
    remainingPercent: 58,
    resetsAt: resets.toISOString(),
    periodLabel: '本周',
    prepaidBalance: 0,
    onDemandUsed: 0,
    onDemandCap: 0,
    grokBuildUsedPercent: 42,
    usedCredits: 4277,
    creditLimit: 60000,
    fetchedAt: new Date().toISOString(),
    message: null
  }
}

export async function grokUsage(projectId?: string | null): Promise<GrokUsage> {
  if (!isTauri) return previewUsage()
  return invoke('grok_usage', { projectId: projectId || null })
}

export async function grokSpend(start?: number | null, end?: number | null): Promise<GrokSpend> {
  if (!isTauri) return previewSpend(start ?? undefined, end ?? undefined)
  return invoke('grok_spend', { start: start ?? null, end: end ?? null })
}

export async function usageSync(): Promise<UsageSyncResult> {
  if (!isTauri) {
    return {
      imported: 0,
      filesScanned: 0,
      extraAccounts: 0,
      dbOk: false,
      message: '请在桌面窗口里查看用量'
    }
  }
  return invoke('usage_sync')
}

export async function usageDashboard(query: UsageQuery): Promise<UsageDashboard> {
  if (!isTauri) return emptyUsageDashboard()
  return invoke('usage_dashboard', { query })
}

export async function usageLogs(
  query: UsageQuery & { page?: number; pageSize?: number }
): Promise<UsageLogPage> {
  if (!isTauri) return emptyUsageLogs()
  return invoke('usage_logs', {
    query: {
      start: query.start,
      end: query.end,
      appFilter: query.appFilter,
      providerName: query.providerName ?? null,
      model: query.model ?? null
    },
    page: query.page ?? 0,
    pageSize: query.pageSize ?? 20
  })
}

export async function usageExportCcswitch(): Promise<UsageExportResult> {
  if (!isTauri) {
    return {
      written: 0,
      skipped: 0,
      extraAccounts: 0,
      dbOk: false,
      message: '请在桌面窗口里查看用量'
    }
  }
  return invoke('usage_export_ccswitch')
}

export async function codexProbe(projectId: string): Promise<CodexProbe> {
  return invoke('codex_probe', { projectId })
}

export async function listCodexThreads(projectId: string): Promise<CodexThreadList> {
  return invoke('list_codex_threads', { projectId })
}

export async function gitSnapshot(projectId: string): Promise<GitSnapshot> {
  return invoke('git_snapshot', { projectId })
}

export async function startCodexReview(payload: {
  projectId: string
  threadIds: string[]
  targetKind: ReviewTargetKind
  commitSha?: string
  baseBranch?: string
  customInstructions?: string
}): Promise<ReviewStartResult> {
  return invoke('start_codex_review', payload)
}

export type DockFile = { text: string; sha256: string }

export async function dockFileRead(projectId: string, path: string): Promise<DockFile | null> {
  return invoke('dock_file_read', { projectId, path })
}

export async function dockFileWrite(projectId: string, path: string, text: string): Promise<string> {
  return invoke('dock_file_write', { projectId, path, text })
}

export async function dockFileList(projectId: string, dir: string): Promise<string[]> {
  return invoke('dock_file_list', { projectId, dir })
}

export async function dockFileRemove(projectId: string, path: string): Promise<void> {
  return invoke('dock_file_remove', { projectId, path })
}

export async function dockPathsMissing(projectId: string, paths: string[]): Promise<string[]> {
  return invoke('dock_paths_missing', { projectId, paths })
}

export async function cursorDevRun(payload: {
  projectId: string
  prompt: string
  agentId?: string | null
}): Promise<CursorDevResult> {
  return invoke('cursor_dev_run', payload)
}

/** Shared composer action: citations stay drafts; send actions submit a turn. */
export async function writeSessionText(runtimeId:string,text:string,submit=false):Promise<void>{
  if(isOmpRuntime(runtimeId)){
    if(submit) await ompCommand(runtimeId,{type:'prompt',message:text,streamingBehavior:'followUp'})
    else ompDraft(runtimeId,text)
    return
  }
  return ptyWrite(runtimeId,`\x1b[200~${text}\x1b[201~${submit?'\r':''}`)
}
