<script setup lang="ts">
import { computed, ref, watch } from 'vue'
import * as api from '../lib/api'
import { hostOs } from '../lib/platform'
import { store, showToast } from '../lib/store'
import { toolLabel, TOOL_OFFICIAL_URLS, type ToolId, type ToolVersionInfo, type VersionTask } from '../lib/types'
import { canUninstallTool, canUpgradeTool, taskRunning, toolInstalled } from '../lib/versionCenter'
import { versionCenter } from '../lib/versionService'
import ConfirmDialog from './ConfirmDialog.vue'
import Icon from './PostToolIcon.vue'
import ToolMark from './ToolMark.vue'
import VersionNetworkSettings from './VersionNetworkSettings.vue'

const props = defineProps<{ open: boolean }>()
const emit = defineEmits<{ close: [] }>()
const { state, busy, running, batch, finished, active, updatable, appReady } = versionCenter
const tab = ref<'software' | 'tasks'>('software')
const expanded = ref<ToolId | ''>('')
const pendingUninstall = ref<ToolVersionInfo | null>(null)
const installConfirm = ref(false)
const ompApplyConfirm = ref(false)
const helpOpen = ref(false)
const appIcon = new URL('../../src-tauri/icons/128x128.png', import.meta.url).href
const platformName = { windows: 'Windows', macos: 'macOS', linux: 'Linux' }[hostOs]
const checking = computed(() => Object.values(state.checking).some(Boolean))
const history = computed(() => [...state.snapshot.tasks].reverse())
const failedCount = computed(() => batch.value.filter(task => task.status === 'failed').length)
const batchReady = computed(() => batch.value.some(task => task.status === 'ready'))
const progress = computed(() => active.value?.total
  ? Math.min(100, active.value.downloaded / active.value.total * 100)
  : batch.value.length ? finished.value / batch.value.length * 100 : 0)
const lastCheckTime = computed(() => state.lastCheckedAt
  ? new Date(state.lastCheckedAt).toLocaleTimeString('zh-CN', { hour: '2-digit', minute: '2-digit', hour12: false })
  : '')

watch(() => props.open, open => {
  if (open) versionCenter.open(store.settings.defaultProxyUrl || '')
  else {
    versionCenter.close()
    pendingUninstall.value = null
    installConfirm.value = false
    ompApplyConfirm.value = false
  }
}, { immediate: true })

const lastTask = (target: VersionTask['target']) => history.value.find(task => task.target === target)
const targetLabel = (target: VersionTask['target']) => target === 'app' ? 'Agent Dock' : toolLabel(target)
const taskLabel = (task: VersionTask) => ({ upgrade: task.target === 'antigravity' ? '升级' : '安装 / 升级', uninstall: '卸载', download: '下载更新', apply: '安装更新' })[task.action]
const taskState = { queued: '等待执行', running: '进行中', succeeded: '已完成', failed: '执行失败', ready: '已准备好' }
const bytes = (value: number) => (value / 1024 / 1024).toFixed(1) + ' MB'
const displayVersion = (value?: string | null) => !value || value === '-' || value === '未安装' ? '—' : value
const taskTime = (task: VersionTask) => task.startedAt || task.finishedAt
function elapsed(task: VersionTask) {
  if (!task.startedAt) return '等待执行'
  const seconds = Math.max(0, Math.floor((Date.now() - task.startedAt) / 1000))
  return seconds >= 60 ? `已运行 ${Math.floor(seconds / 60)} 分 ${seconds % 60} 秒` : `已运行 ${seconds} 秒`
}
function statusLabel(target: VersionTask['target'], compare: string, task?: VersionTask) {
  if (state.checking[target]) return '检测中'
  if (task && taskRunning(task)) return task.status === 'queued' ? '等待执行' : task.stage
  if (state.snapshot.readyTools?.[target]) return '待应用'
  if (target === 'app' && appReady.value) return '待安装'
  if (state.errors[target]) return '检测失败'
  if (task?.status === 'failed') return '执行失败'
  return compare
}
function statusClass(label: string) {
  if (label.includes('失败') || label === '未通过检查') return 'status-error'
  if (['已是最新', '新于远端', '已完成'].includes(label)) return 'status-ok'
  if (['可更新', '待安装', '待应用', '已准备好', '进行中', '检测中'].includes(label)) return 'status-update'
  return ''
}

const appTask = computed(() => lastTask('app'))
const clientStatus = computed(() => statusLabel('app', state.app.compare, appTask.value))
const latestAppVersion = computed(() => displayVersion(state.app.latestVersion) === '—'
  ? displayVersion(state.snapshot.readyVersion) : state.app.latestVersion)
