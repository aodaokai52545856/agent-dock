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
    <button ref="trigger" type="button" class="project-trigger" aria-haspopup="dialog" :aria-expanded="open" :aria-controls="open ? 'sidebar-project-menu' : undefined"
      :aria-label="'选择项目，当前' + (selectedProject?.name || '未选择')" :title="selectedProject?.path || '选择项目'"
      @click="toggle" @contextmenu.prevent.stop="showMenu($event, selectedProject?.id)">
      <svg viewBox="0 0 16 16" aria-hidden="true"><path d="M2 4.5h4l1.5 1.7H14V13H2z" /></svg>
      <span class="option-name">{{ selectedProject?.name || '选择项目' }}</span>
      <span v-if="counts.get(store.selectedProjectId)?.open" class="project-live" :title="counts.get(store.selectedProjectId)?.open + ' 个已打开窗口'">{{ counts.get(store.selectedProjectId)?.open }}</span>
      <span v-if="counts.get(store.selectedProjectId)?.busy" class="project-busy" :title="counts.get(store.selectedProjectId)?.busy + ' 个正在运行'">{{ counts.get(store.selectedProjectId)?.busy }}</span>
      <svg class="chevron" :class="{ up: open }" viewBox="0 0 12 12" aria-hidden="true"><path d="m2.4 4.2 3.6 3.6 3.6-3.6" /></svg>
    </button>
    <button type="button" class="project-action" aria-label="添加项目" @click="dismiss(); emit('add')">＋ 添加</button>
    <div v-if="open" id="sidebar-project-menu" class="ad-menu project-menu" role="dialog" aria-label="选择项目" @click.stop>
      <label class="project-search-row">
        <svg viewBox="0 0 18 18" aria-hidden="true"><circle cx="7.5" cy="7.5" r="4.75"/><path d="m11.1 11.1 4.1 4.1"/></svg>
        <input ref="search" v-model="query" class="project-search" type="search" placeholder="搜索项目名称或目录" aria-label="搜索项目名称或目录"
          @keydown.down.prevent="move($event, 1)" @keydown.up.prevent="move($event, -1)" @keydown.enter.prevent="matches[0] && choose(matches[0].id)" />
      </label>
      <div ref="list" class="project-options" @keydown.down.prevent="move($event, 1)" @keydown.up.prevent="move($event, -1)">
        <button v-for="p in matches" :key="p.id" type="button" class="ad-menu-item project-option" :class="{ 'is-active': p.id === store.selectedProjectId }"
          :aria-pressed="p.id === store.selectedProjectId" :title="p.path" @click="choose(p.id)" @contextmenu.prevent.stop="showMenu($event, p.id)">
          <span class="option-name">{{ p.name }}</span>
          <span v-if="counts.get(p.id)?.open" class="project-live" :title="counts.get(p.id)?.open + ' 个已打开窗口'">{{ counts.get(p.id)?.open }}</span>
          <span v-if="counts.get(p.id)?.busy" class="project-busy" :title="counts.get(p.id)?.busy + ' 个正在运行'">{{ counts.get(p.id)?.busy }}</span>
          <svg v-if="p.id === store.selectedProjectId" class="check" viewBox="0 0 16 16" aria-hidden="true"><path d="m3.5 8 3 3 6-6.5"/></svg>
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
.project-bar {
  --picker-accent: color-mix(in srgb, var(--ad-success) 65%, var(--ad-text));
  --picker-hover: color-mix(in srgb, var(--ad-text) 6%, transparent);
  --picker-selected: color-mix(in srgb, var(--ad-success) 13%, transparent);
  position: relative;
  display: grid;
  grid-template-columns: auto minmax(0, 1fr) auto;
  align-items: center;
  gap: 8px;
  margin: 0 12px 8px;
}
.project-label, .project-action, .project-footer, .empty { color: var(--ad-muted); font-size: 12px; }
.project-trigger {
  display: flex;
  align-items: center;
  gap: 8px;
  min-width: 0;
  height: 32px;
  padding: 0 9px;
  border-radius: 7px;
  background: var(--ad-glass-soft);
}
.project-trigger:is(:hover, [aria-expanded='true']) { background: var(--picker-hover); }
.option-name { min-width: 0; flex: 1; overflow: hidden; white-space: nowrap; text-overflow: ellipsis; text-align: left; }
.project-trigger svg, .project-search-row svg, .check {
  flex: none;
  width: 15px;
  height: 15px;
  fill: none;
  stroke: currentColor;
  stroke-width: 1.5;
  stroke-linecap: round;
  stroke-linejoin: round;
}
.project-trigger svg { color: var(--ad-muted); }
.project-trigger .chevron { width: 11px; transition: transform var(--ad-transition); }
.chevron.up { transform: rotate(180deg); }
.project-action { min-height: 28px; padding: 0 4px; border-radius: 4px; white-space: nowrap; }
.project-action:hover:not(:disabled) { color: var(--ad-text); background: var(--picker-hover); }
.project-action.remove:hover:not(:disabled) { color: var(--ad-error); }
.project-trigger:focus-visible, .project-action:focus-visible {
  outline: none;
  box-shadow: inset 0 -2px var(--picker-accent);
}

