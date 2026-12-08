export type UiTheme = 'system' | 'light' | 'dark'

export type Appearance = {
  theme: UiTheme
  uiFontSize: number
  accent: string
  background: string
  foreground: string
  uiFontFamily: string
  contentFontFamily: string
  codeFontFamily: string
  contrast: number
  translucentSidebar: boolean
}

type Rgb = { r: number; g: number; b: number }

export const UI_FONT_MIN = 11
export const UI_FONT_MAX = 18
export const UI_FONT_DEFAULT = 13
export const UI_CONTRAST_DEFAULT = 60

export const UI_THEMES: { id: UiTheme; label: string }[] = [
  { id: 'system', label: '系统' },
  { id: 'light', label: '浅色' },
  { id: 'dark', label: '深色' }
]

export const UI_FONTS: { id: string; label: string }[] = [
  { id: '', label: '系统默认' },
  { id: 'Segoe UI', label: 'Segoe UI' },
  { id: 'Microsoft YaHei UI', label: '微软雅黑 UI' },
  { id: 'Microsoft YaHei', label: '微软雅黑' },
  { id: 'Inter', label: 'Inter' },
  { id: 'PingFang SC', label: '苹方' }
]

export const CONTENT_FONTS: { id: string; label: string }[] = [
  { id: '', label: '与界面字体相同' },
  ...UI_FONTS.filter((item) => item.id)
]

export const CODE_FONTS: { id: string; label: string }[] = [
  { id: '', label: '系统默认' },
  { id: 'Cascadia Mono', label: 'Cascadia Mono' },
  { id: 'Cascadia Code', label: 'Cascadia Code' },
  { id: 'Consolas', label: 'Consolas' },
  { id: 'JetBrains Mono', label: 'JetBrains Mono' },
  { id: 'Fira Code', label: 'Fira Code' },
  { id: 'SF Mono', label: 'SF Mono' }
]

const UI_STACK =
  '"Segoe UI Variable Text", "Segoe UI", "Microsoft YaHei UI", "PingFang SC", "Hiragino Sans GB", sans-serif'
const MONO_STACK = '"Cascadia Mono", "Cascadia Code", "SF Mono", Menlo, Monaco, Consolas, monospace'

export function parseTheme(value: unknown): UiTheme {
  if (value === 'light' || value === 'dark' || value === 'system') return value
  return 'system'
}

export function clampUiFontSize(value: number) {
  const n = Number(value)
  if (!Number.isFinite(n)) return UI_FONT_DEFAULT
  return Math.min(UI_FONT_MAX, Math.max(UI_FONT_MIN, Math.round(n)))
}

export function clampContrast(value: number) {
  const n = Number(value)
  if (!Number.isFinite(n)) return UI_CONTRAST_DEFAULT
  return Math.min(100, Math.max(0, Math.round(n)))
}

export function parseHex(value: unknown): string {
  if (typeof value !== 'string') return ''
  const raw = value.trim().replace('#', '')
  if (/^[0-9a-fA-F]{3}$/.test(raw)) {
    return `#${raw[0]}${raw[0]}${raw[1]}${raw[1]}${raw[2]}${raw[2]}`.toUpperCase()
  }
  if (/^[0-9a-fA-F]{6}$/.test(raw)) return `#${raw.toUpperCase()}`
  return ''
}

export function parseFamily(value: unknown, allowed: { id: string }[]) {
  if (typeof value !== 'string') return ''
  return allowed.some((item) => item.id === value) ? value : ''
}

export function resolvedTheme(theme: UiTheme, preferLight = false): 'light' | 'dark' {
  if (theme === 'light' || theme === 'dark') return theme
  return preferLight ? 'light' : 'dark'
}

export function systemPrefersLight() {
  return Boolean(window.matchMedia?.('(prefers-color-scheme: light)')?.matches)
}

export function themeDefaults(resolved: 'light' | 'dark') {
  if (resolved === 'light') {
    return { background: '#FFFDF9', foreground: '#1F1D1A', accent: '#0F766E' }
  }
  return { background: '#0B0F13', foreground: '#ECECEC', accent: '#ECECEC' }
}

export function defaultAppearance(): Appearance {
  return {
    theme: 'system',
    uiFontSize: UI_FONT_DEFAULT,
    accent: '',
    background: '',
    foreground: '',
    uiFontFamily: '',
    contentFontFamily: '',
    codeFontFamily: '',
    contrast: UI_CONTRAST_DEFAULT,
    translucentSidebar: true
  }
}

