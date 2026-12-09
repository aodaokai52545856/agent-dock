// Run with playwright-cli -s=posttool run-code against Vite port 1426.
// UI uses an in-memory Tauri command adapter. Rust transport has separate socket tests.
async (page) => {
  const errors = [];
  page.on("pageerror", (e) => errors.push(e.message));
  await page.emulateMedia({ reducedMotion: "reduce" });
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.route("**/posttool-smoke", (route) =>
    route.fulfill({
      contentType: "text/html",
      body: '<!doctype html><html><head><meta charset="utf-8"></head><body><div id="app" style="height:100vh"></div></body></html>',
    }),
  );
  await page.goto("http://127.0.0.1:1426/posttool-smoke");
  await page.evaluate(async () => {
    const defaultDocuments = new Map(),
      projects = [{ id: "default", name: "默认项目" }],
      projectDocuments = new Map([["default", defaultDocuments]]),
      responses = new Map(),
      cancelled = new Set(),
      calls = [],
      requests = [],
      copies = [];
    localStorage.removeItem("posttool.sidebarWidth.v1");
    localStorage.removeItem("posttool.activeProject.v1");
    window.__posttoolSmoke = { documents: defaultDocuments, projectDocuments, responses, calls, requests, copies, collectionCopies: [] };
    const defaultDirectory = "D:\\Dock\\agent_dock\\posttool\\history";
    let historyDirectory = null;
    const location = () => ({ directory: historyDirectory ?? defaultDirectory, defaultDirectory, custom: historyDirectory !== null });
    window.__TAURI_INTERNALS__ = {
      invoke: async (command, args = {}) => {
        calls.push(command);
        if (command === "plugin:dialog|open") return args.options.directory ? "D:\\Archives\\API" : window.__posttoolSmoke.fileChoice ?? null;
        if (command === "posttool_history_location") return location();
        if (command === "posttool_history_set_location") {
          if (window.__posttoolSmoke.failLocation) throw Error("测试目录不可写");
          historyDirectory = args.path;
          return location();
        }
        if (command === "posttool_file_read") return "curl https://example.test/from-file";
        if (command === "posttool_project_list") return structuredClone(projects);
        if (command === "posttool_project_create") {
          const project = { id: crypto.randomUUID(), name: args.name };
          projects.push(project);
          projectDocuments.set(project.id, new Map());
          return project;
        }
        const documents = projectDocuments.get(args.projectId ?? "default");
        if (!documents) throw Error("Unknown project");
        if (command === "posttool_local_collections") {
          const source = { id: "c", source: "origin/database", name: "本机接口", folders: 3, requests: 1, warnings: [] };
          if (!args.selected) return [source];
          if (args.selected.id !== source.id || args.selected.source !== source.source) throw Error("Wrong source collection");
          return [{ ...source, definition: { info: { name: source.name }, item: [
            { name: "角色", item: [{ name: "部署", item: [{ name: "部署接口", request: { method: "POST", url: "https://example.test/deploy" } }] }] },
            { name: "空目录", item: [] },
          ] } }];
        }
        if (command === "posttool_history_preview") {
          if (args.provider === "apifox") throw Error("未找到 Apifox 测试库");
          return { groups: [{id: "source", name: "测试工作区", count: 1}], skipped: 0 };
        }
        if (command === "posttool_history_import") {
          if (args.group !== "source" || args.provider !== "postman" || !args.includeBody || !args.projectId)
            throw Error("Source or target selection lost");
          const id = "imported-send";
          const duplicate = documents.has(id);
          documents.set(id, { id, kind: "history", parent: "", name: "从历史打开", method: "POST",
            url: "https://import.example.test/api", updated: 1700000000000, payload: {
              source: "Postman", status: 202, elapsedMs: 42, request: { id, name: "从历史打开",
                method: "POST", url: "https://import.example.test/api", bodyMode: "json", body: '{"id":1}' }
            } });
          return { imported: Number(!duplicate), enriched: 0, duplicates: Number(duplicate), skipped: 0 };
        }
        if (command === "posttool_copy_collection") {
          window.__posttoolSmoke.collectionCopies.push(JSON.parse(JSON.stringify(args)));
          const parents = new Set([args.id]);
          let previous = 0;
          while (previous !== parents.size) {
            previous = parents.size;
            for (const doc of documents.values()) if (doc.kind === "folder" && parents.has(doc.parent)) parents.add(doc.id);
          }
          const count = [...documents.values()].filter((d) => d.kind === "request" && parents.has(d.parent)).length;
          return { directory: "D:\\aidock\\tmp\\posttool-collection", count,
            clipboardText: "请读取 D:\\aidock\\tmp\\posttool-collection\\README.md", clipboardError: null };
        }
        if (command === "posttool_copy_requests") {
          copies.push(JSON.parse(JSON.stringify(args.items)));
          await new Promise((resolve) => setTimeout(resolve, 150));
          if (window.__posttoolSmoke.failCopy) throw Error("模拟磁盘写入失败");
          return {
            directory: "C:\\Agent Dock\\tmp\\posttool-smoke",
            count: args.items.length,
            clipboardText: "请读取 C:\\Agent Dock\\tmp\\posttool-smoke\\README.md",
            clipboardError: window.__posttoolSmoke.clipboardFailure ? "模拟剪贴板占用" : null,
          };
        }
        if (command === "posttool_document_list") {
          const items = [...documents.values()].filter(
            (d) =>
              d.kind === args.kind &&
              (args.parent == null || d.parent === args.parent) &&
              (!args.search || d.name.includes(args.search)),
          );
          return {
            items: items
              .slice(args.page * 100, args.page * 100 + 100)
              .map((d) => ({ ...d, payload: null })),
            total: items.length,
          };
        }
        if (command === "posttool_document_get") {
          if (!documents.has(args.id)) throw Error("文档不存在");
          if (args.kind && args.kind !== documents.get(args.id).kind) throw Error("错误的文档类型");
          return JSON.parse(JSON.stringify(documents.get(args.id).payload));
        }
        if (command === "posttool_document_put") {
          documents.set(
            args.document.id,
            JSON.parse(JSON.stringify(args.document)),
          );
          return;
        }
        if (command === "posttool_document_import") {
          for (const doc of args.documents) documents.set(doc.id, structuredClone(doc));
          return;
        }
        if (command === "posttool_document_delete") {
          documents.delete(args.id);
          return;
        }
        if (command === "posttool_request") {
          const spec = args.spec;
          requests.push(JSON.parse(JSON.stringify(spec)));
          const creatingUser =
            spec.method === "POST" && spec.url.includes("/v1/users");
          const body = JSON.stringify(
            creatingUser
              ? {
                  id: "usr_2481",
                  ...JSON.parse(spec.body),
                  created_at: "2026-11-05T10:30:00Z",
                }
              : {
                  ok: true,
                  method: spec.method,
                  url: spec.url,
                  headers: spec.headers,
                  body: spec.body,
                },
          );
          const bytes = new TextEncoder().encode(body);
          const meta = {
            id: spec.id,
            state: "receiving",
            status: creatingUser ? 201 : 200,
            statusText: creatingUser ? "Created" : "OK",
            headers: [
              { key: "content-type", value: "application/json", enabled: true },
            ],
            url: spec.url,
            bytes: bytes.length,
            elapsedMs: 12,
            firstByteMs: 3,
            error: null,
            contentType: "application/json",
          };
          responses.set(spec.id, { meta, bytes });
          await new Promise((resolve) =>
            setTimeout(resolve, spec.url.includes("/slow") ? 1000 : 100),
          );
          if (cancelled.has(spec.id)) {
            meta.state = "cancelled";
            meta.error = "请求已取消";
          } else meta.state = "done";
          return { ...meta };
        }
        if (command === "posttool_cancel") {
          cancelled.add(args.id);
          return;
        }
        if (command === "posttool_response_slice") {
          const r = responses.get(args.id);
          if (!r) throw Error("响应不存在");
          const data = [...r.bytes.slice(args.offset, args.offset + 65536)];
          return {
            meta: { ...r.meta },
            offset: args.offset,
            nextOffset: args.offset + data.length,
            data,
          };
        }
        if (command === "posttool_release") {
          if (args.id) responses.delete(args.id);
          else responses.clear();
          return;
        }
        if (command === "posttool_history_clear") {
          for (const [id, d] of documents)
            if (d.kind === "history") documents.delete(id);
          return;
        }
        throw Error("unhandled mock command " + command);
      },
    };
    const { mount } = await import("/scripts/posttool-ui-entry.ts");
    window.__posttoolApp = mount();
  });
  const projectSelector = page.getByLabel("当前项目", { exact: true });
  await page.getByLabel("请求名称", { exact: true }).fill("默认项目草稿");
  await page.getByRole("button", { name: "新建项目", exact: true }).click();
  await page.getByLabel("名称", { exact: true }).fill("接口调试");
  await page.getByRole("dialog", { name: "新建项目" }).getByRole("button", { name: "保存", exact: true }).click();
  await page.waitForFunction(() => document.querySelector('[aria-label="当前项目"]').selectedOptions[0].text === "接口调试");
  await page.getByRole("button", { name: "新建集合", exact: true }).click();
  await page.getByLabel("名称", { exact: true }).fill("新项目分组");
  await page.getByRole("dialog", { name: "新建集合" }).getByRole("button", { name: "保存", exact: true }).click();
  await page.locator(".pt-collections .pt-add-row").click();
  await page.getByLabel("名称", { exact: true }).fill("子目录");
  await page.getByRole("dialog", { name: "新建文件夹" }).getByRole("button", { name: "保存", exact: true }).click();
  await page.locator(".pt-collections").getByRole("button", { name: "子目录", exact: true }).click();
  await page.locator(".pt-side-actions").getByRole("button", { name: "新建请求", exact: true }).click();
  if (await page.getByLabel("所属集合").locator("option:checked").textContent().then((t) => t.trim()) !== "新项目分组 / 子目录")
    throw Error("New request did not use the selected nested folder");
  await page.getByLabel("请求名称", { exact: true }).fill("新项目草稿");
  await projectSelector.selectOption("default");
  await page.getByRole("tab", { name: "草稿", exact: true }).click();
  const entries = page.locator(".pt-entry-list");
  await entries.getByText("默认项目草稿", { exact: true }).waitFor();
  if (await entries.getByText("新项目草稿", { exact: true }).count()) throw Error("Drafts crossed projects");
  await entries.getByText("默认项目草稿", { exact: true }).click();
  await page.getByLabel("请求名称", { exact: true }).fill("继续编辑原草稿");
  await projectSelector.selectOption({ label: "接口调试" });
  await page.waitForFunction(() => localStorage.getItem("posttool.activeProject.v1") === document.querySelector('[aria-label="当前项目"]').value && document.querySelector('[aria-label="当前项目"]').value !== "default");
  const drafts = await page.evaluate(() => [...window.__posttoolSmoke.documents.values()].filter((d) => d.kind === "draft").map((d) => d.name));
  if (drafts.length !== 1 || drafts[0] !== "继续编辑原草稿") throw Error("Restoring a draft duplicated or discarded it");
  await page.evaluate(async () => {
    window.__posttoolApp.unmount();
    window.__posttoolApp = (await import("/scripts/posttool-ui-entry.ts")).mount();
  });
  await projectSelector.waitFor();
  if (await projectSelector.locator("option:checked").textContent() !== "接口调试") throw Error("Selected project did not survive restart");
  await page.getByRole("tab", { name: "草稿", exact: true }).click();
  await entries.getByText("新项目草稿", { exact: true }).waitFor();
  await projectSelector.selectOption("default");
  await page.waitForFunction(() => localStorage.getItem("posttool.activeProject.v1") === "default");
  const sidebarDivider = page.getByRole("separator", { name: "调整 postTool 左侧栏宽度" });
  const originalSidebar = await page.locator(".pt-sidebar").evaluate((el) => el.clientWidth);
  const grip = await sidebarDivider.boundingBox();
  await page.mouse.move(grip.x + 2, grip.y + 200);
  await page.mouse.down();
  await page.mouse.move(grip.x + 82, grip.y + 200, { steps: 8 });
  await page.mouse.up();
  const expandedSidebar = await page.locator(".pt-sidebar").evaluate((el) => el.clientWidth);
  if (expandedSidebar < originalSidebar + 60) throw Error("Sidebar pointer resize failed");
  await sidebarDivider.focus();
  await sidebarDivider.press("ArrowRight");
  const savedWidth = await page.locator(".pt-sidebar").evaluate((el) => el.clientWidth);
  if (savedWidth < expandedSidebar + 10) throw Error("Sidebar keyboard resize failed");
  if (Number(await page.evaluate(() => localStorage.getItem("posttool.sidebarWidth.v1"))) !== savedWidth)
    throw Error("Sidebar width was not persisted");
  await page.evaluate(async () => {
    window.__posttoolApp.unmount();
    const { mount } = await import("/scripts/posttool-ui-entry.ts");
    window.__posttoolApp = mount();
  });
  await sidebarDivider.waitFor();
  if (await page.locator(".pt-sidebar").evaluate((el) => el.clientWidth) !== savedWidth)
    throw Error("Sidebar width was not restored after remount");
  await sidebarDivider.dblclick();
  await page
    .getByLabel("请求 URL", { exact: true })
    .fill("http://localhost:9876/echo?q=hello&q=world");
  await page.getByLabel("请求名称", { exact: true }).fill("Echo test");
  await page.getByRole("button", { name: "发送", exact: false }).click();
  await page.getByText("200 OK", { exact: true }).waitFor();
  const response = page.locator(".pt-response-body");
  await response.filter({ hasText: "hello" }).waitFor();
  await page.getByRole("button", { name: "保存 Ctrl S" }).click();
  await page
    .locator(".pt-entry-list")
    .getByRole("button", { name: "GET Echo test" })
    .waitFor();
  const singleCopy = page.locator(".pt-request-heading").getByRole("button", { name: "复制给 AI", exact: true });
  await singleCopy.click();
  await page.getByText(/已复制 1 条请求的资料说明/).waitFor();
  const initialCopy = await page.evaluate(() => window.__posttoolSmoke.copies[0][0]);
  if (!initialCopy.responseId || initialCopy.request.name !== "Echo test" || !initialCopy.resolved.url.includes("q=hello&q=world"))
    throw Error("Single copy lost request details or response association");
  const methodPicker = page.getByRole("combobox", {
    name: "HTTP 方法",
    exact: true,
  });
  if ((await methodPicker.locator("option").count()) !== 8)
    throw Error("HTTP method choices are missing");
  for (const method of [
    "POST",
    "PUT",
    "PATCH",
    "DELETE",
    "HEAD",
    "OPTIONS",
    "GET",
  ]) {
    await methodPicker.selectOption(method);
    if (["POST", "PUT", "PATCH"].includes(method)) {
      if (
        (await page.getByLabel("正文类型", { exact: true }).inputValue()) !==
        "json"
      )
        throw Error("Write method did not expose JSON body");
      await page
        .getByLabel("请求正文", { exact: true })
        .fill('{"name":"method test"}');
    }
    const count = await page.evaluate(
      () => window.__posttoolSmoke.requests.length,
    );
    await page.getByRole("button", { name: "发送", exact: true }).click();
    await page.waitForFunction(
      ({ count, method }) => {
        const requests = window.__posttoolSmoke.requests;
        const last = requests.at(-1);
        return (
          requests.length > count &&
          last.method === method &&
          window.__posttoolSmoke.responses.get(last.id)?.meta.state === "done"
        );
      },
      { count, method },
    );
  }
  await methodPicker.selectOption("POST");
  await page.getByLabel("正文类型", { exact: true }).selectOption("multipart");
  await page.getByRole("button", { name: "添加一项", exact: true }).click();
  await page.getByLabel("参数名 1", { exact: true }).fill("name");
  await page.getByLabel("值 1", { exact: true }).fill("retained");
  await methodPicker.selectOption("PUT");
  if (
    (await page.getByLabel("正文类型", { exact: true }).inputValue()) !==
      "multipart" ||
    (await page.getByLabel("值 1", { exact: true }).inputValue()) !== "retained"
  )
    throw Error("Changing method discarded an existing body");
  await page.getByLabel("正文类型", { exact: true }).selectOption("json");
  await methodPicker.selectOption("CUSTOM");
  if (
    !(await page
      .getByRole("button", { name: "发送", exact: true })
      .isDisabled())
  )
    throw Error("Empty custom method can be sent");
  await page.getByLabel("自定义 HTTP 方法", { exact: true }).fill("propfind");
  await page.getByLabel("请求 URL", { exact: true }).focus();
  await page.getByRole("button", { name: "发送", exact: true }).click();
  await page.waitForFunction(
    () =>
      window.__posttoolSmoke.requests.at(-1).method === "PROPFIND" &&
      window.__posttoolSmoke.responses.get(
        window.__posttoolSmoke.requests.at(-1).id,
      )?.meta.state === "done",
  );
  await methodPicker.selectOption("GET");
  await page.getByRole("button", { name: "Scripts", exact: true }).click();
  await page
    .getByLabel("前置脚本", { exact: true })
    .fill(
      "pm.request.headers.upsert({key:'X-Script',value:'worked'}); pm.variables.set('check','yes');",
    );
  await page
    .getByLabel("后置脚本", { exact: true })
    .fill(
      "pm.test('status is 200',()=>pm.response.to.have.status(200)); pm.test('script header',()=>pm.expect(pm.response.json().headers.find(h=>h.key==='X-Script').value).to.equal('worked')); console.log('sandbox finished');",
    );
  await page.getByRole("button", { name: "发送", exact: false }).click();
  await page.locator(".pt-response-error").waitFor({ state: "hidden" });
  await page.getByRole("button", { name: "Test Results", exact: true }).click();
  await page.getByText("✓ status is 200").waitFor();
  await page.getByText("✓ script header").waitFor();
  await page.getByRole("button", { name: "Console", exact: true }).click();
  await page.getByText("sandbox finished", { exact: true }).waitFor();
  const divider = page.getByRole("separator", { name: "调整请求与响应区高度" });
  const oldHeight = await page
    .locator(".pt-editor-pane")
    .evaluate((el) => el.clientHeight);
  await divider.focus();
  await divider.press("ArrowDown");
  const newHeight = await page
    .locator(".pt-editor-pane")
    .evaluate((el) => el.clientHeight);
  if (newHeight <= oldHeight) throw Error("Keyboard panel resizing failed");
  await page.getByRole("button", { name: "Runner", exact: true }).click();
  await page.getByLabel("迭代次数", { exact: true }).fill("3");
  await page.getByRole("button", { name: "开始运行", exact: true }).click();
  await page.getByText(/已执行 3\/3/).waitFor();
  await page.getByRole("button", { name: "开始运行", exact: true }).waitFor();
  await page
    .getByRole("dialog")
    .getByRole("button", { name: "关闭", exact: true })
    .click();
  const cdp = await page.context().newCDPSession(page);
  await cdp.send("HeapProfiler.collectGarbage");
  await cdp.send("Performance.enable");
  const beforeDOM = await cdp.send("Memory.getDOMCounters");
  const beforeMetrics = await cdp.send("Performance.getMetrics");
  const beforeHeap = beforeMetrics.metrics.find(
    (m) => m.name === "JSHeapUsedSize",
  ).value;
  await page.evaluate(async () => {
    for (let i = 0; i < 200; i++) {
      window.__posttoolActive.value = false;
      await new Promise((r) => setTimeout(r, 0));
      window.__posttoolActive.value = true;
      await new Promise((r) => setTimeout(r, 0));
    }
  });
  await cdp.send("HeapProfiler.collectGarbage");
  const afterDOM = await cdp.send("Memory.getDOMCounters");
  const afterMetrics = await cdp.send("Performance.getMetrics");
  const heapDelta =
    afterMetrics.metrics.find((m) => m.name === "JSHeapUsedSize").value -
    beforeHeap;
  if (afterDOM.jsEventListeners - beforeDOM.jsEventListeners > 10)
    throw Error("Event listener growth after 200 page transitions");
  if (afterDOM.nodes - beforeDOM.nodes > 100)
    throw Error("DOM node growth after 200 page transitions");
  if (heapDelta > 8 * 1024 * 1024)
    throw Error("Heap growth exceeded 8 MiB after 200 page transitions");
  await cdp.detach();
  await page.evaluate(() => {
    window.__posttoolActive.value = false;
  });
  if ((await page.locator(".pt-urlbar").count()) !== 0)
    throw Error("Hidden postTool retained its editor DOM");
  await page.evaluate(() => {
    window.__posttoolActive.value = true;
  });
  await page.getByLabel("请求 URL", { exact: true }).waitFor();
  await page.getByRole("button", { name: "Body", exact: true }).last().click();
  await page.getByRole("button", { name: "Scripts", exact: true }).click();
  await page.getByLabel("前置脚本", { exact: true }).fill("");
  await page.getByLabel("后置脚本", { exact: true }).fill("");
  await methodPicker.selectOption("POST");
  await page.getByLabel("请求名称", { exact: true }).fill("创建用户");
  await page
    .getByLabel("请求 URL", { exact: true })
    .fill("https://api.example.com/v1/users");
  await page
    .getByLabel("请求正文", { exact: true })
    .fill(
      '{\n  "name": "Lin",\n  "email": "lin@example.com",\n  "role": "developer"\n}',
    );
  await page.getByRole("button", { name: "发送", exact: true }).click();
  await page.getByText("201 Created", { exact: true }).waitFor();
  await page.getByRole("button", { name: "保存 Ctrl S" }).click();
  // Copy is a local handoff operation; it must never send the selected requests.
  await page.evaluate(() => {
    const documents = window.__posttoolSmoke.documents;
    const saved = [...documents.values()].find((d) => d.kind === "request");
    const second = JSON.parse(JSON.stringify(saved));
    second.id = crypto.randomUUID();
    second.name = "第二个请求";
    second.payload.id = second.id;
    second.payload.name = second.name;
    documents.set(second.id, second);
  });
  await page.getByRole("tab", { name: "历史", exact: true }).click();
  await page.getByRole("tab", { name: "集合", exact: true }).click();
  await page.getByRole("checkbox", { name: "选择请求 第二个请求", exact: true }).waitFor();
  const batchCopy = page.locator(".pt-copy-toolbar").getByRole("button", { name: "复制给 AI", exact: true });
  if (await batchCopy.isEnabled()) throw Error("Empty selection allowed batch copy");
  await page.getByRole("checkbox", { name: "选择请求 创建用户", exact: true }).check();
  if (!(await page.getByRole("checkbox", { name: "全选当前页请求" }).evaluate((el) => el.indeterminate)))
    throw Error("Partial selection did not set indeterminate state");
  await page.getByRole("checkbox", { name: "全选当前页请求" }).check();
  const sentBeforeCopy = await page.evaluate(() => window.__posttoolSmoke.requests.length);
  await batchCopy.click();
  await page.getByText(/已复制 2 条请求的资料说明/).waitFor();
  const batchResult = await page.evaluate(() => ({
    copy: window.__posttoolSmoke.copies.at(-1),
    sent: window.__posttoolSmoke.requests.length,
  }));
  if (batchResult.copy.length !== 2 || batchResult.sent !== sentBeforeCopy)
    throw Error("Batch copy selected wrong requests or made a network request");
  if (!batchResult.copy.find((i) => i.request.name === "创建用户")?.responseId)
    throw Error("Batch copy lost the current response");
  if (batchResult.copy.find((i) => i.request.name === "第二个请求")?.responseId)
    throw Error("Unsent request acquired another request's response");
  await page.getByRole("button", { name: "清除请求选择" }).click();
  await page.evaluate(() => {
    window.__posttoolSmoke.clipboardFailure = true;
    Object.defineProperty(navigator, "clipboard", { configurable: true, value: {
      writeText: async (text) => { window.__posttoolSmoke.clipboardRetryText = text; },
    } });
  });
  await singleCopy.click();
  await page.getByRole("button", { name: "复制说明", exact: true }).click();
  await page.getByText(/说明已复制，可直接粘贴给 AI/).waitFor();
  if (!(await page.evaluate(() => window.__posttoolSmoke.clipboardRetryText)).includes("README.md"))
    throw Error("Clipboard retry did not use the saved bundle instructions");
  await page.evaluate(() => {
    window.__posttoolSmoke.clipboardFailure = false;
    window.__posttoolSmoke.failCopy = true;
  });
  await singleCopy.click();
  await page.getByText(/复制失败.*模拟磁盘写入失败/).waitFor();
  if (await singleCopy.isDisabled()) throw Error("Copy failure left button busy");
  await page.evaluate(() => { window.__posttoolSmoke.failCopy = false; });
  await page.getByRole("button", { name: "关闭提示", exact: true }).click();
  await page.getByRole("button", { name: "新建集合", exact: true }).click();
  await page.getByLabel("名称", { exact: true }).fill("订单接口");
  await page.getByRole("dialog", { name: "新建集合" }).getByRole("button", { name: "保存", exact: true }).click();
  const collectionRow = page.locator(".pt-folder-row").filter({ has: page.getByRole("button", { name: "订单接口", exact: true }) });
  await collectionRow.click({ button: "right" });
  await page.getByRole("menuitem", { name: "复制给 AI", exact: false }).click();
  await page.getByText(/已复制 集合配置（暂无请求）/).waitFor();
  await page.getByLabel("所属集合").selectOption({ label: "订单接口" });
  await page.getByRole("button", { name: "保存 Ctrl S" }).click();
  await page.getByRole("button", { name: "更多操作 订单接口", exact: true }).click();
  await page.getByRole("menuitem", { name: "新建文件夹", exact: true }).click();
  await page.getByLabel("名称", { exact: true }).fill("后台服务");
  await page.getByRole("dialog", { name: "新建文件夹" }).getByRole("button", { name: "保存", exact: true }).click();
  await page.getByRole("button", { name: "后台服务", exact: true }).waitFor();
  await page.evaluate(() => {
    const documents = window.__posttoolSmoke.documents;
    const parent = [...documents.values()].find((d) => d.kind === "folder");
    const saved = [...documents.values()].find((d) => d.kind === "request");
    for (let n = 0; n < 130; n++) {
      const request = JSON.parse(JSON.stringify(saved));
      request.id = crypto.randomUUID();
      request.parent = parent.id;
      request.name = `服务请求 ${n}`;
      Object.assign(request.payload, { id: request.id, parent: parent.id, name: request.name });
      documents.set(request.id, request);
    }
  });
  await page.getByLabel("搜索请求").fill("没有匹配的请求");
  await page.getByText("未找到符合条件的请求", { exact: true }).waitFor();
  const sentBeforeCollectionCopy = await page.evaluate(() => window.__posttoolSmoke.requests.length);
  await collectionRow.click({ button: "right" });
  await page.getByRole("menuitem", { name: "复制给 AI", exact: false }).click();
  await page.getByText(/已复制 131 条请求的资料说明/).waitFor();
  const wholeCollection = await page.evaluate(() => window.__posttoolSmoke.collectionCopies.at(-1));
  if (!wholeCollection.id || !wholeCollection.context.environment || !wholeCollection.openItems.some((i) => i.responseId))
    throw Error("Collection copy lost context or open response snapshots");
  if (await page.evaluate(() => window.__posttoolSmoke.requests.length) !== sentBeforeCollectionCopy)
    throw Error("Collection copy sent network requests");
  await page.getByLabel("搜索请求").fill("");
  await page.getByRole("button", { name: "后台服务", exact: true }).click({ button: "right" });
  await page.getByRole("menuitem", { name: "复制给 AI", exact: false }).click();
  await page.getByText(/已复制 130 条请求的资料说明/).waitFor();
  await page.getByRole("button", { name: "更多操作 订单接口", exact: true }).click();
  await page.keyboard.press("Escape");
  if (await page.getByRole("menu").count()) throw Error("Context menu did not close with Escape");
  await page.getByRole("button", { name: "关闭提示", exact: true }).click();
  await page.screenshot({ path: ".pwtmp/posttool-ui.png", fullPage: true });
  await page.screenshot({
    path: ".pwtmp/posttool-redesign-dark.png",
    fullPage: true,
  });
  for (const [width, height] of [
    [1440, 960],
    [1280, 800],
    [1100, 640],
  ]) {
    await page.setViewportSize({ width, height });
    for (const theme of ["dark", "light"]) {
      await page.evaluate(
        (theme) => (document.documentElement.dataset.theme = theme),
        theme,
      );
      const layout = await page.evaluate(() => {
        const root = document.querySelector(".posttool"),
          url = document.querySelector(".pt-urlbar"),
          send = document.querySelector(".pt-send"),
          input = document.querySelector(".pt-url-input");
        return {
          overflow:
            root.scrollWidth > innerWidth || root.scrollHeight > innerHeight,
          urlHeight: url.getBoundingClientRect().height,
          sendBottom: send.getBoundingClientRect().bottom,
          inputWidth: input.getBoundingClientRect().width,
        };
      });
      if (
        layout.overflow ||
        layout.inputWidth < 240 ||
        layout.urlHeight > 64 ||
        layout.sendBottom > height
      )
        throw Error(
          `Invalid layout at ${width}x${height} ${theme}: ${JSON.stringify(layout)}`,
        );
      if (width === 1280)
        await page.screenshot({
          path: `.pwtmp/posttool-redesign-${theme}-1280.png`,
          fullPage: true,
        });
      if (width === 1100)
        await page.screenshot({
          path: `.pwtmp/posttool-redesign-${theme}-compact.png`,
          fullPage: true,
        });
    }
  }
  await page.setViewportSize({ width: 1440, height: 960 });
  await page.evaluate(() => (document.documentElement.dataset.theme = "dark"));
  const sendsBeforeImport = await page.evaluate(() => window.__posttoolSmoke.requests.length);
  await page.setViewportSize({ width: 1280, height: 800 });
  await page.locator(".pt-side-footer").getByRole("button", {name: "导入", exact: true}).click();
  const sourceDialog = page.getByRole("dialog", {name: "导入 API 数据"});
  const historySource = sourceDialog.getByRole("button", {name: /导入发送历史.*Apifox.*Postman/});
  await historySource.waitFor();
  if (!(await historySource.evaluate(button => button === document.activeElement))) throw Error("History import must be reachable immediately by keyboard");
  for (const theme of ["light", "dark"]) {
    await page.evaluate(value => document.documentElement.dataset.theme = value, theme);
    const styling = await sourceDialog.evaluate(dialog => {
      const button = dialog.querySelector(".pt-source-history");
      const css = getComputedStyle(button);
      const card = button.getBoundingClientRect();
      const project = dialog.querySelector(".pt-import-target strong").getBoundingClientRect();
      return {
        visible: css.borderTopStyle !== "none" && parseFloat(css.borderTopWidth) >= 1 && css.backgroundColor !== "rgba(0, 0, 0, 0)",
        height: card.height,
        projectGap: card.top - project.bottom,
      };
    });
    if (!styling.visible || styling.height < 40) throw Error("History source must look like a button before hover");
    if (styling.projectGap < 8 || styling.projectGap > 16 || styling.height > 80)
      throw Error(`Import picker spacing is out of range: ${JSON.stringify(styling)}`);
    await page.screenshot({path: ".pwtmp/posttool-import-" + theme + ".png"});
  }
  const inheritsTheme = await page.evaluate(() => {
    const root = document.documentElement;
    root.style.setProperty("--ad-text", "#c5a7e2");
    root.style.setProperty("--ad-accent", "#c37fa5");
    const matches = [document.querySelector(".posttool"), document.querySelector(".pt-import-dialog")].every(node =>
      ["--ad-text", "--ad-accent"].every(token =>
        getComputedStyle(node).getPropertyValue(token).trim() === getComputedStyle(root).getPropertyValue(token).trim()));
    root.style.removeProperty("--ad-text");
    root.style.removeProperty("--ad-accent");
    return matches;
  });
  if (!inheritsTheme) throw Error("PostTool or its dialog overrode the main window theme");
  await historySource.click();
  await page.getByRole("dialog", {name: "导入发送历史"}).getByRole("button", {name: "返回导入方式"}).click();
  const fileSource = sourceDialog.getByRole("button", {name: /选择本地文件/});
  await fileSource.click();
  await fileSource.waitFor(); // Cancelled file selection stays in the picker.
  await page.evaluate(() => window.__posttoolSmoke.fileChoice = "D:\\Fixtures\\one.txt");
  await fileSource.click();
  const contentDialog = page.getByRole("dialog", {name: "导入文件或文本"});
  if (await contentDialog.getByLabel("导入内容").inputValue() !== "curl https://example.test/from-file") throw Error("File did not populate the import editor");
  await contentDialog.getByRole("button", {name: "返回导入方式"}).click();
  await sourceDialog.getByRole("button", {name: /粘贴文本/}).click();
  await contentDialog.getByLabel("导入内容").fill("curl https://example.test/pasted");
  await contentDialog.getByLabel("导入内容").press("Control+Enter");
  await contentDialog.getByRole("button", {name: "导入到项目"}).click();
  await contentDialog.waitFor({state: "hidden"});
  await page.waitForFunction(() => document.querySelector('[aria-label="请求 URL"]').value === "https://example.test/pasted");
  await page.getByRole("tab", {name: "历史", exact: true}).click();
  const settingsButton = page.getByRole("group", {name: "历史管理"}).getByRole("button", {name: "存储设置"});
  const storageDialog = page.getByRole("dialog", {name: "历史存储设置"});
  await settingsButton.click();
  const directory = storageDialog.getByLabel("历史存储目录");
  await directory.waitFor();
  if (!(await directory.textContent()).endsWith("agent_dock\\posttool\\history")) throw Error("Default history directory missing");
  await page.screenshot({path: ".pwtmp/posttool-history-storage.png"});
  await storageDialog.getByRole("button", {name: "选择目录…"}).click();
  await page.evaluate(() => window.__posttoolSmoke.failLocation = true);
  await storageDialog.getByRole("button", {name: "保存目录"}).click();
  await storageDialog.getByRole("alert").filter({hasText: "目录不可写"}).waitFor();
  await page.evaluate(() => window.__posttoolSmoke.failLocation = false);
  await storageDialog.getByRole("button", {name: "保存目录"}).click();
  await storageDialog.waitFor({state: "hidden"});
  await page.evaluate(async () => { window.__closeSettingsTest = await (await import("/scripts/posttool-ui-entry.ts")).mountSettingsDrawer(); });
  const globalSettings = page.getByRole("dialog", {name: "设置", exact: true});
  await globalSettings.getByRole("button", {name: "终端与工具"}).click();
  await globalSettings.getByRole("button", {name: "存储设置"}).click();
  await directory.waitFor();
  if (await directory.textContent() !== "D:\\Archives\\API") throw Error("Global and local history settings diverged");
  await storageDialog.getByRole("button", {name: "恢复默认目录"}).click();
  await storageDialog.getByRole("button", {name: "保存目录"}).click();
  await storageDialog.waitFor({state: "hidden"});
  await page.evaluate(() => window.__closeSettingsTest());
  await page.setViewportSize({width: 660, height: 720});
  await page.getByRole("button", {name: "项目导航"}).click();
  await settingsButton.waitFor();
  if (await page.getByLabel("请求 URL", {exact: true}).isVisible()) throw Error("Compact navigation must have the full workspace");
  await page.getByRole("button", {name: "返回请求"}).click();
  await page.getByLabel("请求 URL", {exact: true}).waitFor();
  if (await page.evaluate(() => document.documentElement.scrollWidth > innerWidth)) throw Error("Compact request editor overflow");
  await page.setViewportSize({width: 1280, height: 800});
  await page.getByRole("button", {name: "导入历史", exact: true}).click();
  const historyDialog = page.getByRole("dialog", {name: "导入发送历史"});
  await historyDialog.getByRole("button", {name: "读取历史"}).click();
  await historyDialog.getByText(/未找到 Apifox 测试库/).waitFor();
  await historyDialog.getByLabel("来源客户端").selectOption("postman");
  await historyDialog.getByRole("button", {name: "读取历史"}).click();
  await historyDialog.getByLabel("来源工作区").selectOption("source");
  await historyDialog.getByRole("checkbox").check();
  await historyDialog.getByRole("button", {name: "导入 1 条历史"}).click();
  await page.getByText("已导入 1 条历史。", {exact: true}).waitFor();
  await page.locator(".pt-entry-info").filter({hasText: "从历史打开"}).click();
  await page.getByText(/Postman · .*HTTP 202 · 42 ms/).waitFor();
  if (await page.getByLabel("请求 URL", {exact: true}).inputValue() !== "https://import.example.test/api")
    throw Error("Imported history is not editable");
  if (await page.evaluate(() => window.__posttoolSmoke.requests.length) !== sendsBeforeImport)
    throw Error("Importing or opening history sent a request");
  await page.locator(".pt-side-footer").getByRole("button", {name: "导入", exact: true}).click();
  await sourceDialog.getByRole("button", {name: /导入本机集合/}).click();
  const local = page.getByRole("dialog", {name: "导入本机集合"});
  await local.getByLabel("来源客户端").selectOption("postman");
  await local.getByRole("button", {name: "读取目录"}).click();
  await local.getByRole("option", {name: "本机接口 · 3 个文件夹 · 1 个请求"}).waitFor({state: "attached"});
  await local.getByRole("button", {name: "导入集合"}).click();
  const tree = page.locator(".pt-collections");
  await tree.getByRole("button", {name: "空目录", exact: true}).waitFor();
  await tree.getByRole("button", {name: "角色", exact: true}).click();
  await tree.getByRole("button", {name: "部署", exact: true}).click();
  await page.locator(".pt-entry-info").filter({hasText: "部署接口"}).click();
  if (await page.getByLabel("请求 URL", {exact: true}).inputValue() !== "https://example.test/deploy")
    throw Error("Nested collection request was not editable");
  if (await page.evaluate(() => window.__posttoolSmoke.requests.length) !== sendsBeforeImport)
    throw Error("Collection import sent a request");
  const result = await page.evaluate(() => ({
    commands: window.__posttoolSmoke.calls.length,
    documents: window.__posttoolSmoke.documents.size,
    workers: performance
      .getEntriesByType("resource")
      .filter((r) => r.name.includes("worker")).length,
    overflow: document.documentElement.scrollWidth > innerWidth,
  }));
  if (result.overflow) throw Error("Viewport horizontal overflow");
  if (errors.length) throw Error(errors.join("\n"));
  return {
    ok: true,
    ...result,
    transitions: 200,
    heapDelta,
    listenerDelta: afterDOM.jsEventListeners - beforeDOM.jsEventListeners,
    nodeDelta: afterDOM.nodes - beforeDOM.nodes,
  };
};
