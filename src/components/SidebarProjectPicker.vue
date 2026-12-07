<script setup lang="ts">
import { computed, nextTick, onMounted, onUnmounted, ref, watch } from 'vue'
import { clampOverlayBox, layout, sidebarPaneWidth } from '../lib/layout'
import { projectLiveCounts } from '../lib/livePulse'
import { selectedProject, store } from '../lib/store'

const props = defineProps<{ now: number }>()
const emit = defineEmits<{
  add: []
  edit: [id: string]
  remove: [id: string]
  select: [id: string]
  'close-all': [id: string]
}>()
const container = ref<HTMLElement>()
const trigger = ref<HTMLButtonElement>()
const search = ref<HTMLInputElement>()
const list = ref<HTMLElement>()
const context = ref<HTMLElement>()
const open = ref(false)
const query = ref('')
const menu = ref<{ id: string; x: number; y: number } | null>(null)
const matches = computed(() => {
  const text = query.value.trim().toLowerCase()
  return store.projects.filter(p => !text || p.name.toLowerCase().includes(text) || p.path.toLowerCase().includes(text))
})
const counts = computed(() => {
  const projects = open.value ? matches.value : selectedProject.value ? [selectedProject.value] : []
  return new Map(projects.map(p => [p.id, projectLiveCounts(store.live, p.id, store.ptyDataAt, props.now)]))
})

function dismiss() {
  open.value = false
  menu.value = null
}
async function toggle() {
  if (open.value) return dismiss()
  open.value = true
  query.value = ''
  await nextTick()
  search.value?.focus()
}
function choose(id: string) {
  dismiss()
  trigger.value?.focus()
  emit('select', id)
}
function manage(action: 'edit' | 'remove') {
  const id = selectedProject.value?.id
  dismiss()
  if (!id) return
  if (action === 'edit') emit('edit', id)
  else emit('remove', id)
}
function move(event: KeyboardEvent, direction: number) {
  const options = Array.from(list.value?.querySelectorAll<HTMLButtonElement>('button') || [])
  if (!options.length) return
  const index = options.indexOf(event.target as HTMLButtonElement)
  const next = index < 0 ? (direction > 0 ? 0 : options.length - 1) : (index + direction + options.length) % options.length
  options[next].focus()
}
function escape() {
  dismiss()
  trigger.value?.focus()
}
async function showMenu(event: MouseEvent, id?: string) {
  if (!id) return
  const pos = clampOverlayBox({ x: event.clientX, y: event.clientY, width: 180, height: 48 },
    { windowWidth: window.innerWidth, windowHeight: window.innerHeight, containRight: sidebarPaneWidth() })
  menu.value = { id, ...pos }
  await nextTick()
  context.value?.querySelector('button')?.focus()
}
function outside(event: Event) {
  if (event.target instanceof Node && !container.value?.contains(event.target) && !context.value?.contains(event.target)) dismiss()
}
watch(() => [layout.sidebarCollapsed, store.appMode, store.selectedProjectId], dismiss)
onMounted(() => {
  document.addEventListener('pointerdown', outside)
  document.addEventListener('focusin', outside)
  window.addEventListener('blur', dismiss)
})
onUnmounted(() => {
  document.removeEventListener('pointerdown', outside)
  document.removeEventListener('focusin', outside)
  window.removeEventListener('blur', dismiss)
})
</script>