const clientAction = computed(() => {
  if (appReady.value) return { label: '安装更新', icon: 'download', run: () => { installConfirm.value = true } }
  if (state.errors.app || ['未检测', '待检测', '检测失败', '无法对比'].includes(state.app.compare)) {
    return { label: state.errors.app ? '重新检测' : '检测更新', icon: 'refresh', run: () => versionCenter.check('app') }
  }
  if (state.app.compare === '可更新') return { label: '下载更新', icon: 'download', run: () => versionCenter.start(['app'], 'download') }
  return { label: state.app.compare, icon: 'check' }
})
const clientNote = computed(() => {
  if (appReady.value) return `版本 ${state.snapshot.readyVersion} 已下载，可选择安装时间。`
  if (clientStatus.value === '可更新') return '下载后可选择安装时间。'
  if (clientStatus.value === '未检测') return '检测后可查看最新版本。'
  return clientStatus.value === clientAction.value.label ? '' : clientStatus.value
})

type ToolControl = { kind: 'check' | 'manage' | 'guide' | 'retry'; label: string; run: () => unknown }
function manageTool(row: ToolVersionInfo): ToolControl {
  const id = row.toolId
  if (state.snapshot.readyTools?.[id] && id === 'omp') {
    return { kind: 'manage', label: '应用更新', run: () => { ompApplyConfirm.value = true } }
  }
  if (!canUpgradeTool(row, store.probes?.[id]?.found)) {
    return { kind: 'guide', label: '安装指南', run: () => api.openExternal(TOOL_OFFICIAL_URLS[id]) }
  }
  return { kind: 'manage', label: id === 'antigravity' || toolInstalled(row) ? '升级' : '安装', run: () => versionCenter.start([id], 'upgrade') }
}
function primaryToolAction(row: ToolVersionInfo, manage: ToolControl, task?: VersionTask): ToolControl | undefined {
  const id = row.toolId
  if (state.checking[id] || (task && taskRunning(task))) return
  if (state.snapshot.readyTools?.[id]) return manage
  if (state.errors[id] || ['未检测', '待检测', '检测失败', '无法对比'].includes(row.compare)) {
    return { kind: 'check', label: row.compare === '未检测' && !state.errors[id] ? '检测' : '重新检测', run: () => versionCenter.check(id) }
  }
  if (task?.status === 'failed') return { kind: 'retry', label: '重试', run: () => retry(task) }
  if (row.compare === '可更新' || !toolInstalled(row)) return manage
}
const toolRows = computed(() => state.rows.map(row => {
  const task = lastTask(row.toolId)
  const manage = manageTool(row)
  const status = statusLabel(row.toolId, row.compare, task)
  return { row, task, status, manage, action: primaryToolAction(row, manage, task) }
}))
function compactVersion(row: ToolVersionInfo) {
  const local = displayVersion(row.localVersion), latest = displayVersion(row.latestVersion)
  if (local === '—' && latest === '—') return row.compare === '未检测' ? '版本待检测' : '暂无版本信息'
  if (local === '—') return '最新 ' + latest
  return latest === '—' || latest === local ? '当前 ' + local : local + ' → ' + latest
}
function switchTab(next: 'software' | 'tasks') {
  tab.value = next
  document.getElementById('version-' + next + '-tab')?.focus()
}
function uninstallBody(row: ToolVersionInfo) {
  const count = store.live.filter(live => live.toolId === row.toolId && live.alive).length
  return `将卸载本机 ${toolLabel(row.toolId)} 命令行，会话历史和配置会保留。${count ? `当前有 ${count} 个已打开的会话，卸载可能影响这些会话。` : '需要时可重新安装。'}`
}
function uninstall() {
  const row = pendingUninstall.value
  pendingUninstall.value = null
  if (row) void versionCenter.start([row.toolId], 'uninstall')
}
function installApp() { installConfirm.value = false; void versionCenter.start(['app'], 'apply') }
function retry(task: VersionTask) {
  if (task.action === 'apply' && task.target === 'omp') ompApplyConfirm.value = true
  else if (task.action === 'apply') installConfirm.value = true
  else if (task.action === 'uninstall') pendingUninstall.value = state.rows.find(row => row.toolId === task.target) || null
  else void versionCenter.start([task.target], task.action)
}
async function copy(text: string) { showToast(await api.clipboardWrite(text) ? '已复制' : '复制失败，请手动选择文本') }
</script>

