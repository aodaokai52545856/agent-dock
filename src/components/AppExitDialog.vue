<script setup lang="ts">
import { getCurrentWindow } from '@tauri-apps/api/window'
import { computed, onMounted, onUnmounted, ref } from 'vue'
import * as api from '../lib/api'
import { store } from '../lib/store'

const emit = defineEmits<{ closed: [id: string] }>()
type Row = api.ExitWindow & { detail: string; status: '等待关闭' | '正在关闭' | '已关闭' | '关闭失败'; error: string }
const phase = ref<'idle' | 'checking' | 'review' | 'closing' | 'failed'>('idle')
const rows = ref<Row[]>([])
const error = ref('')
const cancelling = ref(false)
const locked = computed(() => cancelling.value || phase.value === 'checking' || phase.value === 'closing')
const closedCount = computed(() => rows.value.filter(row => row.status === '已关闭').length)
const heading = computed(() => ({
  idle: '', checking: '正在检查打开的窗口', review: '退出 Agent Dock？', closing: '正在关闭命令行窗口', failed: '退出尚未完成'
})[phase.value])

function asRow(item: api.ExitWindow): Row {
  const live = store.live.find(p => p.ptyId === item.id)
  const project = store.projects.find(p => p.id === item.projectId)
  const detail = [project?.name ?? item.projectId, live?.account?.name ?? item.account].filter(Boolean).join(' · ')
  return { ...item, title: live?.title || item.title, detail: detail || '账号登录', status: '等待关闭', error: '' }
}

function review(items: api.ExitWindow[]) {
  if (phase.value === 'closing' || phase.value === 'failed') return
  rows.value = items.map(asRow)
  error.value = ''
  phase.value = 'review'
}

let disposed = false
const unlisteners: (() => void)[] = []
onMounted(async () => {
  if (!api.isTauri) return
  const win = getCurrentWindow()
  const listeners = await Promise.all([
    win.listen('app-exit-checking', () => { if (phase.value === 'idle') phase.value = 'checking' }),
    win.listen<api.ExitWindow[]>('app-exit-requested', event => review(event.payload))
  ])
  if (disposed) { listeners.forEach(off => off()); return }
  unlisteners.push(...listeners)
  // Recover a request made during startup or a webview reload.
  const pending = await api.pendingAppExit()
  if (!disposed && pending && (phase.value === 'idle' || phase.value === 'checking')) review(pending)
})
onUnmounted(() => { disposed = true; unlisteners.forEach(off => off()) })

async function cancel() {
  if (locked.value) return
  cancelling.value = true
  try {
    await api.cancelAppExit()
    phase.value = 'idle'
    rows.value = []
    error.value = ''
  } catch (err) {
    error.value = String(err)
  } finally {
    cancelling.value = false
  }
}

async function confirm() {
  if (locked.value) return
  phase.value = 'closing'
  error.value = ''
  for (const row of rows.value) {
    if (row.status === '已关闭') continue
    row.status = '正在关闭'
    row.error = ''
    try {
      await api.ptyKill(row.id)
      row.status = '已关闭'
      emit('closed', row.id)
    } catch (err) {
      row.status = '关闭失败'
      row.error = String(err)
    }
  }
  if (rows.value.some(row => row.status === '关闭失败')) {
    phase.value = 'failed'
    return
  }
  try {
    const remaining = await api.finishAppExit()
    if (remaining.length) {
      rows.value = remaining.map(asRow)
      phase.value = 'failed'
    }
  } catch (err) {
    error.value = String(err)
    phase.value = 'failed'
  }
}
</script>

<template>
  <Teleport to="body">
    <div v-if="phase !== 'idle'" class="ad-mask exit-mask" @click.self="cancel">
      <section v-modal="cancel" class="ad-dialog exit-dialog" role="dialog" aria-modal="true" :aria-label="heading">
        <h2>{{ heading }}</h2>
        <p aria-live="polite">
          <template v-if="phase === 'checking'">正在核对所有项目的终端和登录窗口。</template>
          <template v-else-if="phase === 'review'">还有 {{ rows.length }} 个命令行窗口。退出会停止其中的任务，全部关闭后再退出软件。</template>
          <template v-else-if="phase === 'closing'">已关闭 {{ closedCount }} / {{ rows.length }} 个窗口。</template>
          <template v-else>请重试关闭，或返回工作区。</template>
        </p>
        <ul v-if="rows.length">
          <li v-for="row in rows" :key="row.id">
            <div><strong>{{ row.title }}</strong><small>{{ row.detail }}</small><small v-if="row.error" class="error">{{ row.error }}</small></div>
            <span :class="{ error: row.status === '关闭失败', done: row.status === '已关闭' }">{{ row.status }}</span>
          </li>
        </ul>
        <p v-if="error" class="error" role="alert">{{ error }}</p>
        <footer v-if="phase !== 'checking'">
          <button type="button" class="btn btn-ghost" data-modal-initial :disabled="locked" @click="cancel">{{ phase === 'failed' ? '返回工作区' : '取消' }}</button>
          <button type="button" class="btn btn-primary" :disabled="locked" @click="confirm">{{ phase === 'closing' ? '正在关闭…' : phase === 'failed' ? '重试关闭' : '关闭全部窗口并退出' }}</button>
        </footer>
      </section>
    </div>
  </Teleport>
</template>

<style scoped>
.exit-mask { z-index:1000; }
.exit-dialog { width:440px; max-width:calc(100vw - 32px); }
.exit-dialog h2 { margin:0 0 8px; }
.exit-dialog p { color:var(--ad-muted); margin:0 0 12px; }
ul { list-style:none; max-height:45vh; overflow:auto; margin:0; padding:0; }
li { display:flex; align-items:center; gap:12px; padding:9px 0; border-bottom:1px solid var(--ad-border); }
li div { min-width:0; flex:1; overflow-wrap:anywhere; }
li strong { font-weight:600; }
li small { display:block; }
li small, li span { font-size:12px; color:var(--ad-muted); }
.exit-dialog .error { color:var(--ad-error); }
.done { color:var(--ad-success); }
footer { display:flex; justify-content:flex-end; gap:8px; margin-top:16px; }
</style>
