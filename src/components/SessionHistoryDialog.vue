<script setup lang="ts">
import { computed, nextTick, ref, watch } from 'vue'
import * as api from '../lib/api'
import { isPendingSessionId } from '../lib/liveBind'
import { isMac } from '../lib/platform'
import {
  filterSessionPrompts,
  mergeSessionPrompts,
  sessionHistoryHint,
  stepPromptSelection
} from '../lib/sessionPromptHistory'
import { showToast } from '../lib/store'
import { toolLabel, type SessionPrompt, type ToolId } from '../lib/types'

const props = defineProps<{
  open: boolean
  projectId: string
  ptyId: string
  toolId: ToolId
  sessionId: string
  sessionTitle: string
  localPrompts?: string[]
}>()

const emit = defineEmits<{
  close: []
}>()

const searchInput = ref<HTMLInputElement | null>(null)
const listEl = ref<HTMLUListElement | null>(null)
const remotePrompts = ref<SessionPrompt[]>([])
const query = ref('')
const selectedId = ref('')
const status = ref<'idle' | 'loading' | 'ready' | 'empty' | 'error'>('idle')
const error = ref('')
const inserting = ref(false)
let loadSeq = 0

const shortcutLabel = computed(() => sessionHistoryHint(isMac))
const allPrompts = computed(() => mergeSessionPrompts(remotePrompts.value, props.localPrompts ?? []))
const filteredPrompts = computed(() => filterSessionPrompts(allPrompts.value, query.value))
const selected = computed(() => filteredPrompts.value.find((item) => item.id === selectedId.value) ?? filteredPrompts.value[0] ?? null)

watch(
  () => [props.open, props.projectId, props.toolId, props.sessionId],
  ([open]) => {
    if (!open) return
    query.value = ''
    void load()
    void nextTick(() => {
      searchInput.value?.focus()
    })
  }
)

watch(
  filteredPrompts,
  (items) => {
    if (!items.length) {
      selectedId.value = ''
      return
    }
    if (!items.some((item) => item.id === selectedId.value)) {
      selectedId.value = items[0].id
    }
  },
  { immediate: true }
)

async function load() {
  const seq = ++loadSeq
  error.value = ''
  const sessionId = props.sessionId.trim()
  if (!sessionId || isPendingSessionId(sessionId)) {
    remotePrompts.value = []
    status.value = allPrompts.value.length ? 'ready' : 'empty'
    selectedId.value = filteredPrompts.value[0]?.id ?? ''
    return
  }
  status.value = 'loading'
  try {
    const rows = await api.listSessionPrompts(props.projectId, props.toolId, sessionId)
    if (seq !== loadSeq) return
    remotePrompts.value = rows
    const merged = mergeSessionPrompts(rows, props.localPrompts ?? [])
    selectedId.value = merged[0]?.id ?? ''
    status.value = merged.length ? 'ready' : 'empty'
  } catch (err) {
    if (seq !== loadSeq) return
    remotePrompts.value = []
    if ((props.localPrompts ?? []).length) {
      status.value = 'ready'
      selectedId.value = filteredPrompts.value[0]?.id ?? ''
      return
    }
    error.value = err instanceof Error ? err.message : String(err)
    status.value = 'error'
  }
}

function scrollSelectedIntoView() {
  void nextTick(() => {
    const active = listEl.value?.querySelector<HTMLElement>('.prompt-item--on')
    active?.scrollIntoView({ block: 'nearest' })
  })
}

function onSearchKeydown(event: KeyboardEvent) {
  if (event.key === 'ArrowDown') {
    event.preventDefault()
    selectedId.value = stepPromptSelection(selectedId.value, filteredPrompts.value, 1)
    scrollSelectedIntoView()
    return
  }
  if (event.key === 'ArrowUp') {
    event.preventDefault()
    selectedId.value = stepPromptSelection(selectedId.value, filteredPrompts.value, -1)
    scrollSelectedIntoView()
    return
  }
  if (event.key === 'Enter' && !event.shiftKey && !event.ctrlKey && !event.metaKey && !event.altKey) {
    event.preventDefault()
    void applySelected()
  }
}

async function applySelected() {
  const item = selected.value
  if (!item || !props.ptyId || inserting.value) return
  inserting.value = true
  try {
    await api.writeSessionText(props.ptyId, item.text, false)
    emit('close')
  } catch (err) {
    showToast(err instanceof Error ? err.message : String(err))
  } finally {
    inserting.value = false
  }
}

async function copySelected() {
  const item = selected.value
  if (!item) return
  const ok = await api.clipboardWrite(item.text)
  showToast(ok ? '已复制到剪贴板' : '复制失败')
}

function formatTime(ms: number) {
  if (!ms) return ''
  try {
    return new Date(ms).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' })
  } catch {
    return ''
  }
}
</script>