<template>
  <div v-if="open" class="ad-mask version-mask" @click.self="emit('close')">
    <section v-modal="() => emit('close')" class="ad-dialog version-dialog" role="dialog" aria-modal="true" aria-labelledby="version-title">
      <header class="panel-header">
        <h2 id="version-title">版本与更新</h2>
        <nav class="panel-tabs" role="tablist" aria-label="版本管理内容"
          @keydown.left.prevent="switchTab(tab === 'software' ? 'tasks' : 'software')"
          @keydown.right.prevent="switchTab(tab === 'software' ? 'tasks' : 'software')"
          @keydown.home.prevent="switchTab('software')" @keydown.end.prevent="switchTab('tasks')">
          <button id="version-software-tab" type="button" role="tab" :aria-selected="tab === 'software'"
            :tabindex="tab === 'software' ? 0 : -1" aria-controls="version-content" @click="tab = 'software'">软件版本</button>
          <button id="version-tasks-tab" type="button" role="tab" :aria-selected="tab === 'tasks'"
            :tabindex="tab === 'tasks' ? 0 : -1" aria-controls="version-content" @click="tab = 'tasks'">任务记录</button>
        </nav>
        <div class="header-actions">
          <button type="button" class="vc-button secondary" :disabled="busy" @click="versionCenter.check('all')">
            <Icon name="refresh" />{{ checking ? '检测中…' : '全部检测' }}
          </button>
          <span class="header-divider" aria-hidden="true" />
          <button type="button" class="icon-button close-button" :aria-label="running ? '后台运行' : '关闭'"
            :title="running ? '关闭面板，任务将在后台继续运行' : '关闭'" @click="emit('close')"><Icon name="close" /></button>
        </div>
      </header>

      <div v-if="state.error || state.syncError" class="error-banner" role="alert">
        <span>{{ state.error || state.syncError }}</span>
        <button v-if="state.syncError" type="button" class="text-btn" @click="versionCenter.sync">刷新进度</button>
      </div>
      <section v-if="batch.length" class="batch-banner" :class="{ 'has-error': failedCount && !running }" aria-label="升级任务进度" aria-live="polite">
        <div class="batch-heading">
          <span class="task-dot" :class="{ pulsing: running }" />
          <strong>{{ running && active ? `${targetLabel(active.target)} · ${active.stage || '等待执行'}` : failedCount ? `${failedCount} 项失败，其余任务已处理` : batchReady ? '更新已准备好，等待应用' : '版本任务已完成' }}</strong>
          <span class="batch-count">{{ finished }} / {{ batch.length }}</span>
          <button v-if="tab !== 'tasks'" type="button" class="text-btn" @click="switchTab('tasks')">查看任务</button>
        </div>
        <div class="progress-track" role="progressbar" :aria-valuenow="Math.round(progress)" :aria-valuemin="0" :aria-valuemax="100" aria-label="任务完成进度">
          <span :style="{ width: progress + '%' }" />
        </div>
        <div v-if="running" class="progress-note"><span>关闭面板后任务继续运行。</span>
          <span v-if="active?.downloaded">{{ bytes(active.downloaded) }}<template v-if="active.total"> / {{ bytes(active.total) }}</template></span>
          <span v-else-if="active">{{ elapsed(active) }}</span>
        </div>
      </section>

      <div id="version-content" class="panel-content" role="tabpanel" :aria-labelledby="'version-' + tab + '-tab'">
        <div v-if="tab === 'software'" class="software-layout">
          <aside class="client-rail" aria-labelledby="version-client-title">
            <div class="client-body">
              <div class="client-heading">
                <h3 id="version-client-title">桌面客户端</h3>
                <button type="button" class="icon-button" :disabled="busy" aria-label="检测桌面客户端" title="检测桌面客户端" @click="versionCenter.check('app')"><Icon name="refresh" /></button>
              </div>
              <div class="client-brand">
                <img :src="appIcon" alt="" width="48" height="48" />
                <div><strong>Agent Dock</strong><span>{{ state.app.kindLabel || platformName + ' 客户端' }}</span></div>
              </div>
              <dl class="release-rail" :class="{ 'has-update': appReady || clientStatus === '可更新' }">
                <div><dt>当前版本</dt><dd>{{ displayVersion(state.appVersion) }}</dd></div>
                <div><dt>{{ appReady && displayVersion(state.app.latestVersion) === '—' ? '已下载版本' : '最新版本' }}</dt>
                  <dd>{{ latestAppVersion }}</dd></div>
              </dl>
              <div class="client-actions">
                <button type="button" class="vc-button secondary client-primary" :disabled="busy || !clientAction.run" @click="clientAction.run?.()">
                  <Icon :name="clientAction.icon" />{{ state.checking.app ? '检测中…' : clientAction.label }}
                </button>
                <button v-if="appReady && appTask?.status === 'failed'" type="button" class="text-btn" :disabled="busy" @click="versionCenter.start(['app'], 'download')">重新下载</button>
                <p v-if="state.errors.app" class="client-note error-text" role="alert">{{ state.errors.app }}</p>
                <p v-else-if="clientNote" class="client-note" :class="{ 'error-text': clientStatus === '执行失败' }">{{ clientNote }}</p>
              </div>
            </div>
            <VersionNetworkSettings v-model="state.proxyUrl" :disabled="busy" />
          </aside>

          <section class="tool-pane" aria-labelledby="version-tools-title">
            <div class="section-heading">
              <h3 id="version-tools-title">命令行工具 <span class="count">{{ toolRows.length }}</span></h3>
              <button type="button" class="vc-button primary" :disabled="busy || !updatable.length"
                @click="versionCenter.start(updatable.map(row => row.toolId), 'upgrade')">
                <Icon name="upload" />{{ updatable.length ? `升级 ${updatable.length} 项` : '暂无可升级项' }}
              </button>
            </div>
            <div class="table-scroll">
              <table class="software-table" aria-labelledby="version-tools-title">
                <colgroup><col class="name-col" /><col class="number-col" /><col class="number-col" /><col class="state-col" /><col class="action-col" /></colgroup>
                <thead><tr><th scope="col">工具</th><th scope="col" class="number-cell">当前版本</th><th scope="col" class="number-cell">最新版本</th><th scope="col" class="state-cell">状态</th><th scope="col" class="action-cell">操作</th></tr></thead>
                <tbody>
                  <template v-for="{ row, status, task, action, manage } in toolRows" :key="row.toolId">
                    <tr class="software-row" :class="{ expanded: expanded === row.toolId }">
                      <td><div class="software-name"><ToolMark :id="row.toolId" /><div>
                        <strong>{{ toolLabel(row.toolId) }}</strong><small class="compact-version">{{ compactVersion(row) }}</small>
                      </div></div></td>
                      <td class="number-cell" :title="row.localVersion">{{ displayVersion(row.localVersion) }}</td>
                      <td class="number-cell" :class="{ 'new-version': status === '可更新' }" :title="row.latestVersion">{{ displayVersion(row.latestVersion) }}</td>
                      <td class="state-cell"><span class="status" :class="statusClass(status)" :title="status">{{ status }}</span></td>
                      <td class="action-cell"><div class="row-actions">
                        <button v-if="action" type="button" class="row-action" :class="{ 'update-action': status === '可更新' || status === '待应用' }"
                          :disabled="busy && action.kind !== 'guide'" @click="action.run()">{{ action.label }}</button>
                        <button type="button" class="detail-toggle" :aria-expanded="expanded === row.toolId" :aria-label="toolLabel(row.toolId) + '详情'"
                          :title="toolLabel(row.toolId) + '详情'" @click="expanded = expanded === row.toolId ? '' : row.toolId">
                          <span v-if="!action">详情</span><Icon name="chevron" />
                        </button>
                      </div></td>
                    </tr>
                    <tr v-if="expanded === row.toolId" class="details-row"><td colspan="5"><div class="tool-details">
                      <div class="path-line"><span>安装路径</span><code>{{ row.path || (row.compare === '未安装' ? '尚未安装' : '检测后显示安装路径') }}</code>
                        <button v-if="row.path" type="button" class="text-btn" @click="copy(row.path)">复制</button>
                      </div>
                      <p v-if="state.errors[row.toolId]" class="error-text" role="alert">{{ state.errors[row.toolId] }}</p>
                      <ul v-if="row.checks?.length" class="environment-checks">
                        <li v-for="item in row.checks" :key="item.name"><span :class="item.ok ? 'status-ok' : 'error-text'">{{ item.ok ? '通过' : '未通过' }}</span><strong>{{ item.name }}</strong><span>{{ item.detail }}</span></li>
                      </ul>
                      <div class="detail-actions">
                        <button v-if="action?.kind !== 'check'" type="button" class="text-btn" :disabled="busy" @click="versionCenter.check(row.toolId)">重新检测</button>
                        <button v-if="action?.kind !== manage.kind" type="button" class="text-btn" :disabled="busy && manage.kind !== 'guide'" @click="manage.run()">{{ manage.label }}</button>
                        <button v-if="row.toolId === 'omp' && state.snapshot.readyTools?.omp && task?.status === 'failed'" type="button" class="text-btn" :disabled="busy" @click="versionCenter.start(['omp'], 'upgrade')">重新下载</button>
                        <button v-if="manage.kind !== 'guide'" type="button" class="text-btn" @click="api.openExternal(TOOL_OFFICIAL_URLS[row.toolId])">官网与安装说明 ↗</button>
                        <button v-if="canUninstallTool(row)" type="button" class="text-btn uninstall" :disabled="busy" @click="pendingUninstall = row">卸载命令行</button>
                      </div>
                      <details v-if="task?.log" class="task-log"><summary>最近一次操作日志</summary><pre>{{ task.log }}</pre></details>
                    </div></td></tr>
                  </template>
                </tbody>
              </table>
            </div>
            <footer class="tool-footer">
              <span class="check-time"><Icon name="clock" />{{ lastCheckTime ? '上次检测' : '尚未检测' }} <time v-if="lastCheckTime">{{ lastCheckTime }}</time></span>
              <span v-if="!api.isTauri" class="preview-note">浏览器预览 · 安装与升级请在桌面端操作</span>
              <button type="button" class="text-btn help-button" :aria-expanded="helpOpen" aria-controls="version-help" @click="helpOpen = !helpOpen"><span class="help-icon" aria-hidden="true">?</span>使用说明</button>
            </footer>
            <p v-if="helpOpen" id="version-help" class="help-note">「全部检测」会检查客户端和所有工具。批量升级按顺序执行，每项的结果和日志可在「任务记录」查看。关闭面板后会保留检测结果和任务记录。</p>
          </section>
        </div>

        <section v-else class="history-panel" aria-labelledby="version-history-title">
          <div class="section-heading"><h3 id="version-history-title">任务记录 <span class="count">{{ history.length }}</span></h3></div>
          <div v-if="!history.length" class="empty-tasks">
            <Icon name="history" /><h3>还没有版本任务</h3><p>安装或升级后，可在这里查看进度、结果和日志。</p>
            <button type="button" class="vc-button secondary" @click="switchTab('software')">查看软件版本</button>
          </div>
          <ul v-else class="task-list">
            <li v-for="task in history" :key="task.id" class="task-item">
              <div class="task-item-heading">
                <img v-if="task.target === 'app'" :src="appIcon" width="24" height="24" alt="" /><ToolMark v-else :id="task.target" />
                <strong>{{ targetLabel(task.target) }}</strong><span>{{ taskLabel(task) }}</span>
                <span class="status" :class="statusClass(taskState[task.status])">{{ taskState[task.status] }}</span>
                <time>{{ taskTime(task) ? new Date(taskTime(task)!).toLocaleString() : '排队中' }}</time>
                <button v-if="task.status === 'failed'" type="button" class="text-btn" :disabled="busy" @click="retry(task)">重试</button>
              </div>
              <p class="task-stage">{{ task.stage }}<span v-if="task.status === 'running' && task.downloaded"> · {{ bytes(task.downloaded) }}<template v-if="task.total"> / {{ bytes(task.total) }}</template></span></p>
              <details v-if="task.log" class="task-log"><summary>查看日志</summary><div class="log-actions"><button type="button" class="text-btn" @click="copy(task.log)">复制日志</button></div><pre>{{ task.log }}</pre></details>
            </li>
          </ul>
        </section>
      </div>
    </section>
    <ConfirmDialog :open="!!pendingUninstall" :title="pendingUninstall ? `卸载 ${toolLabel(pendingUninstall.toolId)}` : ''" :body="pendingUninstall ? uninstallBody(pendingUninstall) : ''" action="卸载" danger @close="pendingUninstall = null" @confirm="uninstall" />
    <ConfirmDialog :open="ompApplyConfirm" title="应用 OMP 更新" body="将停止并关闭当前 OMP 会话，更新程序后恢复已保存的会话。不会自动重发任务。请先确认当前工作可以中断。" action="应用更新" @close="ompApplyConfirm = false" @confirm="ompApplyConfirm = false; versionCenter.start(['omp'], 'apply')" />
    <ConfirmDialog :open="installConfirm" title="安装 Agent Dock 更新" body="安装将替换当前客户端。Windows 和便携版会退出并完成更新，请先保存当前工作。macOS 和 Linux 安装包会交给系统安装器处理。" action="安装更新" @close="installConfirm = false" @confirm="installApp" />
  </div>
</template>

<style scoped src="../styles/version-center.css"></style>