<template>
  <div ref="container" class="project-bar" @keydown.esc.stop="escape">
    <span class="project-label">项目</span>
    <button ref="trigger" type="button" class="project-trigger" aria-haspopup="dialog" :aria-expanded="open"
      :aria-label="'选择项目，当前' + (selectedProject?.name || '未选择')" :title="selectedProject?.path || '选择项目'"
      @click="toggle" @contextmenu.prevent.stop="showMenu($event, selectedProject?.id)">
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4.5h4l1.5 1.7H14V13H2z" /></svg>
      <span class="option-name">{{ selectedProject?.name || '选择项目' }}</span>
      <span v-if="counts.get(store.selectedProjectId)?.open" class="project-live" :title="counts.get(store.selectedProjectId)?.open + ' 个已打开窗口'">{{ counts.get(store.selectedProjectId)?.open }}</span>
      <span v-if="counts.get(store.selectedProjectId)?.busy" class="project-busy" :title="counts.get(store.selectedProjectId)?.busy + ' 个正在运行'">{{ counts.get(store.selectedProjectId)?.busy }}</span>
      <svg class="chevron" :class="{ up: open }" viewBox="0 0 12 12" aria-hidden="true"><path d="m2.4 4.2 3.6 3.6 3.6-3.6" /></svg>
    </button>
    <button type="button" class="project-action" aria-label="添加项目" @click="dismiss(); emit('add')">＋ 添加</button>
    <div v-if="open" class="ad-menu project-menu" role="dialog" aria-label="选择项目" @click.stop>
      <input ref="search" v-model="query" class="project-search" type="search" placeholder="搜索项目名称或目录" aria-label="搜索项目名称或目录"
        @keydown.down.prevent="move($event, 1)" @keydown.up.prevent="move($event, -1)" @keydown.enter.prevent="matches[0] && choose(matches[0].id)" />
      <div ref="list" class="project-options" @keydown.down.prevent="move($event, 1)" @keydown.up.prevent="move($event, -1)">
        <button v-for="p in matches" :key="p.id" type="button" class="ad-menu-item project-option" :class="{ 'is-active': p.id === store.selectedProjectId }"
          :aria-pressed="p.id === store.selectedProjectId" :title="p.path" @click="choose(p.id)" @contextmenu.prevent.stop="showMenu($event, p.id)">
          <span class="option-name">{{ p.name }}</span>
          <span v-if="counts.get(p.id)?.open" class="project-live" :title="counts.get(p.id)?.open + ' 个已打开窗口'">{{ counts.get(p.id)?.open }}</span>
          <span v-if="counts.get(p.id)?.busy" class="project-busy" :title="counts.get(p.id)?.busy + ' 个正在运行'">{{ counts.get(p.id)?.busy }}</span>
          <span v-if="p.id === store.selectedProjectId" class="check" aria-hidden="true">✓</span>
        </button>
        <p v-if="!matches.length" class="empty">{{ query.trim() ? '没有匹配的项目' : '还没有项目，请添加目录。' }}</p>
      </div>
      <div class="project-footer">
        <span>{{ matches.length }} 个项目</span>
        <button type="button" class="project-action" :disabled="!selectedProject" @click="manage('edit')">编辑当前项目</button>
        <button type="button" class="project-action remove" :disabled="!selectedProject" @click="manage('remove')">移除</button>
      </div>
    </div>
    <Teleport to="body">
      <div v-if="menu" ref="context" class="ad-menu project-context" role="menu" :style="{ left: menu.x + 'px', top: menu.y + 'px' }" @keydown.esc="escape">
        <button type="button" class="ad-menu-item" role="menuitem" :disabled="!counts.get(menu.id)?.open"
          @click="emit('close-all', menu.id); dismiss()">关闭所有会话</button>
      </div>
    </Teleport>
  </div>
</template>

<style scoped>
.project-bar { position:relative; display:grid; grid-template-columns:auto minmax(0,1fr) auto; align-items:center; gap:8px; margin:0 12px 8px; }
.project-label, .project-action, .project-footer, .empty { color:var(--ad-muted); font-size:12px; }
.project-trigger { height:32px; min-width:0; display:flex; align-items:center; gap:8px; padding:0 8px; border:1px solid var(--ad-border-strong); border-radius:var(--ad-radius-control); background:var(--ad-hover); }
.option-name { min-width:0; flex:1; overflow:hidden; white-space:nowrap; text-overflow:ellipsis; text-align:left; }
.project-trigger svg { width:15px; height:15px; flex-shrink:0; fill:none; stroke:var(--ad-muted); stroke-width:1.4; stroke-linejoin:round; }
.project-trigger .chevron { width:11px; }
.chevron.up { transform:rotate(180deg); }
.project-action { min-height:28px; padding:0 4px; white-space:nowrap; }
.project-action:hover:not(:disabled) { color:var(--ad-text); }
.project-action.remove:hover:not(:disabled) { color:var(--ad-error); }
.project-menu { position:absolute; top:calc(100% + 4px); left:0; right:0; z-index:55; background:var(--ad-float-solid); }
.project-search { width:100%; height:32px; }
.project-options { max-height:min(230px,35vh); overflow:auto; margin-block:4px; }
.project-option { gap:6px; }
.project-live, .project-busy, .check { color:var(--ad-success); font-size:12px; }
.project-busy { color:var(--ad-busy); }
.project-footer { display:flex; align-items:center; gap:4px; border-top:1px solid var(--ad-border); padding:4px 2px 0; }
.project-footer span { margin-right:auto; }
.empty { padding:8px; margin:0; }
.project-context { position:fixed; width:180px; z-index:80; }
</style>
