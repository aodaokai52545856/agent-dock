<p align="center">
  <img src="src-tauri/icons/128x128.png" width="96" height="96" alt="Agent Dock">
</p>

<h1 align="center">Agent Dock</h1>

<p align="center">
  <strong>本机 AI 特工的统一驾驶舱</strong>
</p>

<p align="center">
  无边框深色桌面端 · 一窗接管 OpenCode / Grok / Kimi / Claude / Pi / OMP / Antigravity / DeepSeek<br>
  编排把 <b>Cursor 开发</b> 与 <b>Codex 审查</b> 串成过闸流水线
</p>

<p align="center">
  <a href="https://github.com/aodaokai52545856/agent-dock/releases/tag/v0.1.35"><img src="https://img.shields.io/badge/⬇%20Download-v0.1.35-0A0A0A?style=for-the-badge&logo=github&logoColor=white" alt="Download v0.1.35"></a>
  &nbsp;
  <a href="#快速开始"><img src="https://img.shields.io/badge/Quick_Start-启动-1a1a1a?style=for-the-badge" alt="Quick Start"></a>
</p>

<p align="center">
  <img src="https://img.shields.io/badge/version-0.1.35-111111?style=flat-square" alt="version">
  <img src="https://img.shields.io/badge/platform-Windows%20%7C%20macOS%20%7C%20Linux-0d0d0d?style=flat-square" alt="platform">
  <img src="https://img.shields.io/badge/stack-Tauri%202%20·%20Vue%203%20·%20Rust-141414?style=flat-square" alt="stack">
  <img src="https://img.shields.io/badge/license-Apache%202.0-3d9a6a?style=flat-square" alt="license">
</p>

<p align="center">
  <a href="#下载">下载</a>
  ·
  <a href="#v0136-新能力">新能力</a>
  ·
  <a href="#能力">能力</a>
  ·
  <a href="#两种模式">模式</a>
  ·
  <a href="#快速开始">启动</a>
  ·
  <a href="#打包">打包</a>
  ·
  <a href="#开发">开发</a>
</p>

<br>

<p align="center">
  <img width="92%" alt="Agent Dock · 控制台" src="https://github.com/user-attachments/assets/1380fac6-b7d7-41b8-97e1-3379e781547b" />
</p>
<p align="center">
  <sub>控制台 · 项目工作区 · 内嵌终端 · 用量与文档栏</sub>
</p>

<p align="center">
  <img width="92%" alt="Agent Dock · 编排" src="https://github.com/user-attachments/assets/f89b0c59-6351-43d1-b84c-9265ff1c0da3" />
</p>
<p align="center">
  <sub>编排 · 流程图 · 开发–审查闸 · 通道桥接</sub>
</p>

<br>

## 为什么需要 Dock

本机已经有 `opencode`、`grok`、`kimi`、`claude`、Pi、DeepSeek、Cursor、Codex，但它们散落在各自终端和窗口里：会话难找、代理不一致、开发和审查抢同一条 thread。

**Agent Dock** 把它们收进一个 frameless 深色窗口。客户只装安装包即可运行，不必装 Rust。

---

<a id="v0136-新能力"></a>

## v0.1.36 新能力

- Markdown 与 HTML 文档预览支持安全加载同目录及项目内的本地图片（相对路径与 `file://` 引用）。
- 优化 Windows、macOS、Linux 三端桌面应用图标，按尺寸分别做抗锯齿圆角与深色表面内描边处理。

---

<a id="v0135-新能力"></a>

## v0.1.35 新能力

- 新增会话输入历史：可在各 CLI / OMP 会话中按 `Alt+↑`（macOS 为 `⌥+↑`）或右键菜单「会话输入历史」快速搜索、回填当前会话发过的历史指令。
- 修复终端 `mouseup` 在右键粘贴或未变化选区点击时静默覆写系统剪贴板的问题，仅在左键产生新选区时自动复制。

---

<a id="v0134-新能力"></a>

## v0.1.34 新能力

