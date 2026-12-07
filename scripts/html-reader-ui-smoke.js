// Run with playwright-cli run-code against the app in a fresh browser context.
// An optional self-contained report fixture can be passed to exercise the same four-tab flow.
async (page, report) => {
  const panels = [1, 2, 3, 4]
  const text = report?.text || [
    '<!doctype html><meta charset="utf-8"><title>报告</title><a href="#cmpTabs">报告目录</a><div id="cmpTabs">',
    ...panels.map(i => '<button class="tab-btn" data-target="c' + i + '">板斧' + i + '</button>'),
    '</div><style>.cmp-panel{display:none}.cmp-panel.active{display:block}</style>',
    ...panels.map(i => '<section class="cmp-panel ' + (i === 1 ? 'active' : '') + '" id="c' + i + '">内容' + i + '</section>'),
    '<script>document.querySelectorAll(".tab-btn").forEach(btn => btn.onclick = () => {',
    'document.querySelector(".cmp-panel.active").classList.remove("active");',
    'document.getElementById(btn.dataset.target).classList.add("active")})</script>'
  ].join('')
  const path = report?.path || 'C:/测试 项目/报告 #50%.html'
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.addInitScript(({ text, path }) => {
    if (self !== top) return
    const session = { id: 'report-session', title: '报告会话', toolId: 'antigravity', updatedAt: 100000 }
    const live = { ptyId: 'test-terminal', projectId: 'project', sessionId: session.id, alive: true,
      toolId: session.toolId, title: session.title, openedAt: 100000, key: 'project|antigravity|report-session' }
    const file = { kind: 'doc', title: 'HTML 报告', path, relPath: 'docs/report.html', updatedAt: 100000, exists: true }
    const md = { kind: 'doc', title: 'Markdown 说明', path: 'C:/test/readme.md', relPath: 'readme.md', updatedAt: 100000 }
    const summary = { kind: 'summary', title: '第 2 轮 · hi', round: 2,
      path: 'agent-dock:round:antigravity/report-session/r2', updatedAt: new Date(2026, 10, 24, 11, 21, 59).getTime() }
    const calls = window.readerCalls = []
    let seq = 0
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      transformCallback() { return ++seq }, unregisterCallback() {},
      async invoke(cmd, args = {}) {
        switch (cmd) {
          case 'load_app_state': return { settings: {}, projects: [{ id: 'project', name: '预览', path: 'C:/test', proxyEnabled: false }] }
          case 'probe_tools': return { antigravity: { found: true } }
          case 'list_sessions': return { ok: true, sessions: args.toolId === 'antigravity' ? [session] : [] }
          case 'list_live_ptys': return [live]
          case 'pty_open': return live
          case 'list_session_docs': return [file, md, summary]
          case 'read_session_doc':
            if (args.path === summary.path) return { ...summary, text: 'Hi! How can I help you today?' }
            return args.path === path ? { ...file, text } : { ...md, text: '# 说明\n\n正文。' }
          case 'plugin:event|listen': return args.handler
          case 'version_task_state': return { tasks: [], revision: 0 }
          case 'app_version': return 'test'
          case 'host_platform': return 'windows'
          case 'open_session_html':
          case 'clipboard_write': calls.push([cmd, args]); return
          default: return null
        }
      }
    }
  }, { text, path })
  const assert = (ok, message) => { if (!ok) throw new Error(message) }
  await page.setViewportSize({ width: 1440, height: 900 })
  await page.goto(/^https?:/.test(page.url()) ? page.url() : 'http://127.0.0.1:1421')
  await page.locator('.row-main').filter({ hasText: '报告会话' }).click()
  await page.getByRole('button', { name: '打开会话文档', exact: true }).click()
  const docs = page.getByRole('complementary', { name: '会话文档' })
  await docs.getByRole('button', { name: /HTML 报告/ }).click()
  const dialog = page.getByRole('dialog', { name: '文档阅读' })
  const frame = dialog.frameLocator('.html-preview')
  for (const i of [2, 3, 4, 1, 3]) {
    await frame.locator('#cmpTabs .tab-btn[data-target="c' + i + '"]').click()
    await frame.locator('#c' + i + '.active').waitFor()
    assert(await frame.locator('.cmp-panel:visible').count() === 1, 'Multiple visible report panels')
  }
  await dialog.getByRole('tab', { name: 'HTML 原文' }).click()
  assert(await dialog.locator('.source').textContent() === text, 'Source changed')
  await dialog.getByRole('tab', { name: '阅读', exact: true }).click()
  await frame.locator('#c3.active').waitFor()
  assert(await frame.locator('html').evaluate(() => self.origin) === 'null', 'Report needs an isolated origin')
  const link = frame.locator('a[href^="#"]').first()
  const fragment = await link.getAttribute('href')
  await link.click()
  await frame.locator(':target').waitFor({ state: 'attached' })
  assert(await frame.locator(':target').getAttribute('id') === fragment.slice(1), 'Report navigation left the document')
  await dialog.getByRole('button', { name: '用浏览器打开' }).click()
  await dialog.getByRole('button', { name: '复制路径' }).click()
  const calls = await page.evaluate(() => window.readerCalls)
  assert(calls.some(([c, a]) => c === 'open_session_html' && a.projectId === 'project' && a.path === path), 'Wrong file sent to browser')
  assert(calls.some(([c, a]) => c === 'clipboard_write' && a.text === path), 'Wrong path copied')
  await dialog.getByLabel('更多文档操作').click()
  await dialog.getByRole('button', { name: '复制正文' }).click()
  assert(await page.evaluate(() => window.readerCalls.at(-1)[1].text) === text, 'Copy content stopped working')
  const sizes = []
  for (const [width, height] of [[2560, 1398], [1100, 640], [390, 540]]) {
    await page.setViewportSize({ width, height })
    const box = await dialog.locator('iframe').boundingBox()
    assert(box.height >= height - 45 && box.width >= width - 2, 'HTML reading area is too small')
    assert(await dialog.evaluate(el => el.scrollWidth <= el.clientWidth), 'Reader toolbar overflows')
    sizes.push({ width, height, toolbar: height - box.height })
  }
  await dialog.getByRole('button', { name: '还原' }).click()
  await dialog.getByRole('button', { name: '全屏阅读' }).click()
  await dialog.getByRole('button', { name: '关闭', exact: true }).click()
  await page.setViewportSize({ width: 1440, height: 900 })
  await docs.getByRole('button', { name: /Markdown 说明/ }).click()
  await dialog.locator('article h1').getByText('说明').waitFor()
  await dialog.getByRole('tab', { name: 'Markdown 原文' }).click()
  assert(await dialog.locator('.source').textContent() === '# 说明\n\n正文。', 'Markdown no longer renders correctly')
  await dialog.getByRole('button', { name: '关闭', exact: true }).click()
  await docs.getByRole('tab', { name: /每轮总结/ }).click()
  await docs.getByRole('button', { name: /hi/i }).click()
  await dialog.locator('.md').getByText('Hi! How can I help you today?', { exact: true }).waitFor()
  await dialog.getByRole('tab', { name: 'Markdown 原文' }).click()
  const summarySize = await dialog.boundingBox()
  assert(summarySize.width <= 680 && summarySize.height < 240, 'Archived summary did not use the compact reader')
  await dialog.screenshot({ path: '.playwright-cli/summary-archive-source.png' })
  assert(!errors.length, errors.join('\n'))
  return { panels: 4, sizes, copiedPath: true, browserCommand: true, markdown: true, summarySize }
}
