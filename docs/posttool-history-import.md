# PostTool 项目、分组与发送历史导入

## 使用入口

1. 在 PostTool 左侧选择或新建目标项目。升级前的请求、集合、草稿、环境和历史都在「默认项目」。
2. 要迁移接口目录，打开「集合 → 导入本机集合」，选 Apifox 或 Postman，点「读取目录」。选择来源项目或集合后可看到本机读到的文件夹数和 HTTP 请求数。点「导入集合」，左侧会打开新集合。点击文件夹可逐层展开，查看该目录下的请求。空文件夹也会保留。每次导入都会在当前项目里新建一份集合。
3. 要迁移发送记录，打开「历史 → 导入历史」，选择客户端后点「读取历史」。来源项目或工作区旁的数字是本次读到的记录数。需要正文时勾选「同时导入请求正文」后点击「导入」。记录按发送时间保存，可编辑、重发或另存到指定文件夹。

两个入口都可从左下角「导入」打开。默认自动查找本机桌面库，也可以点「选择来源目录…」。Postman Native Git 工作区可选择仓库根目录、`postman/collections` 或其中一个集合。只保存在云端的接口可通过「选择本地文件」导入 Postman Collection 或 Apifox 导出的 OpenAPI 文件。「粘贴文本」支持 cURL、JSON 和 YAML。[Postman Native Git](https://learning.postman.com/docs/use/native-git/setup/) · [Apifox 导出数据](https://docs.apifox.com/export-data)

## 历史存在哪里

默认目录是 Dock 可执行文件旁的 `agent_dock/posttool/history/`。例如 Dock 在 `D:\Dock\`，历史就在 `D:\Dock\agent_dock\posttool\history\`。PostTool 自己发送的请求和从其他客户端导入的历史都保存在这里，界面按项目分别显示。

在 PostTool 左侧打开「历史 → 存储设置」，可看到实际目录。也可以从主窗口的「设置 → 终端与工具 → PostTool → 存储设置」打开同一项设置。点「选择目录…」后再点「保存目录」，已有项目的历史会随之迁移。要切回程序旁边，点「恢复默认目录」后保存。导入弹窗里的「选择来源目录…」用于指定 Apifox 或 Postman 的数据位置。

## 三种工作台如何组织数据

| 对象 | Apifox | Postman | PostTool |
| --- | --- | --- | --- |
| 项目范围 | 团队下创建项目，项目可以包含模块 | Workspace 下可建多个 Collection | 可创建和切换本地项目，分别存放集合、环境、草稿和历史 |
| 分组 | 接口目录可多级嵌套，接口关联所属目录 | Collection 的 item 树包含 Folder 和 Request | 项目 → 集合 → 多级文件夹 → 请求 |
| 已保存请求 | 桌面库保存接口和所属目录，OpenAPI 导出可携带目录扩展 | 桌面集合和 Native Git 工作区保存目录，Collection v2/v2.1 JSON 也保留嵌套结构 | 「导入本机集合」可直接读取目录。「选择本地文件」也能还原 Postman 集合或 Apifox OpenAPI 中的目录 |
| 发送历史 | 个人调试快照，可另存为接口或用例 | 个人历史按工作区查看，已登录的历史可以跨设备同步 | 从「导入历史」读取当前可用的 HTTP 发送记录，保留每次发送的时间 |

Apifox 官方说明了项目、模块、目录以及个人历史的保存方式。桌面端个人历史最多 500 条，单次请求与响应总计超过 2 MB 时可能没有快照。[项目](https://docs.apifox.com/create-api-project) · [目录格式](https://docs.apifox.com/x-apifox-folder/) · [请求历史](https://docs.apifox.com/request-history)

Postman 官方将集合导出用于迁移已保存的请求和环境。History 中可重新打开一次发送，历史响应是否可用取决于发送时的保存设置。[集合和目录](https://learning.postman.com/docs/use/use-collections/manage-collections/) · [History](https://learning.postman.com/docs/getting-started/basics/navigating-postman/) · [导出范围](https://learning.postman.com/docs/getting-started/importing-and-exporting/exporting-data/)

## 桌面存储与适配范围

| 来源 | 已适配的数据位置 | 对应字段和用途 |
| --- | --- | --- |
| Apifox | Windows 默认 `%APPDATA%/apifox/IndexedDB/file__0.indexeddb.leveldb`，大记录使用相邻的 `.indexeddb.blob` | `AppDatabase.RequestHistory` 保存个人发送快照。`projectId` 对应来源项目，`runningAt` 是发送时间，`result.request` 和 `result.response` 提供实际请求与响应摘要。`data-storage-project.json` 可补项目名称 |
| Apifox 接口目录 | `AppDatabase.HttpFolders` 和 `ApiDetail` | 读取所选项目的 HTTP 定义，通过 `parentId` 和 `folderId` 还原目录。保留接口名称、方法、参数和缓存中的正文示例。相对路径使用集合变量 `{{base_url}}`，发送前需填写服务地址 |
| Postman 接口目录 | 桌面 `file__0.indexeddb.leveldb` 缓存的 `postman-app`，以及旧版 `postman` 数据库 | 通过集合和上级文件夹 ID 关联请求。旧版使用 `folders_order`、`order` 和 `collection_requests` 还原。支持主目录和用户分区 |
| Postman Native Git | 工作区的 `postman/collections` | 从子目录、`.resources/definition.yaml` 和 `*.request.yaml` 读取集合、空文件夹和 HTTP 请求。独立的示例及脚本资源留在来源工作区。[Postman 集合格式](https://learning.postman.com/docs/use/use-collections/collections-schemas) |
| Postman | Windows 默认 `%APPDATA%/Postman/IndexedDB/file__0.indexeddb.leveldb`，以及 `Partitions/*/IndexedDB/` 下同名库 | 读取 `postman-app.history`，按 `workspace` 归组，通过 `workspace` 表补名称。若有 `history_responses`，按历史 ID 关联响应码和耗时 |
| Postman 历史 JSON | 可选择包含 `history` 数组的本地历史备份，或包含 `requests` 和 `responses` 数组的历史导出 | 使用历史 ID、发送时间、请求方法、URL 等字段。普通 Collection JSON 走集合导入入口 |
| PostTool | 发送历史保存于所设历史目录的 `posttool-history.sqlite3`。旧版历史从 `posttool/posttool.db` 和 `posttool/projects/<UUID>/posttool.db` 自动迁移 | 历史按项目保存，详情加密，请求名、方法、用于搜索的地址和发送时间可用于列表索引。集合、草稿和环境继续使用项目数据库 |

客户端内部表结构随版本可能变化。桌面读取器以只读方式复制来源文件，由本机 Chrome、Edge 或 Chromium 在临时副本中查询 IndexedDB。遇到源库正在写入时，程序会提示退出来源客户端后重试。可导入的范围是当前桌面库或所选历史备份中的记录。

导入可恢复请求方法、URL、查询参数、请求头、发送时间，以及来源提供的响应码和耗时。正文可选，支持常见文本、JSON 和表单字段。鉴权头、Cookie 和常见密钥参数会遮盖，重发前可在当前项目中补齐。历史响应正文和上传附件不随记录迁移。

重复导入以来源、来源项目和历史 ID 识别同一次发送。两次发送相同的 URL 会保留两条。后续勾选正文可补全先前省略的正文。迁入的历史保留到手动删除或清空当前项目历史。

## 验证

Apifox 使用本机真实个人历史，勾选正文后向临时 PostTool 项目导入 500 条，其中 292 条带正文，复导新增 0 条。另用 20,001 条合成记录验证了跨批次导入，并逐字节核对合计超过 38 MiB 的请求正文。Postman 在真实 Chromium IndexedDB 中验证了多分区和响应摘要，也使用超过 16 MiB 的历史 JSON 验证了 10,001 条记录的读取。中途读取失败会撤销本次导入。
