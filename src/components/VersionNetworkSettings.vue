<script setup lang="ts">
import { nextTick, ref, watch } from 'vue'
import Icon from './PostToolIcon.vue'

const proxyUrl = defineModel<string>({ required: true })
const props = defineProps<{ disabled: boolean }>()
const open = ref(false)
const draft = ref('')
const error = ref('')
const container = ref<HTMLElement | null>(null)
const trigger = ref<HTMLButtonElement | null>(null)
const input = ref<HTMLInputElement | null>(null)

function close() {
  open.value = false
  trigger.value?.focus({ preventScroll: true })
}
function onEscape(event: KeyboardEvent) {
  if (!open.value || event.isComposing) return
  event.stopPropagation()
  event.preventDefault()
  close()
}
async function toggle() {
  if (open.value) return close()
  draft.value = proxyUrl.value
  error.value = ''
  open.value = true
  await nextTick()
  input.value?.focus()
  input.value?.select()
}
function save() {
  const value = draft.value.trim()
  if (value && (!input.value?.validity.valid || !/^https?:\/\/[^\s"'\x60]+$/.test(value))) {
    error.value = '请输入完整的 HTTP 或 HTTPS 代理地址。'
    input.value?.focus()
    return
  }
  proxyUrl.value = value
  close()
}
watch(open, (shown, _previous, onCleanup) => {
  if (!shown) return
  const dismissOutside = (event: Event) => {
    if (event.target instanceof Node && !container.value?.contains(event.target)) open.value = false
  }
  document.addEventListener('pointerdown', dismissOutside)
  document.addEventListener('focusin', dismissOutside)
  onCleanup(() => {
    document.removeEventListener('pointerdown', dismissOutside)
    document.removeEventListener('focusin', dismissOutside)
  })
})
watch(() => props.disabled, disabled => { if (disabled) open.value = false })
</script>

<template>
  <div ref="container" class="network-settings" @keydown.esc="onEscape">
    <button ref="trigger" type="button" class="network-trigger" :disabled="disabled"
      :aria-expanded="open" aria-controls="version-proxy-settings" @click="toggle">
      <Icon name="network" />
      <span class="network-label"><strong>网络设置</strong><small>{{ proxyUrl.trim() ? '已启用代理' : '直接连接' }}</small></span>
      <Icon name="chevron" class="network-chevron" />
    </button>
    <form v-if="open" id="version-proxy-settings" class="proxy-form" aria-label="网络设置" novalidate @submit.prevent="save">
      <label for="version-proxy-url">代理地址</label>
      <input id="version-proxy-url" ref="input" v-model="draft" type="url" autocomplete="off"
        spellcheck="false" maxlength="256" placeholder="http://127.0.0.1:7890" :aria-invalid="!!error"
        :aria-describedby="error ? 'version-proxy-error' : 'version-proxy-hint'" @input="error = ''" />
      <p v-if="error" id="version-proxy-error" class="proxy-error" role="alert">{{ error }}</p>
      <p v-else id="version-proxy-hint">检测和下载时使用。留空时直接连接。</p>
      <div class="proxy-actions">
        <button type="button" class="btn btn-small btn-ghost" @click="close">取消</button>
        <button type="submit" class="btn btn-small btn-primary">保存</button>
      </div>
    </form>
  </div>
</template>

<style scoped>
.network-settings { position: relative; flex: none; padding: 12px 14px; border-top: 1px solid var(--vc-line); }
.network-trigger {
  display: flex; align-items: center; gap: 10px; width: 100%; padding: 6px 8px;
  border-radius: 5px; color: var(--vc-text); text-align: left;
}
.network-trigger:hover:not(:disabled), .network-trigger[aria-expanded='true'] { background: var(--vc-hover); }
.network-trigger svg { flex: none; width: 16px; height: 16px; color: var(--vc-muted); }
.network-chevron { margin-left: auto; }
.network-label { display: grid; gap: 2px; }
.network-label strong { font-size: 13px; font-weight: 600; }
.network-label small, .proxy-form p { font-size: 12px; color: var(--vc-muted); }
.proxy-form {
  position: absolute; left: 12px; bottom: calc(100% + 4px); z-index: 4; width: 288px;
  max-width: calc(100vw - 56px); padding: 16px; border: 1px solid var(--vc-edge);
  border-radius: 7px; background: var(--vc-surface); box-shadow: var(--ad-shadow-menu);
}
.proxy-form label { font-size: 14px; font-weight: 600; }
.proxy-form input {
  width: 100%; height: 34px; margin: 8px 0 4px; padding: 0 8px; border: 1px solid var(--vc-edge);
  border-radius: 4px; color: var(--vc-text); background: var(--vc-panel); font: 13px var(--ad-mono);
}
.proxy-form p { margin: 0; }
.proxy-form .proxy-error { color: var(--vc-error); }
.proxy-actions { display: flex; justify-content: flex-end; gap: 8px; margin-top: 12px; }
.proxy-actions .btn { min-height: 32px; border-radius: 5px; }
.proxy-actions .btn-primary { background: var(--ad-primary); border-color: var(--ad-primary); color: var(--ad-primary-text); }
@media (max-width: 900px) { .network-settings { padding-inline: 8px; } }
@media (max-width: 724px) {
  .network-settings { padding: 0 10px 8px; border-top: 0; }
  .network-trigger { width: auto; gap: 7px; }
  .network-label { display: flex; align-items: baseline; gap: 8px; }
  .network-chevron { display: none; }
  .proxy-form { top: 100%; bottom: auto; }
}
</style>
