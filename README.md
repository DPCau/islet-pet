# Islet Pet · 岛宠

**简体中文** · [English](README.en.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md)

在 Mac 顶部看 AI 任务进度。需要你选方案或确认权限时，展开灵动岛就能处理。桌宠会跟着会话状态变化，也可以单独使用。

**[下载最新正式版 macOS ARM64 PKG / DMG 与 SHA-256 校验文件](https://github.com/DPCau/islet-pet/releases/latest)** · [全部发布记录](https://github.com/DPCau/islet-pet/releases)

本文说明当前源码中的界面与能力；实际已发布版本以下载页及对应发布说明为准。

仅适用于 Apple 芯片 Mac。应用使用 ad-hoc 签名，PKG 没有 Apple 安装器签名，两者均未公证。请先[核对下载文件](#安装和首次使用)。

<p align="center">
  <img src="docs/assets/island-collapsed.png" alt="收起的灵动岛显示两个来源的待办" width="180">
</p>

| Codex 提问 | Claude Code 请求授权 |
| :---: | :---: |
| <img src="docs/assets/island-expanded.png" width="390" alt="在灵动岛选择回答或输入文字"> | <img src="docs/assets/island-permission.png" width="390" alt="核对工具名和说明后允许一次或拒绝"> |

原生 Hook 默认只提醒。上图的 Codex 提问来自 [app-server 接入](docs/desktop-guide.md#codex-cli-加载检查与-app-server)，Claude Code 的审批需要启用逐次交互。本文图片来自新版界面的无头渲染，使用示例会话与配置。Mac 菜单栏的收起样式会随屏幕和刘海变化。

## 安装和首次使用

**从 v0.2.1 或更新版本升级**时，可以直接在应用的「关于与更新」中下载安装。v0.2.0 或更早版本没有内置更新公钥，请先退出旧版，再通过 PKG 或 DMG 手动安装当前版本。

1. 将 PKG 和校验文件下载到同一目录，在该目录执行（以下以 v0.2.3 为例，请替换为下载版本的实际文件名） `shasum -a 256 -c Islet-Pet-0.2.3-macOS-arm64.pkg.sha256`，确认输出为 `OK`。
2. 双击 PKG，按系统安装器提示完成安装，应用会直接放入「应用程序」，无需拖动 DMG。DMG 仍可作为备用恢复渠道。
3. 若系统拦截，核对文件来源后，在「系统设置 → 隐私与安全性」为刚才打开的文件选择「仍要打开」，按系统提示认证。建议保留整机保护。
4. 双击桌宠打开设置。在侧栏选择「效果预览」，依次点「开始一个任务」「推进到 64%」「向你提问」，无需安装 AI 工具。「重置演示」只清理本地模拟会话。

| 看进度 | 等你回答 |
| :---: | :---: |
| <img src="docs/assets/island-progress.png" width="400" alt="任务进度条与最近动态"> | <img src="docs/assets/pet-nori.png" width="220" alt="等待回答的内置桌宠"> |

## 外观和窗口

在「设置 → 通用 → 语言」选择跟随系统（默认）、English、简体中文、繁體中文或日本語。语言选择会立即同步到桌面 App 的设置、灵动岛与桌宠，重启后保留。跟随系统时使用系统首选语言中受支持的语言，均不支持时使用英语；操作系统首选语言改变后，重新启动 App 即可读取新语言。宿主发送的原文、第三方宠物包以及实体板端界面不随 App 语言改变。

在「设置 → 通用」选择**自动、浅色、深色**。默认跟随系统，切换立即生效。灵动岛保留黑色底，橙色提示待办，蓝色表示任务进度。

![通用设置：语言、外观与应用入口](docs/assets/settings-general.png)

- **灵动岛**支持逐屏开关、悬停预览或点击展开。macOS 版可在「设置 → 灵动岛 → 显示与交互」选择详情收起方式：默认点击其他区域收起（不显示收起按钮），或仅点击收起按钮收起。悬停预览时移开鼠标仍会自动收起，点击详情内即可固定展开。展开与收起连续改变宽高和圆角，忙碌和待办状态渐隐渐显。可以隐藏空闲状态，调整图标、动效和刘海位置。
- **桌宠**内置两种造型，拖动即可跨屏。在「设置 → 桌宠」可控制显示、大小和动效，并分别调整气泡文字和「状态 · 平台」的字号。把兼容的[桌宠包](docs/pet-format.md)放入 `~/.islet-pet/pets/` 即可添加伙伴。

在「设置 → 通用 → 应用入口」可以分别控制 Dock 和菜单栏图标。关闭 Dock 后应用仍会运行，开启菜单栏图标即可从菜单栏左键打开设置。两个入口都关闭时，仍可从灵动岛或桌宠进入设置。菜单栏图标使用单色模板资源，会跟随 macOS 的浅色或深色菜单栏显示。

## 检查更新和代理

打开「设置 → 关于与更新」，应用默认在启动后检查一次，之后每 24 小时检查一次。发现新版本只会提示，不会绕过确认自动安装。点「下载并安装」会验证 updater 签名、显示进度并在安装完成后重启。也可以点「下载 PKG」走系统安装器，或使用「立即检查」手动触发。关闭自动检查后，手动检查仍可用。

默认只接收稳定版。预览版频道会同时检查两个频道，选择其中较新的版本。等待宿主回写、设备传输或下载期间可以取消更新。应用内更新会核对包的来源、内容和版本，macOS 仍可能要求单独确认。

| 更新代理 | 使用方式 |
| --- | --- |
| 跟随系统（默认） | 使用系统的 HTTPS 代理设置和可用的代理环境变量。使用 PAC 脚本或仅配置系统 SOCKS 时，建议改用手动代理。 |
| 手动代理 | 填写 `127.0.0.1:7897`、`http://127.0.0.1:7897` 或 `socks5h://127.0.0.1:7897` 等地址，端口以本机配置为准。支持 HTTP、HTTPS、SOCKS5 和 SOCKS5H，不接受账号密码。点「保存」或「保存并检查更新」。 |
| 关闭代理（直连） | 版本查询和应用内下载绕过应用层代理，直到切换连接方式。 |

代理设置适用于版本查询、清单和应用内更新包下载。「下载 PKG」和「发布记录」使用默认浏览器，遵循浏览器的网络设置。AI 宿主、本机接口和蓝牙连接各自沿用原有设置。

![关于页中的手动代理和版本查询结果](docs/assets/settings-updates.png)

## 接入 AI 宿主（可选）

在「设置 → 接入」点「重新检测」，查看本地鉴权和预检详情。勾选宿主后，在宿主内审核、信任并重载 Hook。想把回答送回宿主时，再选择该来源支持的交互模式。首次使用可发起一次会话，确认页面显示「已收到事件」。无需宿主的脚本可在同一页「通用 HTTP / CLI」复制本地入口、事件地址、令牌、curl 示例或 hook 命令。

![深色外观下的接入检测、逐次交互和 Codex 加载测试](docs/assets/settings-integrations.png)

| 来源 | 可以处理的请求 |
| --- | --- |
| Claude Code | 本地逐次审批、结构化提问 |
| Codex | 原生 Hook 支持逐次审批。由 app-server 代理启动的会话还支持命令审批、文件审批和结构化提问，无法接管已在运行的桌面会话。 |
| WorkBuddy 桌面、WorkBuddy Code CLI / CodeBuddy | 宿主支持对应字段时可审批和作答 |
| Gemini CLI、Antigravity | 工具调用前确认，最终权限仍由宿主判断 |
| DeepSeek Harness | 另行启用 [Host-only 插件](integrations/deepseek-harness/README.md)后可提问和审批 |
| 通用 HTTP / CLI | 通过[本机接口](docs/architecture.md)发送状态、提问或请求权限 |

权限卡只展示工具名和有限说明，请在宿主核对操作后选择「允许一次」或「拒绝」。已接收的请求遇到超时、取消或无效答复时不会自动放行。不同宿主版本的支持范围、配置路径和撤销步骤见[接入指南](docs/desktop-guide.md)。

## ESP32-P4 伴侣

在 Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3 上进入配对，从「设置 → 设备」扫描并连接。按系统提示输入配对码，再核对两端的设备确认码并分别确认。桌面安装包不会刷写板子。

伴侣协议 v3/v4 分开展示八个来源，可按来源筛选待办、检查回写能力、查看异常原因和倒计时。可在板上逐次审批、选择答案，也可带着已有选择转到电脑输入文字。电脑锁屏时隐藏任务内容。旧版 v2 连接保留七来源统计。新版板端固件的主页和蓝牙连接页采用深色湖面布局。

「设置 → 设备连接」提供离线固件更新模拟，包括传输、暂停、续传、校验和确认激活。真实蓝牙刷写尚未开放，板端固件仍需单独构建与刷写。

[固件与配对说明](firmware/esp32-p4-companion/README.md) · [设备协议](docs/device-protocol.md)

## 本机数据与开发

无需账号，无遥测。设置和桌宠包保存在 `~/.islet-pet/`。安装或移除 Hook 前会备份已有配置，只修改本应用的标记条目。本机 HTTP 入口仅监听 `127.0.0.1`，写操作需要运行时令牌。自动和手动检查版本时只读取公开发布信息，不提交会话、回答或令牌。

源码使用 Tauri 2、Rust stable、React、Node.js 22 和 pnpm 10。在 macOS 上安装 Xcode Command Line Tools 后，可在仓库根目录执行以下命令。

```bash
pnpm install --frozen-lockfile
pnpm --filter @islet-pet/desktop build
pnpm --filter @islet-pet/desktop test
cargo test --workspace --locked
node --test integrations/deepseek-harness/tests/*.test.mjs
pnpm package:macos
```

[从源码运行与隔离验证](docs/desktop-guide.md#从源码运行) · [架构与事件协议](docs/architecture.md) · [发布说明](docs/releases/v0.2.3.md) · [MIT 许可证](LICENSE)