- PostTool 可以从本机 Apifox 和 Postman 导入接口集合，保留请求的目录层级和空文件夹，也支持 Postman Native Git 工作区。
- 阅读 HTML 文档时，可以用工具栏或快捷键缩放，点击百分比即可恢复到 100%。
- Windows、macOS 和 Linux 桌面包均换用新版 Agent Dock 图标。

---

<a id="v0133-新能力"></a>

## v0.1.33 新能力

- 可以在 Agent Dock 中删除 Antigravity 会话。新建会话后，侧栏会自动切到对应工具。
- 版本中心采用新布局，浅色主题改用纸墨配色，暗色主题也统一了各面板的颜色。
- 文本转换新增「转换并复制」。切换弹窗内容时，窗口尺寸保持稳定。

---

<a id="v0132-新能力"></a>

## v0.1.32 新能力

- PostTool 可以分批导入 Apifox 和 Postman 的发送历史，支持一并导入请求正文。所有批次读取成功后才会保存。
- 在「历史 → 存储设置」中可以更换历史目录，已有项目的历史会一起迁移。
- HTML 文档预览支持切换阅读视图和源码、全屏阅读，也可以一键用浏览器打开。

---

<a id="v0131-新能力"></a>

## v0.1.31 新能力

- PostTool 支持按项目管理集合、环境、草稿和发送历史。升级后原有数据保留在「默认项目」。
- 在 PostTool 的「历史 → 导入历史」中，可以选择本机 Apifox 或 Postman 的发送记录，导入后重新编辑、发送或存入集合。
- 侧栏可快速切换项目。退出 Agent Dock 时，如果还有打开的终端，可以先核对窗口列表，再确认关闭。

---

<a id="v0130-新能力"></a>

## v0.1.30 新能力

- Antigravity 会话的文档栏支持按轮次查看总结，并预览会话中引用的 Markdown 和 HTML 文档。
- 世界时钟支持按时区名称或缩写搜索和收藏，例如输入 PST 或 PDT 即可找到太平洋时间。显示的时间会随夏令时自动调整。
- 状态栏的终端列表按项目显示工具、账号和当前会话，方便在多个终端之间切换。

---

<a id="v0129-新能力"></a>

## v0.1.29 新能力

- 版本管理可以查询 Antigravity CLI 的官方最新版，升级后核对本机版本，检测失败时显示原因。
- 改进 OMP 和 Antigravity 的终端滚动恢复。切回窗口时，正在阅读的历史和选中的文字会保留在原处，原先停在底部的窗口继续跟随输出。

---

<a id="v0128-新能力"></a>

## v0.1.28 新能力

- 修复同时打开多个 Antigravity 会话时点开不同标题却显示相同内容的问题。Dock 按终端报告的会话 ID 切换和恢复对话。
- 关闭终端后会保留已识别的账号归属。历史索引有遗漏时，Dock 会从仍在本机的会话文件和项目记录中补查。
- 在侧栏右键会话即可复制原生会话 ID，也可以把 ID 粘贴到搜索框定位历史记录。

---

<a id="v0127-新能力"></a>

## v0.1.27 新能力

- Antigravity 终端在切回窗口、控制台或会话后恢复滚动位置。正在看最新输出时继续跟随，翻看历史时回到原位置。
- 侧栏隐藏会话分组标题时，仍会显示该组的会话。

---

<a id="v0126-新能力"></a>

## v0.1.26 新能力

- 修复 Antigravity 终端的快捷键和右键粘贴。中文与多行文本保留换行，粘贴后可继续编辑。
- 支持复制或拖入本机文件。普通文件插入路径，截图和媒体由 Antigravity CLI 处理。

---

<a id="v0125-新能力"></a>

## v0.1.25 新能力

- 标题栏新增「外部工具」菜单。CC Switch 和 Antigravity Tools 各有「打开」与「下载安装」入口。
- Antigravity 账号弹窗默认选中并标记当前 CLI 账号，按模型组展示配额。套餐和配额周期使用中文。

---

<a id="v0124-新能力"></a>

## v0.1.24 新能力

