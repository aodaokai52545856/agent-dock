# PostTool 项目、分组与发送历史导入

## 使用入口

1. 在 PostTool 左侧选择或新建目标项目。升级前的请求、集合、草稿、环境和历史都在「默认项目」。
2. 打开「历史 → 导入历史」，选择 Apifox 或 Postman，点击「读取历史」。默认自动寻找本机桌面数据，也可以指定来源目录。
3. 按数量核对来源项目或工作区，选择是否带入请求正文，再点击导入。打开列表中的历史即可编辑请求、重发，或保存到集合里的指定文件夹。

## 三种工作台如何组织数据

| 对象 | Apifox | Postman | PostTool |
| --- | --- | --- | --- |
| 项目范围 | 团队下创建项目，项目可以包含模块 | Workspace 下可建多个 Collection | 可创建和切换本地项目，分别存放集合、环境、草稿和历史 |
| 分组 | 接口目录可多级嵌套，接口关联所属目录 | Collection 的 item 树包含 Folder 和 Request | 项目 → 集合 → 多级文件夹 → 请求 |
| 已保存请求 | OpenAPI 导出可携带目录扩展 | Collection v2/v2.1 JSON 保留嵌套结构 | 从「导入」读取定义并恢复目录。Apifox 的 `x-apifox-folder` 优先，明确为 Apifox 的文件也支持首个标签分组 |
| 发送历史 | 个人调试快照，可另存为接口或用例 | 个人历史按工作区查看，已登录的历史可以跨设备同步 | 从「导入历史」读取当前可用的 HTTP 发送记录，保留每次发送的时间 |

Apifox 官方说明了项目、模块、目录以及个人历史的保存方式。桌面端个人历史最多 500 条，单次请求与响应总计超过 2 MB 时可能没有快照。[项目](https://docs.apifox.com/create-api-project) · [目录格式](https://docs.apifox.com/x-apifox-folder/) · [请求历史](https://docs.apifox.com/request-history)

Postman 官方将集合导出用于迁移已保存的请求和环境。History 中可重新打开一次发送，历史响应是否可用取决于发送时的保存设置。[集合和目录](https://learning.postman.com/docs/use/use-collections/manage-collections/) · [History](https://learning.postman.com/docs/getting-started/basics/navigating-postman/) · [导出范围](https://learning.postman.com/docs/getting-started/importing-and-exporting/exporting-data/)

## 桌面存储与适配范围

| 来源 | 已适配的数据位置 | 对应字段和用途 |
| --- | --- | --- |
| Apifox | Windows 默认 `%APPDATA%/apifox/IndexedDB/file__0.indexeddb.leveldb`，大记录使用相邻的 `.indexeddb.blob` | `AppDatabase.RequestHistory` 保存个人发送快照。`projectId` 对应来源项目，`runningAt` 是发送时间，`result.request` 和 `result.response` 提供实际请求与响应摘要。`data-storage-project.json` 可补项目名称 |
| Apifox 接口目录 | 同一数据库的 `HttpFolders`、`ApiDetail`，以及项目目录树缓存 | 目录通过 `parentId` 形成树，接口通过 `folderId` 归属目录。目录迁移使用项目导出的 OpenAPI 文件，个人历史按来源项目导入 |
| Postman | Windows 默认 `%APPDATA%/Postman/IndexedDB/file__0.indexeddb.leveldb`，以及 `Partitions/*/IndexedDB/` 下同名库 | 读取 `postman-app.history`，按 `workspace` 归组，通过 `workspace` 表补名称。若有 `history_responses`，按历史 ID 关联响应码和耗时 |
| Postman 历史 JSON | 可选择包含 `history` 数组的本地历史备份，或包含 `requests` 和 `responses` 数组的历史导出 | 使用历史 ID、发送时间、请求方法、URL 等字段。普通 Collection JSON 走集合导入入口 |
| PostTool | 原库为 `posttool/posttool.db`，新项目为 `posttool/projects/<UUID>/posttool.db` | 项目各自持有加密密钥。历史详情存入加密载荷。请求名、方法、用于搜索的地址和发送时间可用于列表索引 |

客户端内部表结构随版本可能变化。桌面读取器以只读方式复制来源文件，由本机 Chrome、Edge 或 Chromium 在临时副本中查询 IndexedDB。遇到源库正在写入时，程序会提示退出来源客户端后重试。可导入的范围是当前桌面库或所选历史备份中的记录。

导入可恢复请求方法、URL、查询参数、请求头、发送时间，以及来源提供的响应码和耗时。正文可选，支持常见文本、JSON 和表单字段。鉴权头、Cookie 和常见密钥参数会遮盖，重发前可在当前项目中补齐。历史响应正文和上传附件不随记录迁移。

重复导入以来源、来源项目和历史 ID 识别同一次发送。两次发送相同的 URL 会保留两条。后续勾选正文可补全先前省略的正文。迁入的历史保留到手动删除或清空当前项目历史。

## 验证

Apifox 使用本机真实个人历史，向临时 PostTool 项目导入 500 条，复导新增 0 条，并通过生产读取接口核对了加密保存的详情。Postman 在真实 Chromium IndexedDB 中写入两组工作区的合成样本，验证多分区、重复发送、删除记录、请求正文及响应摘要。另有工作台交互测试覆盖项目切换、导入来源选择和打开历史请求。