type AppearanceSettings = {
  uiTheme?: unknown
  uiFontSize?: number
  uiAccent?: string
  uiBackground?: string
  uiForeground?: string
  uiAccentLight?: string
  uiBackgroundLight?: string
  uiForegroundLight?: string
  uiFontFamily?: string
  contentFontFamily?: string
  codeFontFamily?: string
  uiContrast?: number
  translucentSidebar?: boolean
}

export function themeOverrides(
  settings: Pick<
    AppearanceSettings,
    'uiAccent' | 'uiBackground' | 'uiForeground' | 'uiAccentLight' | 'uiBackgroundLight' | 'uiForegroundLight'
  >,
  resolved: 'light' | 'dark'
) {
  if (resolved === 'light') {
    return {
      accent: settings.uiAccentLight,
      background: settings.uiBackgroundLight,
      foreground: settings.uiForegroundLight
    }
  }
  return {
    accent: settings.uiAccent,
    background: settings.uiBackground,
    foreground: settings.uiForeground
  }
}

export function appearanceFromSettings(
  settings: AppearanceSettings,
  preferLight = typeof window !== 'undefined' ? systemPrefersLight() : false
): Appearance {
  const theme = parseTheme(settings.uiTheme)
  const colors = themeOverrides(settings, resolvedTheme(theme, preferLight))
  return parseAppearance({
    theme,
    uiFontSize: settings.uiFontSize,
    accent: colors.accent,
    background: colors.background,
    foreground: colors.foreground,
    uiFontFamily: settings.uiFontFamily,
    contentFontFamily: settings.contentFontFamily,
    codeFontFamily: settings.codeFontFamily,
    contrast: settings.uiContrast,
    translucentSidebar: settings.translucentSidebar
  })
}

export function sanitizeLookSettings(settings: AppearanceSettings) {
  return {
    uiTheme: parseTheme(settings.uiTheme),
    uiFontSize: clampUiFontSize(settings.uiFontSize ?? UI_FONT_DEFAULT),
    uiAccent: parseHex(settings.uiAccent),
    uiBackground: parseHex(settings.uiBackground),
    uiForeground: parseHex(settings.uiForeground),
    uiAccentLight: parseHex(settings.uiAccentLight),
    uiBackgroundLight: parseHex(settings.uiBackgroundLight),
    uiForegroundLight: parseHex(settings.uiForegroundLight),
    uiFontFamily: parseFamily(settings.uiFontFamily, UI_FONTS),
    contentFontFamily: parseFamily(settings.contentFontFamily, CONTENT_FONTS),
    codeFontFamily: parseFamily(settings.codeFontFamily, CODE_FONTS),
    uiContrast: clampContrast(settings.uiContrast ?? UI_CONTRAST_DEFAULT),
    translucentSidebar: settings.translucentSidebar !== false
  }
}

export const TERMINAL_FONT_MIN = 10
export const TERMINAL_FONT_MAX = 22
export const TERMINAL_FONT_DEFAULT = 14

export function clampTerminalFontSize(value: number) {
  if (!Number.isFinite(value)) return TERMINAL_FONT_DEFAULT
  return Math.min(TERMINAL_FONT_MAX, Math.max(TERMINAL_FONT_MIN, Math.round(value)))
}

export function lookPatchFromDraft(
  draft: AppearanceSettings & {
    terminalFontSize?: number
    grokFollowGlass?: boolean
  }
) {
  return {
    ...sanitizeLookSettings(draft),
    terminalFontSize: clampTerminalFontSize(draft.terminalFontSize ?? TERMINAL_FONT_DEFAULT),
    grokFollowGlass: Boolean(draft.grokFollowGlass)
  }
}

export function appearanceToSettings(appearance: Appearance) {
  return {
    uiTheme: appearance.theme,
    uiFontSize: appearance.uiFontSize,
    uiAccent: appearance.accent,
    uiBackground: appearance.background,
    uiForeground: appearance.foreground,
    uiFontFamily: appearance.uiFontFamily,
    contentFontFamily: appearance.contentFontFamily,
    codeFontFamily: appearance.codeFontFamily,
    uiContrast: appearance.contrast,
    translucentSidebar: appearance.translucentSidebar
  }
}

export function parseAppearance(input: Partial<Omit<Appearance, 'theme'>> & { theme?: unknown }): Appearance {
  const base = defaultAppearance()
  return {
    theme: parseTheme(input.theme),
    uiFontSize: clampUiFontSize(input.uiFontSize ?? base.uiFontSize),
    accent: parseHex(input.accent),
    background: parseHex(input.background),
    foreground: parseHex(input.foreground),
    uiFontFamily: parseFamily(input.uiFontFamily, UI_FONTS),
    contentFontFamily: parseFamily(input.contentFontFamily, CONTENT_FONTS),
    codeFontFamily: parseFamily(input.codeFontFamily, CODE_FONTS),
    contrast: clampContrast(input.contrast ?? base.contrast),
    translucentSidebar: input.translucentSidebar !== false
  }
}

