# islet-pet · 开发协作说明

跨平台「灵动岛 + AI 桌宠」桌面应用。核心原则：**兼容但不依赖**任何 AI 宿主——没装宿主也能独立运行；任何宿主缺席都不影响启动。

## 应用行为

- 原生宿主 hook 默认仅观测和提醒，不等待应用内作答，不替宿主做权限决定。用户显式启用的交互 Hook、Codex app-server 代理和 DeepSeek Harness Host-only 插件可以按各宿主能力逐次询问并回传用户明确填写的回答或“允许一次 / 拒绝”决定；不提供“始终允许”，不自动跳过，不编造答案，不回传其他宿主。
- 宿主接入为可选功能；[README](README.md) 列出了适配器和使用限制。

## 硬性约束

1. **不依赖宿主**：应用启动、灵动岛、桌宠、设置页在没有任何宿主时都必须可用；宿主适配器只能作为可选增强。
2. **不破坏宿主配置**：安装器只增删自己带标记的条目；写前备份到 `~/.islet-pet/backups/`，保留他人条目与文件权限；原子写。任何测试/演示**不得**修改真实用户目录（`~/.claude`、`~/.codex`、`~/.workbuddy`、`~/.codebuddy`、`~/.gemini`、`~/.dsh`），必须用临时目录或环境变量覆盖。
3. **本地入口安全**：HTTP 只绑定 `127.0.0.1`；写操作需 Bearer token；token 放在 `~/.islet-pet/runtime/ingress.json`（0600），不写日志、不进 git。
4. **黑板**：开工前读 `.agents/blackboard.md` 末尾至少 10 行；阶段完成只允许**追加一行**：`- [主机名 - Agent名][YYYY-MM-DD HH:MM] 动作/产出/状态`。黑板永不提交。
5. **本地优先**：不要引入云服务、账号体系、遥测或自动更新。
6. **公开文档**：只记录实际功能、操作方法、技术接口与已知限制。竞品比较、内部规划、待定事项与本机记录不得提交，放在 Git 忽略的本地资料目录中。
7. **交互 fail closed**：插件一旦确认应用已接受请求，就不能再回退给其他 answerer；答复无效、应用失联、取消或卸载时不得返回“允许”，只能交回宿主失败处理或取消。提问与权限请求走单独的交互协议，不混入普通状态事件；不发送模型输出、工具参数与工具结果。

## 目录

```
crates/islet-core/            纯 Rust 领域模型：NormalizedEvent、EventKind、会话状态机（无 Tauri 依赖，可单测）
crates/islet-hosts/           宿主检测、配置备份和标记条目管理
crates/islet-hook/            hook 转发程序（stdin JSON → 本地 HTTP）
apps/desktop/                 Tauri 2 应用
  src/                        React 前端（island / pet / settings 三视图，同一入口按 ?view= 切换）
  src-tauri/                  Tauri Rust 后端（命令、窗口、HTTP 入口、适配器）
integrations/deepseek-harness/  可选的 DeepSeek Harness Host-only 桥接插件（Node 22+，无第三方依赖）
docs/                         公开技术文档与发布说明
```

## 约定

- 事件字段 JSON 使用 **camelCase**；`EventKind` 使用点号字符串：`session.started`、`session.ended`、`prompt.submitted`、`activity.started`、`activity.finished`、`permission.requested`、`question.requested`、`progress.updated`、`turn.completed`、`turn.failed`、`turn.cancelled`、`notice`。
- `HostId`：`claude_code`、`codex`、`workbuddy`、`workbuddy_cli`、`antigravity`、`gemini`、`dsh`、`generic`。
- `Surface`：`cli`、`desktop`、`ide`。
- 前端只做视图；会话、设置、宠物列表以 Rust 侧为准。前端使用 Tauri 事件 `islet://snapshot` 接收 `AppSnapshot`，并调用 `get_snapshot` 读取快照。
- 主题：深色半透明玻璃、圆角、系统字体；岛收起 180×40，展开约 400×自适应；桌宠窗口透明无边框。
- 桌面 App 用户界面支持英语、简体中文、繁体中文、日本语，默认跟随系统；繁体采用当地计算机术语。宿主原始消息、协议值及板端固件不随 App 语言改变。代码标识符、注释可用英文。

## 命令

```bash
pnpm install
pnpm --filter @islet-pet/desktop build             # 前端类型检查 + 构建
cargo fmt --all -- --check
cargo test --workspace --locked
node --test integrations/deepseek-harness/tests/*.test.mjs   # 桥接插件（Node 22+，无需安装依赖）
cargo build -p islet-hook
cargo run -p islet-pet-desktop                     # 运行嵌入了 dist 的桌面应用
pnpm --filter @islet-pet/desktop tauri:dev         # 开发模式（需要图形会话）
```

## 当前实现注意

- `pnpm package:macos` 在 macOS 上生成 DMG 和 SHA-256，内含 hook，不依赖 Finder 自动化。已发布版本的兼容性以发布说明为准。
- pnpm 版本见根 `package.json` 的 `packageManager`。直接运行 Rust 二进制前，先重新构建前端以更新内嵌资源。
- 未经用户明确同意，不安装或卸载真实宿主 hook，不重启任何宿主。
- DeepSeek Harness 的 Host-only 插件由用户在 DeepSeek Harness 的插件管理/CLI 中安装、启用或卸载；Islet Pet 只读检测其 profile 清单，不代写配置。真实 DeepSeek Harness 插件安装/重载/会话验收不得在真实用户目录中进行。
- 要隔离测试，可用 `ISLET_PET_HOME` 指定应用数据目录、`ISLET_PET_HOSTS_HOME` 指定临时宿主目录。