- Antigravity CLI 支持在项目内启动、恢复历史会话，以及在版本面板检测和升级。工具入口使用 Google 官方图标。
- 账号管理读取本机 Antigravity Tools 的账号和配额，支持切换新终端使用的 CLI 账号。终端顶部和侧栏显示已识别的会话账号。
- 用量页支持按日期和模型查看 Antigravity 请求与 Token 明细，并合并 CC Switch 已导入的记录。

---

<a id="v0123-新能力"></a>

## v0.1.23 新能力

- 新增 PostTool API 工作台：本地协议引擎、加密存储、脚本运行与请求管理；支持复制给 AI、集合右键菜单和可调宽侧栏。
- 编排增强：人工节点真正暂停、闸门解析结论；节点契约、任务产物与每步追溯；`.agentDock` 文件命令与经验记忆闭环。
- 编排第 4 / 5 期：会话隔离、出口路由、脚本节点、profile 与预检；节点分标签页、画布出口和流程设置。
- OMP：对话 / 代码高亮 / 工具调用展示；滚到底并恢复输出跟随；等待只计静默时间，不再中断工作中的 agent。
- 桥接与运行时：修复 Codex App Server 管道堵塞与审查链路；限制终端输出积压并回收已关闭会话。
- Windows 同步 WebView 位置，修正原生下拉框定位；窗口改绑会话、OMP 新建会话与脚本节点执行。

---
<a id="v0122-新能力"></a>

## v0.1.22 新能力

- 修复 OMP 原生终端停止跟随输出、底部内容截断和切回窗口跳到会话开头的问题，保留输入草稿及主动停留的历史位置。
- 恢复右侧可拖动滚动条；同一批输出最多恢复一次，修复无极滚轮连续触底时反复重绘闪屏。
- 优化文档阅读窗口，提供可收起目录、当前章节高亮、紧凑排版切换和小窗口布局，完善空态与加载失败反馈。
- 改善 Markdown 表格与代码字段排版，保留数值列对齐；Mermaid 图表支持缩放、适应、展开、横向布局和源码查看。
- 补充终端滚动、后台恢复、连续触底及文档阅读器的自动化回归。

---
<a id="v0121-新能力"></a>

## v0.1.21 新能力

- 新增独立 OMP（oh-my-pi）工具，支持原生终端和封装聊天两种启动方式；接入 profiles、登录、模型切换、工具审批、消息队列、子代理和会话树。
- OMP 会话接入引用、文档、用量统计与自动编排，按 profile 和当前会话分支读取历史。
- 版本中心支持 OMP 检测、安装、升级与卸载；存在活动会话时先准备更新，再恢复已保存会话。
- 修复原生终端大量输出与尺寸变化的同步问题，长回答停稳后自动恢复底部视口，查看历史时延后处理。
- 文档栏只收录最终回答交付的现存 Markdown，清理读取记录、临时文件和未完成回答带来的误收录。
- 文字转换浮钮支持拖动，面板随按钮位置和窗口大小调整。

详见 [OMP 使用与验证](docs/omp-integration.md)。

---
<a id="v0119-新能力"></a>

## v0.1.19 新能力

- 重做「版本与更新」弹窗：客户端与命令行分区，版本紧凑列表展示；安装路径、环境检查和日志按需展开。
- 安装、升级和卸载由应用后台任务队列托管，关闭面板不再清空或中断；重开面板、重载界面可恢复任务进度。
- 升级期间关闭主窗口会最小化并继续执行；顶栏显示后台任务进度和待安装状态，完成后给出结果提示。
- 批量升级逐项执行，单项失败后继续后续任务；保留任务日志，支持失败重试。
- 客户端更新先后台下载并显示真实字节进度，完成后由用户确认安装；拦截不完整下载，支持重新下载。

---

<a id="v0118-新能力"></a>

## v0.1.18 新能力

