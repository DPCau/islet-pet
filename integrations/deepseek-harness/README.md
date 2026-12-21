# Islet Pet · DeepSeek Harness 桥接插件

**简体中文** · [English](README.en.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md)

[返回首页](../../README.md)

这是一个可选的 **Host-only** DeepSeek Harness 插件：把 DeepSeek Harness 的提问和逐次工具权限请求显示在 Islet Pet 里，再由 DeepSeek Harness 使用你在 Islet Pet 中填写的回答或做出的决定。

不安装这个插件时，Islet Pet 仍可独立运行；DeepSeek Harness 也继续使用自己的界面和规则。

## 安装与启用

需要 DeepSeek Harness `^0.3.0-rc.3`，以及支持交互协议的本版本 Islet Pet。Islet Pet 必须正在运行。

在 Islet Pet 仓库根目录执行（把 `<profile>` 换成你实际使用的 DeepSeek Harness profile 名称）：

```sh
dsh plugin --profile <profile> add ./integrations/deepseek-harness
```

这会由 DeepSeek Harness 的插件管理把本目录链接到该 profile，并把它记入该 profile 的 bundle 列表。Islet Pet **不会**替你执行安装、修改 DeepSeek Harness 配置或管理 profile；它只在设置页只读检测是否出现了 `dsh-islet-pet-bridge`。

随后重载或重启 DeepSeek Harness，并在它的插件页确认 **Islet Pet · DeepSeek Harness 桥接** 已启用。更新插件后也要重载或重启。卸载：

```sh
dsh plugin --profile <profile> remove dsh-islet-pet-bridge
```

如果是通过插件索引安装的版本，以 DeepSeek Harness 插件页显示的安装与卸载操作为准。本仓库不发布 npm 包，也不包含自动安装器。

## 使用行为

### 提问

插件只接管 DeepSeek Harness 中等待用户作答的普通阻塞式提问。带有 `wait`、`timeout`（或调用方的 `timeoutMs` 定时参数）或 `intent` 的请求会原样交回 DeepSeek Harness，例如计划和审核类交互不由本插件代答。

Islet Pet 会按原题顺序显示问题、选项、单选/多选和自定义文本；每个问题都必须明确选择或“跳过此题”，空答案不会被当作跳过。插件校验返回的 id、选项标签、单选/多选约束和自定义文本后才交给 DeepSeek Harness。格式不匹配的回答会被标记为未送达，并使该工具调用失败，不会用编造的答案或其他答案代替。

### 权限

插件只支持两类决定：

- **允许一次**：只对本次请求生效，不写入任何“始终允许”规则；
- **拒绝**。

Islet Pet 收到并确认你的选择后，插件才向 DeepSeek Harness 返回 `allowed-once` 或 `rejected`。DeepSeek Harness 是否实际执行工具、以及执行结果，以它自己的记录为准；Islet Pet 中的“已确认”不等于工具已执行。

### 失败与中止

- Islet Pet 未运行、运行时文件缺失或令牌无效、请求在到达 Islet Pet 前被明确拒绝，或请求超出支持范围时，插件调用 `next()`，把决定交回 DeepSeek Harness 自己的 answerer/界面。
- 一旦 Islet Pet 接受了某个请求，插件就不再调用 `next()`。随后应用失联、回答校验失败、请求过期或投递失败时，权限请求返回 `unavailable`，提问抛出错误；不会编造答案、自动允许或自动跳过。
- 请求在等待期间被取消、所属 agent 被销毁，或插件被卸载时，插件会尽力取消 Islet Pet 中的对应记录。权限请求返回 `cancelled`，提问抛出取消错误；即使应用里已经出现过“允许一次”，只要请求已经中止，也不会再返回允许。
- 应用在收到“允许一次/拒绝”后、确认送达前，若请求被中止，插件会取消该记录；已确认后无法撤回，但插件仍返回 `cancelled`，不返回允许。

如果创建请求的响应丢失，插件会用同一个生成 id `GET /v1/interactions/<id>` 查询应用是否已经接受；确认接受就继续等待，不重复询问。反之，如果请求其实已在应用中创建，但查询也因失联无法确认，插件会交回宿主的其余 answerer；这可能造成第二次提示，这是无法从客户端消除的竞态。**只要查询确认应用已接受，就一定不会回退。**

## 状态观测与隐私

插件只监听当前 DeepSeek Harness profile 中正在运行的消息总线和会话事件，不读取会话文件，不发送历史记录。通过认证的 `127.0.0.1` 本地入口发送：

- 会话开始/结束；
- 会话开始时的工作目录（`cwd`，用于在灵动岛显示任务位置）；
- 收到真人提交的提示（不包含提示文本）；
- 开始处理、开始/结束工具调用（只含经长度限制的工具名；**不包含工具参数和工具结果**）；
- 轮次完成、失败或中止（不包含模型输出或原始错误文本）；
- 正在等待用户回答的提问内容与逐次权限请求（工具名和可选的显示理由；**不包含工具参数**）。

Islet Pet 在内存中保存新交互记录，默认 30 分钟过期，过期或被清理后无法再作答；记录不写入日志，也不进入 git。提问内容会让 Islet Pet 知道你在 DeepSeek Harness 中被询问什么，请只在你信任的本机环境中使用。

状态事件是尽力通知：Islet Pet 未运行时直接丢弃，不重试、不补发历史；内存队列最多保留 64 条，超出时丢弃最旧的状态事件。提问与权限请求不走这条队列。

## 限制

- 插件是 Host-only bundle，只作用于安装它的 DeepSeek Harness profile；不与其他宿主共享回答，也不会把结果发到其他宿主。
- 依赖 DeepSeek Harness `^0.3.0-rc.3` 的 `session/event`、`agent/created`、`agent/disposed`、`approval/request`、`user-questions/request` 接口。升级 DeepSeek Harness 后需要重新验证；不兼容时请求会交回宿主，但旧接口变化可能使提问/权限桥接失效。
- 仅适用于本机 Islet Pet 的交互入口。Islet Pet 不在运行时无法在别处作答，也无法事后补答。
- 不采集完整会话、模型输出、工具参数、工具结果或用量；因此 Islet Pet 不显示这些内容，也不会提供历史会话回放。
- 已在隔离的临时 DeepSeek Harness home 中验证 `dsh plugin --profile <name> add ./integrations/deepseek-harness` 安装，以及 `--dump-config` 能组合出插件行；没有在运行中的真实 DeepSeek Harness 会话里验收插件启用、提问或授权回传。自动化行为测试使用一个实现相同本地 HTTP 协议的模拟应用。请在正式依赖前自行在隔离 profile 中做一次真实提问和授权验证。

## 开发与测试

无需安装第三方依赖，Node.js 22 或更新版本即可：

```sh
node --test integrations/deepseek-harness/tests/*.test.mjs
```

测试覆盖请求/回答的精确映射、提问和权限的降级与中止、响应丢失后的查询、确认失败、事件映射与内容脱敏、队列上限，以及 Cordis 入口的监听与清理。测试只使用临时目录和随机端口的回环模拟服务，不读取或修改真实 `~/.dsh`、`~/.islet-pet`。

主要文件：

- `index.js`：Cordis 入口，监听宿主事件并把生命周期清理交给 `ctx.effect`；
- `bridge.js`：本地 HTTP 客户端、有界事件队列和桥接逻辑；
- `cordis.patch.yml`、`package.json`、`locale/`、`icon.svg`：bundle 清单、文案与图标。