export function fontStack(name: string, fallback: string) {
  if (!name) return fallback
  return `"${name}", ${fallback}`
}

export function codeFontStack(name: string) {
  return fontStack(name, MONO_STACK)
}

function toRgb(hex: string): Rgb {
  return {
    r: Number.parseInt(hex.slice(1, 3), 16),
    g: Number.parseInt(hex.slice(3, 5), 16),
    b: Number.parseInt(hex.slice(5, 7), 16)
  }
}

function toHex(rgb: Rgb) {
  const part = (n: number) => Math.max(0, Math.min(255, n)).toString(16).padStart(2, '0')
  return `#${part(rgb.r)}${part(rgb.g)}${part(rgb.b)}`.toUpperCase()
}

export function mixHex(from: string, to: string, amount: number) {
  const a = toRgb(from)
  const b = toRgb(to)
  const t = Math.max(0, Math.min(1, amount))
  return toHex({
    r: Math.round(a.r * t + b.r * (1 - t)),
    g: Math.round(a.g * t + b.g * (1 - t)),
    b: Math.round(a.b * t + b.b * (1 - t))
  })
}

function rgbChannels(hex: string) {
  const rgb = toRgb(hex)
  return `${rgb.r} ${rgb.g} ${rgb.b}`
}

export function glassFill(hex: string, alpha = 'var(--ad-veil)') {
  return `rgb(${rgbChannels(hex)} / ${alpha})`
}

export function chromeSurfaces(background: string, foreground: string) {
  const harbor = mixHex(foreground, background, 0.06)
  const raised = mixHex(foreground, background, 0.09)
  const hover = mixHex(foreground, background, 0.12)
  const selected = mixHex(foreground, background, 0.18)
  return {
    harbor: glassFill(harbor),
    raised: glassFill(raised),
    hover: glassFill(hover),
    selected: glassFill(selected)
  }
}

/** Warm umber the default paper theme shades its chrome with, so grey panels stay warm instead of ash. */
export const LIGHT_PAPER_SHADE = '#58431C'

/**
 * Light theme layers go the other way from dark: the work area is the brightest paper,
 * chrome (title bar, sidebar, status bar) sits a shade below it, floating cards are pure white,
 * and selection is an accent tint rather than a heavier grey.
 */
export function paperSurfaces(background: string, foreground: string, accent: string) {
  const shade = background === themeDefaults('light').background ? LIGHT_PAPER_SHADE : foreground
  return {
    shade,
    chrome: mixHex(shade, background, 0.06),
    harbor: glassFill(mixHex(shade, background, 0.1)),
    raised: glassFill(mixHex('#FFFFFF', background, 0.6)),
    hover: glassFill(mixHex(shade, background, 0.115)),
    selected: glassFill(mixHex(accent, background, 0.11)),
    selectedInk: mixHex(accent, foreground, 0.8)
  }
}

export function inkTones(
  foreground: string,
  background: string,
  contrastPercent: number,
  theme: 'light' | 'dark'
) {
  const contrast = contrastPercent / 100
  const mutedAmt = theme === 'light' ? 0.62 + contrast * 0.25 : 0.32 + contrast * 0.3
  const faintAmt = theme === 'light' ? 0.5 + contrast * 0.25 : 0.18 + contrast * 0.22
  return {
    muted: mixHex(foreground, background, mutedAmt),
    faint: mixHex(foreground, background, faintAmt)
  }
}

export function colorLuminance(hex: string) {
  const parsed = parseHex(hex)
  if (!parsed) return 0
  const { r, g, b } = toRgb(parsed)
  const lin = (channel: number) => {
    const s = channel / 255
    return s <= 0.04045 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4
  }
  return 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
}

export function isDarkColor(hex: string) {
  return colorLuminance(hex) < 0.45
}

/** Dark mode's shared highlight: links, active states, charts and "new" badges on every page. */
export const DARK_SIGNAL = '#5EC2B7'

/**
 * The one colour pages use for highlights. A tinted accent is used as is; a grey accent (the
 * monochrome dark default) falls back to the theme's signal so pages do not invent their own blue.
 */
export function signalColor(accent: string, resolved: 'light' | 'dark') {
  const { r, g, b } = toRgb(accent)
  if (Math.max(r, g, b) - Math.min(r, g, b) >= 40) return accent
  return resolved === 'light' ? themeDefaults('light').accent : DARK_SIGNAL
}