.project-menu {
  position: absolute;
  inset-inline: 0;
  top: calc(100% + 6px);
  z-index: 55;
  padding: 6px;
  border: 0;
  border-radius: 12px;
  background: var(--ad-float-solid);
  box-shadow: 0 8px 24px color-mix(in srgb, var(--ad-mask) 55%, transparent);
  backdrop-filter: none;
  -webkit-backdrop-filter: none;
}
.project-search-row {
  display: flex;
  align-items: center;
  gap: 9px;
  padding: 0 10px;
  color: var(--ad-muted);
  cursor: text;
}
.project-search-row:focus-within { color: var(--picker-accent); }
.project-search-row .project-search {
  flex: 1;
  min-width: 0;
  height: 36px;
  padding: 0;
  appearance: none;
  border: 0;
  border-radius: 0;
  background: transparent;
  color: var(--ad-text);
  caret-color: var(--picker-accent);
  font-size: var(--ad-font-sm);
}
.project-search-row .project-search:focus { outline: none; box-shadow: none; }
.project-options {
  --thumb: color-mix(in srgb, var(--ad-text) 20%, transparent);
  max-height: min(230px, 35vh);
  margin: 3px 0;
  overflow: hidden auto;
  overscroll-behavior: contain;
  scrollbar-gutter: stable;
  scrollbar-width: thin;
  scrollbar-color: var(--thumb) transparent;
}
.project-options:is(:hover, :focus-within) { --thumb: color-mix(in srgb, var(--ad-text) 32%, transparent); }
@supports selector(::-webkit-scrollbar) {
  /* WebView2's standard thin scrollbar overrides the thumb shape and shows arrow buttons. */
  .project-options { scrollbar-width: auto; scrollbar-color: auto; }
  .project-options::-webkit-scrollbar { width: 10px; }
  .project-options::-webkit-scrollbar-button { display: none; width: 0; height: 0; }
  .project-options::-webkit-scrollbar-track { background: transparent; }
  .project-options::-webkit-scrollbar-thumb {
    min-height: 24px;
    border: 3px solid transparent;
    border-radius: 999px;
    background: var(--thumb) padding-box;
  }
  .project-options::-webkit-scrollbar-thumb:hover,
  .project-options::-webkit-scrollbar-thumb:active { background-color: var(--ad-scrollbar-hover); }
}
.project-option { gap: 8px; border-radius: 6px; }
.project-option:hover:not(:disabled), .project-option:focus-visible { background: var(--picker-hover); }
.project-option.is-active { background: var(--picker-selected); }
.project-option.is-active:is(:hover, :focus-visible) { background: color-mix(in srgb, var(--ad-success) 18%, transparent); }
.project-option:focus-visible { outline: none; box-shadow: inset 2px 0 var(--picker-accent); }
.project-live, .project-busy { color: var(--ad-success); font-size: 12px; }
.project-busy { color: var(--ad-busy); }
.check { color: var(--picker-accent); stroke-width: 1.9; }
.project-footer { display: flex; align-items: center; gap: 4px; padding: 3px 3px 0 10px; }
.project-footer > span { margin-right: auto; }
.empty { padding: 8px 10px; margin: 0; }
.project-context { position: fixed; width: 180px; z-index: 80; }

@media (forced-colors: active) {
  .project-menu { outline: 1px solid CanvasText; }
  .project-bar :is(button, .project-search):focus-visible { outline: 2px solid Highlight; outline-offset: -2px; }
  .project-options { scrollbar-width: thin; scrollbar-color: auto; }
}
</style>