- Claude 会话按账号分组并缩进展示，去掉标题里的重复账号前缀；按真实对话时间稳定排序，打开旧会话不会无故置顶。
- 重排 Claude 账号管理窗口，统一使用 Claude 图标；顶栏「系统」改为「账号管理」，移除该菜单中的设置入口。
- 使用量页参考 CC Switch 调整筛选、指标、趋势图、年度热力图和请求日志，补充缓存明细与请求详情。
- 文档栏默认加宽至 420px，可拖宽到 720px；识别会话正文、链接和工具调用中提到的 Markdown，提示缺失文件。
- 每轮总结按会话独立保存，支持回看现存历史记录；阅读窗口支持全屏、自动目录、Markdown 原文、表格和流程图。

---

<a id="v0117-新能力"></a>

## v0.1.17 新能力

- 跨账号续接不再把继承回合的 token 记进使用量日志，同步到 CC Switch 也不会重复写入。

---

<a id="v0116-新能力"></a>

## v0.1.16 新能力

- 顶栏增加「使用量」页签，统计全 agent 与 Claude 副号 token，不请求官方额度。
- 可把副号用量同步到 CC Switch：应用合并进 Claude，供应商按账号分开；重复同步不会双计。
- 修复使用量页在桌面玻璃窗下背景穿透。

---

<a id="v0115-新能力"></a>

## v0.1.15 新能力

- 汇总 Claude 凭证清除、系统身份修复和跨账号续接功能。
- 优化侧栏筛选、搜索空态、会话菜单、状态栏和窄窗口布局。
- 设置分区展示，保留未保存草稿；项目表单支持粘贴路径、字段校验和键盘提交。
- 统一弹窗焦点与快捷键处理，避免弹窗操作影响后台编排画布。
- 补充深浅主题、短窗口、字号及账号管理的界面回归。

详见 [UI 检查与体验优化](docs/ui-review-2026-10-25.md) 和 [Claude 多账号使用说明](docs/claude-multi-account.md)。

---

<a id="v0113-新能力"></a>

## v0.1.13 新能力

- Claude 账号管理新增「清除登录凭证」，关闭所选账号的终端并退出登录，保留会话历史。
- 系统账号身份错配时可在线核验并修复缓存，保留项目和 MCP 等配置。
- Claude 历史会话可右键选择「用其他账号继续…」，复制为新会话后使用目标账号打开。

详见 [Claude 多账号使用说明](docs/claude-multi-account.md)。

---
<a id="v0112-新能力"></a>

## v0.1.12 新能力

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Claude 多账号独立运行</h3>
      <p>每个账号使用独立目录保存登录、配置与历史。可编辑账号代理，为新会话选择默认账号，已有终端继续运行。</p>
    </td>
    <td width="50%" valign="top">
      <h3>真实身份校验</h3>
      <p>系统登录核对官方身份，发现缓存与凭证错配时停止启动。旧快照通过重新授权迁移，历史会话自动使用所属账号恢复。</p>
    </td>
  </tr>
</table>

