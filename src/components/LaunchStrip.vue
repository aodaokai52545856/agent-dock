<script setup lang="ts">
import { computed } from 'vue'
import { isMac } from '../lib/platform'
import { canBrowseSessionHistory, sessionHistoryHint } from '../lib/sessionPromptHistory'
import { activeLive, selectedProject, store } from '../lib/store'
import { toolLabel } from '../lib/types'

const emit = defineEmits<{
  close: []
  redraw: []
  scrollBottom: []
  history: []
}>()

const props = defineProps<{
  loading?: boolean
  loadingText?: string
}>()

const proxyText = computed(() => {
  const project = selectedProject.value
  if (!project) return '未选项目'
  return project.proxyEnabled ? project.proxyUrl : '代理关'
})

const title = computed(() => activeLive.value?.title ?? '未打开会话')
const live = computed(() => Boolean(activeLive.value))
const showHistory = computed(() => canBrowseSessionHistory(activeLive.value))
const historyShortcut = computed(() => sessionHistoryHint(isMac))
const antigravityAccount = computed(() =>
  activeLive.value?.toolId === 'antigravity' ? activeLive.value.account?.name || '账号未识别' : ''
)
</script>

<template>
  <header
    v-if="live || loading"
    class="strip"
    aria-label="当前启动"
  >
    <span class="ticket">
      <strong :title="selectedProject?.name">{{ selectedProject?.name ?? '项目' }}</strong>
      <span class="dot">·</span>
      <span>{{ activeLive ? toolLabel(activeLive.toolId) : selectedProject ? toolLabel(store.selectedTool) : '工具' }}</span>
      <span v-if="activeLive?.toolId==='omp'">{{ activeLive.kind==='ompRpc'?'封装模式':'原生模式' }}</span>
      <template v-if="antigravityAccount">
        <span class="dot">·</span>
        <span class="account" :title="antigravityAccount">{{ antigravityAccount }}</span>
      </template>
      <span class="dot">·</span>
      <span class="proxy" :class="{ on: selectedProject?.proxyEnabled }" :title="proxyText">{{ proxyText }}</span>
      <span class="dot">·</span>
      <span class="title" :title="title">{{ title }}</span>
    </span>
    <div class="tools">
      <button
        v-if="showHistory"
        type="button"
        class="tool"
        :disabled="loading"
        :title="`查看当前会话独立输入历史（${historyShortcut}）`"
        @click="emit('history')"
      >输入历史</button>
      <button
        v-if="activeLive?.toolId === 'omp'"
        type="button"
        class="tool"
        :disabled="loading"
        title="滚动到最新内容，并继续跟随输出"
        @click="emit('scrollBottom')"
      >滚动到底部</button>
      <button
        v-if="activeLive?.toolId === 'omp' && activeLive.kind === 'pty'"
        type="button"
        class="tool"
        title="重新同步原生终端画面，保留当前输入和任务"
        @click="emit('redraw')"
      >重绘终端</button>
      <span
        class="pulse"
        :class="{ 'is-live': live && !loading, 'is-loading': loading }"
      >
        {{ loading ? (props.loadingText || '正在打开') : live ? '进行中' : '空闲' }}
      </span>
      <button
        v-if="live"
        type="button"
        class="tool tool-close"
        aria-label="关闭会话"
        @click="emit('close')"
      >
        关闭会话
      </button>
    </div>
  </header>
</template>

<style scoped>
.strip {
  position: relative;
  z-index: 2;
  flex-shrink: 0;
  height: 32px;
  display: flex;
  align-items: center;
  gap: 12px;
  padding: 0 var(--ad-stage-pad);
  overflow: hidden;
  isolation: isolate;
  background: var(--ad-sidebar);
  border-bottom: 1px solid var(--ad-border);
}

.ticket {
  min-width: 0;
  flex: 1;
  display: flex;
  align-items: center;
  gap: 8px;
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
  overflow: hidden;
}

.ticket strong {
  color: var(--ad-text);
  font-weight: 600;
  max-width: 25%;
  min-width: 0;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
}

.proxy { min-width: 0; max-width: 28%; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.account {
  min-width: 0;
  max-width: 35%;
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--ad-antigravity);
}
.ticket > .dot { flex-shrink: 0; }

.dot {
  opacity: 0.5;
}

.on {
  color: var(--ad-success);
}

.title {
  overflow: hidden;
  text-overflow: ellipsis;
  white-space: nowrap;
  color: var(--ad-text);
}

.tools {
  display: flex;
  align-items: center;
  flex-shrink: 0;
  margin-left: auto;
  gap: 2px;
}

.pulse {
  display: inline-flex;
  align-items: center;
  gap: 6px;
  height: 22px;
  padding: 0 8px 0 2px;
  margin-right: 4px;
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
}

.pulse::before {
  content: '';
  width: 6px;
  height: 6px;
  border-radius: 50%;
  background: var(--ad-faint);
}

.pulse.is-live {
  color: var(--ad-success);
}

.pulse.is-live::before {
  background: var(--ad-success);
}

.pulse.is-loading {
  color: var(--ad-accent);
}

.pulse.is-loading::before {
  background: var(--ad-accent);
}

.tool {
  height: 22px;
  padding: 0 8px;
  border-radius: var(--ad-radius-control);
  font-size: 12px;
  line-height: 20px;
  color: var(--ad-muted);
}

.tool:hover {
  color: var(--ad-text);
  background: var(--ad-hover);
}

.tool-close:hover {
  color: var(--ad-error);
}
</style>
