// Run with playwright-cli run-code in a fresh browser context on the app preview.
// The real application is mounted. All desktop commands are isolated from user data.
async page => {
  const errors = []
  page.on('pageerror', error => errors.push(error.message))
  await page.addInitScript(() => {
    const projects = Array.from({ length: 18 }, (_, i) => ({
      id: 'p' + i, name: '项目 ' + i, path: 'C:/fixture/' + i, proxyEnabled: false, proxyUrl: '', createdAt: ''
    }))
    const history = (id, account) => ({
      id, toolId: 'antigravity', account: { id: account, name: account }, title: id,
      updatedAt: 10000, cwd: 'C:/fixture', renameKind: 'overlay'
    })
    const records = {
      p0: [history('旧号的分析', 'old'), history('旧号的报告', 'old'), history('保留的会话', 'keep')],
      p1: [history('旧号的另一个项目', 'old'), history('另一个账号', 'keep')]
    }
    window.addFixtureSession = () => records.p0.push(history('刚创建的会话', 'keep'))
    const windows = [
      { id: 'win1', title: '另一个项目的终端', projectId: 'p1', account: 'old' },
      { id: 'login-test', title: 'Claude 登录窗口' }
    ]
    const callbacks = new Map(), listeners = new Map()
    let next = 0, failOnce = true
    const calls = window.sidebarSmokeCalls = []
    const send = (event, payload) => {
      for (const handler of listeners.get(event) || []) callbacks.get(handler)?.({ event, payload })
    }
    window.__TAURI_EVENT_PLUGIN_INTERNALS__ = { unregisterListener() {} }
    window.__TAURI_INTERNALS__ = {
      metadata: { currentWindow: { label: 'main' }, currentWebview: { label: 'main' } },
      transformCallback(fn) { callbacks.set(++next, fn); return next },
      unregisterCallback(id) { callbacks.delete(id) },
      async invoke(cmd, args = {}) {
        calls.push([cmd, args.ptyId])
        switch (cmd) {
          case 'plugin:event|listen':
            listeners.set(args.event, [...listeners.get(args.event) || [], args.handler])
            return args.handler
          case 'plugin:window|close':
            send('app-exit-checking')
            send('app-exit-requested', [...windows])
            return
          case 'load_app_state': return { settings: {}, projects }
          case 'add_project':
            projects.unshift({ ...args.draft, id: 'added', createdAt: '' })
            return { settings: {}, projects: [...projects] }
          case 'save_settings': return { settings: args.settings, projects }
          case 'probe_tools': return { antigravity: { found: true, path: 'fixture' } }
          case 'list_sessions': return { ok: true, sessions: args.toolId === 'antigravity' ? records[args.projectId] || [] : [] }
          case 'list_live_ptys': return []
          case 'version_task_state': return { tasks: [], revision: 0 }
          case 'app_version': return '0.1.30'
          case 'host_platform': return 'windows'
          case 'pending_app_exit': return null
          case 'pty_kill': {
            if (args.ptyId === 'login-test' && failOnce) {
              failOnce = false
              throw new Error('测试窗口仍在运行')
            }
            windows.splice(windows.findIndex(item => item.id === args.ptyId), 1)
            return
          }
          case 'finish_app_exit': return [...windows]
          default: return null
        }
      }
    }
  })
  const url = /^https?:/.test(page.url()) ? page.url() : 'http://127.0.0.1:1421'
  await page.goto(url)
  const assert = (ok, message) => { if (!ok) throw new Error(message) }
  const button = name => page.getByRole('button', { name, exact: true })
  const picker = page.getByRole('button', { name: /^选择项目，当前/ })
  const selectProject = async text => {
    await picker.click()
    const query = page.getByRole('searchbox', { name: '搜索项目名称或目录' })
    await query.fill(text)
    await query.press('ArrowDown')
    await page.keyboard.press('Enter')
  }
  const oldGroup = page.getByRole('button', { name: /old 的分组操作/ })
  const countCalls = cmd => page.evaluate(cmd => window.sidebarSmokeCalls.filter(([name]) => name === cmd).length, cmd)
  const title = text => page.locator('.row-title').filter({ hasText: text })
  await oldGroup.waitFor()
  assert(!await page.getByRole('button', { name: '刷新会话', exact: true }).count(), 'Duplicate session refresh button is visible')
  await page.evaluate(() => window.addFixtureSession())
  await page.getByRole('complementary', { name: '工作区', exact: true }).getByRole('button', { name: '刷新', exact: true }).click()
  await title('刚创建的会话').waitFor()
  const before = await page.locator('.session-head').boundingBox()
  await picker.click()
  const options = page.locator('.project-options')
  const projectMenu = page.getByRole('dialog', { name: '选择项目' })
  const search = projectMenu.getByRole('searchbox')
  assert(await options.locator('button').count() === 18, 'Project list incomplete')
  assert(await options.evaluate(el => el.scrollHeight > el.clientHeight), 'Long project list is not scrollable')
  assert((await projectMenu.boundingBox()).width > (await picker.boundingBox()).width, 'Menu lost the full project row width')
  assert(await search.evaluate(el => el === document.activeElement), 'Opening the picker did not focus search')
  await options.hover()
  await page.mouse.wheel(0, 480)
  await page.waitForFunction(() => document.querySelector('.project-options').scrollTop > 0)
  await search.press('ArrowUp')
  assert(await options.locator('button').last().evaluate(el => el === document.activeElement), 'Keyboard navigation could not reach the last project')
  assert((await page.locator('.session-head').boundingBox()).y === before.y, 'Project list moved sessions down')
  await page.keyboard.press('Escape')
  assert(await picker.evaluate(el => el === document.activeElement), 'Escape did not return focus to the project picker')
  await button('添加项目').click()
  const add = page.getByRole('dialog', { name: '添加项目' })
  await add.getByLabel('项目文件夹').fill('C:/fixture/new')
  await add.getByPlaceholder('显示在左侧的项目名').fill('新项目')
  await add.getByRole('button', { name: '保存项目' }).click()
  await page.getByRole('button', { name: '选择项目，当前新项目' }).waitFor()
  await selectProject('fixture/0')
  await page.getByRole('searchbox', { name: '搜索会话' }).fill('旧号的分析')
  await oldGroup.click()
  await page.getByRole('menuitem', { name: '从侧栏移除这个账号' }).click()
  await button('取消').click()
  await oldGroup.click()
  await page.getByRole('menuitem', { name: '从侧栏移除这个账号' }).click()
  await button('移除分组').click()
  await page.getByRole('searchbox', { name: '搜索会话' }).fill('')
  await title('保留的会话').waitFor()
  assert(!await oldGroup.count(), 'Hidden account still appears after clearing the search')
  await selectProject('fixture/1')
  await title('另一个账号').waitFor()
  assert(!await oldGroup.count(), 'The account reappeared in another project')
  assert(await countCalls('pty_kill') === 0 && await countCalls('delete_session') === 0, 'Removing the group destroyed data')
  await page.reload()
  await title('保留的会话').waitFor()
  assert(!await oldGroup.count(), 'The account reappeared after reloading')
  const close = page.getByRole('group', { name: '窗口控制' }).getByRole('button', { name: '关闭', exact: true })
  await close.click()
  const review = page.getByRole('dialog', { name: '退出 Agent Dock？' })
  await review.getByText('另一个项目的终端').waitFor()
  await review.getByText('Claude 登录窗口').waitFor()
  await review.getByRole('button', { name: '取消' }).click()
  await review.waitFor({ state: 'hidden' })
  assert(await countCalls('pty_kill') === 0, 'Cancelling exit stopped a window')

  await button('已移除的账号分组').click()
  await button('恢复并查看').click()
  await title('旧号的分析').waitFor()
  await title('旧号的报告').waitFor()
  await selectProject('fixture/1')
  await title('旧号的另一个项目').waitFor()

  await close.click()
  await review.getByRole('button', { name: '关闭全部窗口并退出' }).click()
  const failed = page.getByRole('dialog', { name: '退出尚未完成' })
  await failed.getByText('关闭失败').waitFor()
  assert(await countCalls('finish_app_exit') === 0, 'Exit attempted despite a live window')
  await failed.getByRole('button', { name: '重试关闭' }).click()
  await page.waitForFunction(() => window.sidebarSmokeCalls.some(([cmd]) => cmd === 'finish_app_exit'))
  const killed = await page.evaluate(() => window.sidebarSmokeCalls.filter(([cmd]) => cmd === 'pty_kill').map(([, id]) => id))
  assert(killed.join(',') === 'win1,login-test,login-test', 'Retried windows that were already closed')
  assert(!errors.length, errors.join('\n'))
  return '通过项目选择与新增、跨项目账号移除与恢复、退出取消和失败重试'
}