账号管理入口：<b>系统 → Claude 账号</b>。旧账号首次使用点击「迁移并登录」。详见 [多账号使用说明](docs/claude-multi-account.md)。核心机制参考 [multi-claude](https://github.com/jakoes-wu/multi-claude)，许可见 [第三方说明](THIRD_PARTY_NOTICES.md)。

---

<a id="v0111-新能力"></a>

## v0.1.11 新能力

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>字符集下拉</h3>
      <p>全部转换一次做完简繁和洗符号。下拉可选台湾繁体、香港繁体、标准繁体。</p>
    </td>
    <td width="50%" valign="top">
      <h3>发送到当前聊天</h3>
      <p>复制改成纸飞机，把结果写入当前终端并发送。结果框仍可全选复制。</p>
    </td>
  </tr>
</table>

---

<a id="v0110-新能力"></a>

## v0.1.10 新能力

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>台湾繁体字形</h3>
      <p>简繁转换按 OpenCC s2tw 字符级：里面→裡面、为→為。不用台湾词组，软件仍是軟件。</p>
    </td>
    <td width="50%" valign="top">
      <h3>港式异体也会洗</h3>
      <p>已经是繁体的港式字形（裏爲啓）会再收成台湾字形（裡為啟）。</p>
    </td>
  </tr>
</table>

---

<a id="v019-新能力"></a>

## v0.1.9 新能力

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>简繁与符号清洗</h3>
      <p>右下角浮动按钮：简体转繁体字形，中文/全角标点改成英文半角。对不上的符号和 emoji 直接丢掉。</p>
    </td>
    <td width="50%" valign="top">
      <h3>结果可改再复制</h3>
      <p>转繁体、洗符号可分开点，也可一次全做。结果在面板里改完再复制。</p>
    </td>
  </tr>
</table>

---

<a id="v018-新能力"></a>

## v0.1.8 新能力

<table>
  <tr>
    <td width="50%" valign="top">
      <h3>Claude 多账号</h3>
      <p>系统菜单可保存、登录新号并切换 Claude Code Pro。切号只换身份，会话历史共用。</p>
    </td>
    <td width="50%" valign="top">
      <h3>切号关终端</h3>
      <p>切换后关掉已打开的 Claude 终端，避免新旧号混在同一窗口。</p>
    </td>
  </tr>
</table>

---

<a id="能力"></a>

## 能力

<table>
  <tr>
    <td width="33%" valign="top">
      <h3>一窗接管</h3>
      <p>挂上项目目录，按 CLI 扫描磁盘 session。点开即在内嵌 xterm 续聊（Windows ConPTY · macOS / Linux PTY）。</p>
    </td>
    <td width="33%" valign="top">
      <h3>按项目代理</h3>
      <p>只写入该终端的 <code>HTTP_PROXY</code> / <code>HTTPS_PROXY</code>。不动系统环境变量，项目之间互不干扰。</p>
    </td>
    <td width="33%" valign="top">
      <h3>开发 · 审查过闸</h3>
      <p>Cursor SDK 写完一块，Codex <code>review/start</code> 以 <b>detached</b> 审查。未通过不能进下一片。</p>
    </td>
  </tr>
  <tr>
    <td width="33%" valign="top">
      <h3>用量与密钥</h3>
      <p>Grok 额度 / token 花费、DeepSeek 余额一目了然。密钥在 Dock 内托管，明文不进仓库。</p>
    </td>
    <td width="33%" valign="top">
      <h3>意见桥接</h3>
      <p>流程图节点可绑 Grok 窗口。边可选自动或手动桥接，把审查意见交给下一角色。</p>
    </td>
    <td width="33%" valign="top">
      <h3>外观可控</h3>
      <p>浅色 / 深色 / 跟随系统。强调色、字体、对比度、侧栏半透明、窗口透明度与毛玻璃。</p>
    </td>
  </tr>
</table>

---

<a id="下载"></a>

## 下载

> **v0.1.35** · 跨平台安装包 · 无需本机 Rust

| 文件 | 平台 | 说明 | 大小约 |
| :---: | :---: | --- | ---: |
| [**AgentDock-0.1.35-Setup.exe**](https://github.com/aodaokai52545856/agent-dock/releases/download/v0.1.35/AgentDock-0.1.35-Setup.exe) | Windows x64 | NSIS 安装包（推荐） | 9.4 MB |
| [**AgentDock-0.1.35.exe**](https://github.com/aodaokai52545856/agent-dock/releases/download/v0.1.35/AgentDock-0.1.35.exe) | Windows x64 | 便携版 | 32.7 MB |
| [**AgentDock-0.1.35.dmg**](https://github.com/aodaokai52545856/agent-dock/releases/download/v0.1.35/AgentDock-0.1.35.dmg) | macOS Apple Silicon | 磁盘映像 | 15.3 MB |
| [**AgentDock-0.1.35.app.tar.gz**](https://github.com/aodaokai52545856/agent-dock/releases/download/v0.1.35/AgentDock-0.1.35.app.tar.gz) | macOS Apple Silicon | 应用压缩包 | 14.0 MB |
| [**AgentDock-0.1.35.AppImage**](https://github.com/aodaokai52545856/agent-dock/releases/download/v0.1.35/AgentDock-0.1.35.AppImage) | Linux x64 | 免安装可执行 | 87.9 MB |
| [**AgentDock-0.1.35.deb**](https://github.com/aodaokai52545856/agent-dock/releases/download/v0.1.35/AgentDock-0.1.35.deb) | Linux x64 | Debian / Ubuntu 安装包 | 14.4 MB |

<p align="center">
  <a href="https://github.com/aodaokai52545856/agent-dock/releases/tag/v0.1.35"><b>→ 打开 Releases · v0.1.35</b></a>
</p>

**运行前提**

| | |
| --- | --- |
| **Windows** | Win10 / 11 + [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/)（多数机器已自带） |
| **macOS / Linux** | 系统 WebView / WebKitGTK 等运行时 |
| **CLI** | `opencode` / `grok` / `kimi` / `claude` 等自行安装并登录；Dock **不代登录** |
| **编排** | 自动开发需 Cursor API Key；Codex 审查需本机已登录 Codex |

> **macOS 提示** · CI 产物暂未通过 Apple 公证。若提示「已损坏」，终端执行 `xattr -cr ~/Downloads/AgentDock-0.1.35.dmg`，或对 app **右键 → 打开**。

---

## 两种模式

标题栏一键切换。默认 **控制台**；切到编排 **不会关掉** 已打开的终端。

### 控制台

左侧挂项目，按 OpenCode / Grok / Kimi / Claude Code / Pi / OMP / Antigravity / DeepSeek 扫描会话，点开即在内嵌终端续聊（DeepSeek 走 Web 嵌入）。

| 能力 | 说明 |
| --- | --- |
| **文档栏** | Grok / Kimi 写出的 plan / spec / doc，可预览 Markdown（含 Mermaid），可引用对话片段 |
| **城市时钟** | 顶部栏按城市看当地时间；搜索、大洲 / 国家分类；自选城市本机持久化 |
| **Grok 多账号** | 切换账号会关掉旧 Grok 终端，避免混用身份 |
| **Claude 多账号** | 独立目录登录、账号代理、多个账号同时运行；历史会话使用原账号恢复 |
| **Antigravity CLI** | 选择项目后，通过「新建会话」打开 `agy`。Dock 自动探测常见安装位置，也支持在设置中指定路径。首次启动可在内嵌终端按提示登录，会话管理可用 `/resume`。[Google 安装指南](https://antigravity.google/docs/getting-started?tab=cli) |
| **Antigravity 多账号** | 「账号管理 → Antigravity 账号」直接显示本机 Antigravity Tools 的账号、模型额度和重置时间。关闭 Dock 内的 `agy` 终端后，可调用 Tools 切换 CLI 账号。新增账号和刷新额度可在 Tools 中操作。[Antigravity Tools 下载](https://github.com/lbjlaq/Antigravity-Manager/releases/latest) |
| **用量与花费** | 状态栏读取 Grok 额度与 token；DeepSeek 显示剩余人民币 |
| **Antigravity 用量** | 「用量」可按日期和模型查看 Antigravity 数据。本地会话记录和 CC Switch 导入的同一请求按请求 ID 去重。 |
| **CLI 版本** | 探测、升级、卸载本机工具 |
| **外部工具** | 打开或下载安装 CC Switch 和 Antigravity Tools |
| **DeepSeek 密钥** | 在 Dock 管理 `.credentials.yaml`，明文不进仓库 |
| **外观** | 浅色 / 深色 / 跟随系统；强调色、字体、对比度、侧栏半透明、窗口透明度与毛玻璃 |

### 编排

同一套项目，主画布没有终端。左上项目、左下已保存流程；右栏在 **编排** 画图，在 **运行** 预览并人工干预。

- 默认一对一：**开发者 → 审查者**（通过则结束，未通过回到开发者）
- 角色库预置开发者 / 审查者 / 项目经理，也可自建
- 节点绑通道：Codex 应用程序、Grok 窗口、Cursor SDK、人工
- 边可选自动或手动桥接
- 内置模板：**开发-审查闸** · **Codex → Grok**
- 同一工作区同一时刻只应有一个写者

---

## 环境要求

| 平台 | 开发 | 客户运行 | WebView |
| --- | --- | --- | --- |
| **Windows** | Rust + Node.js · 终端默认 PowerShell | 安装包即可 | WebView2 |
| **macOS 10.15+** | Rust + Node.js · `$SHELL` / zsh | 安装包即可 | 系统 WKWebView |
| **Linux** | Rust + Node.js · `$SHELL` / bash | 安装包即可 | WebKitGTK 4.1 |

从 Finder / 开始菜单 / 应用菜单打开时，Dock 会补上 Homebrew、nvm、`~/.local/bin`、`~/.kimi-code/bin` 等常见 PATH。

---

<a id="快速开始"></a>

## 启动

```bash
git clone https://github.com/aodaokai52545856/agent-dock.git
cd agent-dock
npm install
npm run icon:gen
npm run tauri:dev
```

开发热更新固定走 `http://localhost:1421`。浏览器预览只有壳子（mock 数据），完整能力在桌面端。

---

<a id="打包"></a>

## 打包

**必须在对应系统上打包**，不能从 Windows 打出 `.dmg` / `.AppImage`。产物把界面打进二进制，不再监听开发端口，落到 `release/`。

版本号读 `package.json` 的 `version`。例如 `0.1.36` 会打出 `AgentDock-0.1.36-Setup.exe` 等文件名。

```bash
npm run pack          # 当前系统
npm run pack:win      # .exe + -Setup.exe
npm run pack:mac      # .app + .dmg
npm run pack:linux    # .AppImage + .deb
```

推送 `v*` 标签会触发 [`release`](.github/workflows/release.yml)，在 Windows、macOS 和 Ubuntu 上完成打包并将产物附到对应的 GitHub Release。也可从分支手动运行该工作流获取构建产物。

---

## 代理

创建或编辑项目时可勾选「使用代理」，默认 `http://127.0.0.1:7890`。只注入该项目打开的控制台终端，不改系统环境变量。

---

## 编排模式

本机 Codex 需已登录。Dock 自己拉 `codex app-server`：

- `thread/list` 按项目目录列 session 当审查上下文，**不** `thread/resume`
- `review/start` 使用 `delivery: "detached"`，避免抢桌面 writer
- Grok 窗口可走 `ptyWrite` 桥接；手动边默认不回车，自动边回车并轮询新回合
- 内置「开发-审查闸」「Codex → Grok」模板

```bash
npm run test:bridge
npm run test:flow
npm run spike:app-server -- "/path/to/project"
```

---

<a id="开发"></a>

## 开发

```text
agent-dock/
├── src/                 Vue 3 界面（控制台 + 编排）
├── src-tauri/           Rust：PTY、CLI、Codex 桥、Cursor、DeepSeek Web
├── scripts/             图标、打包、spike
└── .github/workflows/   跨平台 release
```

```bash
npm run test:fit && npm run test:layout && npm run test:bridge
npm run test:flow && npm run test:usage && npm run test:appearance
npm run test:cite && npm run test:ccswitch && npm run test:dsh
npm run test:live && npm run test:pack
```

**技术栈** · Tauri 2 · Vue 3 · Vite · Rust（`portable-pty`）· xterm.js

---

## 许可证

[Apache License 2.0](LICENSE)

## OMP（oh-my-pi）

OMP 以独立工具接入，保留原有 Pi。支持原生终端与封装聊天两种方式，接入图片、工具审批、模型切换、消息队列、子代理、会话树、引用、文档、用量和自动编排。

在“版本与更新”中检测、安装或升级 OMP；已有 Bun、Homebrew 和官方独立安装会按来源更新。活动会话存在时先准备更新，确认应用后关闭并恢复已保存的会话。配置与凭证继续由 OMP profiles 管理。

详见 [OMP 使用与验证](docs/omp-integration.md)。