<template>
  <div v-if="open" class="ad-mask" @click.self="emit('close')">
    <div
      v-modal="() => emit('close')"
      class="ad-dialog ad-dialog--frame dialog"
      role="dialog"
      aria-modal="true"
      aria-label="当前会话输入历史"
    >
      <header>
        <div class="heading">
          <h2>会话输入历史</h2>
          <p class="hint">
            {{ toolLabel(toolId) }} · {{ sessionTitle || '当前会话' }} · 仅显示本会话记录（{{ shortcutLabel }}）
          </p>
        </div>
        <div class="header-actions">
          <button type="button" class="btn btn-ghost btn-small" :disabled="status === 'loading'" @click="load">
            刷新
          </button>
          <button type="button" class="btn btn-ghost btn-small" @click="emit('close')">关闭</button>
        </div>
      </header>

      <div class="search-row">
        <input
          ref="searchInput"
          v-model="query"
          type="text"
          class="search-input"
          placeholder="搜索当前会话历史输入…（↑↓ 选择，Enter 填入提示行）"
          aria-label="搜索当前会话历史输入"
          @keydown="onSearchKeydown"
        />
        <span v-if="allPrompts.length" class="count">
          {{ filteredPrompts.length }} / {{ allPrompts.length }}
        </span>
      </div>

      <div v-if="status === 'loading'" class="state muted ad-frame-fill">正在读取当前会话的输入历史…</div>
      <div v-else-if="status === 'error'" class="state ad-frame-fill">
        <p>{{ error }}</p>
        <button type="button" class="btn btn-ghost btn-small" @click="load">重试</button>
      </div>
      <div v-else-if="!allPrompts.length" class="state muted ad-frame-fill">
        当前会话还没有已发送的输入记录。发送第一条消息后，这里会按当前会话独立保存。
      </div>
      <div v-else-if="!filteredPrompts.length" class="state muted ad-frame-fill">
        没有匹配 “{{ query.trim() }}” 的历史输入。
      </div>
      <div v-else class="body ad-frame-fill">
        <ul ref="listEl" class="prompts" role="listbox" aria-label="历史输入列表">
          <li v-for="item in filteredPrompts" :key="item.id">
            <button
              type="button"
              role="option"
              class="prompt-item"
              :class="{ 'prompt-item--on': selected?.id === item.id }"
              :aria-selected="selected?.id === item.id"
              @click="selectedId = item.id"
              @dblclick="applySelected"
            >
              <span class="prompt-meta">
                <span class="prompt-round">第 {{ item.round }} 轮</span>
                <span v-if="item.updatedAt" class="prompt-time">{{ formatTime(item.updatedAt) }}</span>
              </span>
              <span class="prompt-excerpt">{{ item.excerpt }}</span>
            </button>
          </li>
        </ul>

        <div v-if="selected" class="preview" aria-label="完整内容预览">
          <div class="preview-head">
            <span>完整内容 · 第 {{ selected.round }} 轮</span>
            <span class="preview-chars">{{ selected.text.length }} 字</span>
          </div>
          <pre class="preview-body">{{ selected.text }}</pre>
        </div>
      </div>

      <footer class="actions">
        <span class="footer-tip">填入提示行不会自动发送，可继续编辑</span>
        <div class="action-buttons">
          <button type="button" class="btn btn-ghost" :disabled="!selected" @click="copySelected">复制</button>
          <button
            type="button"
            class="btn btn-primary"
            :disabled="inserting || !selected || !ptyId"
            @click="applySelected"
          >
            {{ inserting ? '填入中…' : '填入提示行' }}
          </button>
        </div>
      </footer>
    </div>
  </div>
</template>

<style scoped>
.dialog {
  width: 680px;
  max-width: calc(100vw - 48px);
  --ad-frame-h: 620px;
  max-height: calc(100vh - 48px);
  display: flex;
  flex-direction: column;
}

header {
  display: flex;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 12px;
}

.heading {
  min-width: 0;
  flex: 1;
}

.header-actions {
  display: flex;
  align-items: center;
  gap: 8px;
  flex-shrink: 0;
}

h2 {
  margin: 0;
  font-size: 16px;
  line-height: 24px;
}

.hint,
.muted {
  margin: 4px 0 0;
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.search-row {
  display: flex;
  align-items: center;
  gap: 10px;
  margin-bottom: 12px;
}

.search-input {
  flex: 1;
  min-width: 0;
}

.count {
  flex-shrink: 0;
  font-size: 12px;
  color: var(--ad-muted);
  font-variant-numeric: tabular-nums;
}

.state {
  padding: 20px 0;
}

.state p {
  margin: 0 0 12px;
}

.body {
  display: flex;
  flex-direction: column;
  gap: 12px;
  min-height: 0;
  margin-bottom: 14px;
}

.prompts {
  flex: 1;
  min-height: 140px;
  overflow: auto;
  margin: 0;
  padding: 0;
  list-style: none;
}

.prompt-item {
  display: flex;
  flex-direction: column;
  gap: 4px;
  width: 100%;
  padding: 9px 12px;
  margin-bottom: 6px;
  text-align: left;
  border: 1px solid var(--ad-border);
  border-radius: var(--ad-radius-control);
  background: transparent;
  color: var(--ad-text);
  transition: background var(--ad-transition), border-color var(--ad-transition);
}

.prompt-item:hover {
  background: var(--ad-hover);
}

.prompt-item--on {
  background: var(--ad-selected);
  border-color: var(--ad-accent);
}

.prompt-meta {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 8px;
  font-size: 11px;
  line-height: 16px;
  color: var(--ad-muted);
}

.prompt-round {
  font-weight: 500;
}

.prompt-excerpt {
  font-size: 13px;
  line-height: 20px;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.preview {
  flex-shrink: 0;
  border: 1px solid var(--ad-border);
  border-radius: var(--ad-radius-control);
  background: var(--ad-harbor);
  overflow: hidden;
}

.preview-head {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 6px 12px;
  font-size: 11px;
  color: var(--ad-muted);
  border-bottom: 1px solid var(--ad-border);
}

.preview-body {
  margin: 0;
  padding: 10px 12px;
  max-height: 140px;
  overflow: auto;
  white-space: pre-wrap;
  overflow-wrap: anywhere;
  font-family: var(--ad-mono);
  font-size: 12px;
  line-height: 1.5;
  color: var(--ad-text);
}

.actions {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 12px;
}

.footer-tip {
  font-size: 12px;
  color: var(--ad-muted);
}

.action-buttons {
  display: flex;
  align-items: center;
  gap: 8px;
}
</style>