export function themePaint(
  custom: string,
  fallback: string,
  resolved: 'light' | 'dark',
  role: 'surface' | 'ink'
) {
  const hex = parseHex(custom)
  if (!hex) return fallback
  const dark = isDarkColor(hex)
  if (role === 'surface') {
    if (resolved === 'dark' && dark) return hex
    if (resolved === 'light' && !dark) return hex
    return fallback
  }
  if (resolved === 'dark' && !dark) return hex
  if (resolved === 'light' && dark) return hex
  return fallback
}

function setVar(name: string, value: string | null) {
  const root = document.documentElement
  if (!value) root.style.removeProperty(name)
  else root.style.setProperty(name, value)
}

export function applyAppearance(input: Appearance) {
  const appearance = parseAppearance(input)
  const resolved = resolvedTheme(
    appearance.theme,
    typeof window !== 'undefined' ? systemPrefersLight() : false
  )
  const defaults = themeDefaults(resolved)
  const background = themePaint(appearance.background, defaults.background, resolved, 'surface')
  const foreground = themePaint(appearance.foreground, defaults.foreground, resolved, 'ink')
  const accent = themePaint(appearance.accent, defaults.accent, resolved, 'ink')
  const contrast = appearance.contrast / 100
  const tones = inkTones(foreground, background, appearance.contrast, resolved)
  const light = resolved === 'light'
  const paper = light ? paperSurfaces(background, foreground, accent) : null
  const chrome = paper ?? { ...chromeSurfaces(background, foreground), selectedInk: foreground }
  const sidebarInk = paper ? paper.chrome : background
  const ui = fontStack(appearance.uiFontFamily, UI_STACK)
  const content = appearance.contentFontFamily ? fontStack(appearance.contentFontFamily, UI_STACK) : ui
  const root = document.documentElement
  root.dataset.theme = resolved
  root.style.colorScheme = resolved
  setVar('--ad-ui-font-size', String(appearance.uiFontSize))
  setVar('--ad-ink', background)
  setVar('--ad-bg', background)
  setVar('--ad-editor', glassFill(background))
  setVar('--ad-harbor', chrome.harbor)
  setVar('--ad-raised', chrome.raised)
  setVar('--ad-hover', chrome.hover)
  setVar('--ad-selected', chrome.selected)
  setVar('--ad-selected-ink', chrome.selectedInk)
  setVar('--ad-text', foreground)
  setVar('--ad-muted-base', tones.muted)
  setVar('--ad-faint-base', tones.faint)
  setVar('--ad-accent', accent)
  setVar('--ad-accent-hover', mixHex(accent, foreground, 0.65))
  setVar('--ad-accent-active', mixHex(accent, background, 0.82))
  setVar('--ad-filament', accent)
  setVar('--ad-primary', light ? accent : mixHex(foreground, '#FFFFFF', 0.92))
  setVar('--ad-primary-text', light ? '#FFFFFF' : '#111111')
  setVar('--ad-range-accent', accent)
  const signal = signalColor(accent, resolved)
  setVar('--ad-signal', signal)
  setVar('--ad-signal-text', isDarkColor(signal) ? '#FFFFFF' : '#0B0F13')
  setVar('--ad-sidebar', appearance.translucentSidebar ? glassFill(sidebarInk) : sidebarInk)
  setVar('--ad-sans', ui)
  setVar('--ad-display', ui)
  setVar('--ad-content', content)
  setVar('--ad-mono', codeFontStack(appearance.codeFontFamily))
  if (paper) {
    setVar('--ad-border', `rgba(${rgbChannels(paper.shade)} / ${0.11 + contrast * 0.07})`)
    setVar('--ad-border-strong', `rgba(${rgbChannels(paper.shade)} / ${0.2 + contrast * 0.07})`)
  } else {
    setVar('--ad-border', `rgba(${rgbChannels(foreground)} / ${0.06 + contrast * 0.06})`)
    setVar('--ad-border-strong', `rgba(${rgbChannels(foreground)} / ${0.12 + contrast * 0.08})`)
  }
  if (typeof window !== 'undefined') window.dispatchEvent(new Event('ad-appearance'))
}

export function watchSystemTheme(getAppearance: () => Appearance) {
  const media = window.matchMedia?.('(prefers-color-scheme: light)')
  if (!media) return () => {}
  const onChange = () => {
    if (getAppearance().theme === 'system') applyAppearance(getAppearance())
  }
  media.addEventListener('change', onChange)
  return () => media.removeEventListener('change', onChange)
}
