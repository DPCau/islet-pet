# Islet Pet ESP32-P4 伴侣设备

**简体中文** · [English](README.en.md) · [繁體中文](README.zh-TW.md) · [日本語](README.ja.md)

[返回首页](../../README.md)

此工程是 Waveshare ESP32-P4-WIFI6-Touch-LCD-4.3 的 ESP-IDF / LVGL 固件。启动后进入蓝牙界面，连接并确认设备身份后才显示桌宠和任务状态；设置中包含屏幕方向、状态预览（启用构建选项时）和触摸自检。板级代码集中在 [board_waveshare_p4_43.c](main/board_waveshare_p4_43.c)。

无线实现由 P4 上的 Bluedroid GATT 服务和板载 ESP32-C6 的 ESP-Hosted 1.4.7 slave 组成。P4 固件在设置中显示无线状态。无线初始化失败时，蓝牙页显示「蓝牙不可用」，并可进入设置与触摸自检。

## 屏幕方向

在板子上点 **设置 → 屏幕方向**，选择 **横屏（800×480）** 或 **竖屏（480×800）**，再点 **保存并重启**。重启时同时应用显示布局和触摸坐标，之后会记住所选方向。「返回」不保存；没有可读取的设置时默认竖屏。此设置不需要桌面应用或蓝牙。

## 八来源与宿主接入

与支持伴侣协议 v3 的 macOS 应用建立信任后，可在「设置 → 宿主接入」查看八个来源。每页显示四项，点「刷新」重新检查。显示的能力来自电脑配置，首次使用仍须按宿主要求确认并重载。蓝牙离线、电脑锁屏或连接旧版桌面时此入口不可用。

横竖屏的蓝牙连接页和主页采用深色湖面布局。等待连接时显示月亮和连接操作，收到已信任电脑的状态后进入桌宠主页。待办按钮仅在有待办时显示，锁屏或断开时清空来源和待办，完成后短暂显示庆祝状态。

点主页来源图标筛选待办，点「查看待办」查看全部。授权须选择「允许一次」或「拒绝」，再点「检查选择 → 确认提交」。多题可往返修改，缺答时返回缺答题。选「在电脑填写」可带着当前选择转到灵动岛。倒计时仅供参考，网络传输会产生偏差，电脑在处理提交时再次核对截止时间和请求状态。

## 板级配置

| 部件 | 配置 |
| --- | --- |
| 主控 | ESP32-P4 rev3.x，已识别的主控为 rev3.2（ECO7），Flash 32 MB |
| 屏幕 | ST7701，480×800 竖屏，双 lane MIPI-DSI（每 lane 500 Mbps），30 MHz 像素时钟，复位 GPIO27，背光 GPIO26 |
| 触摸 | GT911 电容触摸，SDA GPIO7、SCL GPIO8，默认 400 kHz。BSP 依次探测 7 位地址 0x5D、0x14，以轮询读取，RST 和 INT 均配置为 NC。竖屏坐标范围 480×800，交换和镜像均关闭 |
| 无线 | 板载 ESP32-C6-MINI-1，P4 经 SDIO 连接（CLK 18、CMD 19、D0–D3 14–17、EN 54，4-bit、20 MHz）。需要 ESP-Hosted 1.4.7 slave；未验证板载出厂固件的兼容性 |

[产品总览](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/) · [固件烧录](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/Firmware-Flashing/) · [ESP-IDF](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP-IDF/) · [相关资料](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/Resources-And-Documents/) · [Waveshare BSP 1.0.1](https://components.espressif.com/components/waveshare/esp32_p4_wifi6_touch_lcd_4_3/versions/1.0.1)

## 本地构建

激活 ESP-IDF 5.5.5 环境后，从仓库根目录执行以下命令。该命令生成 P4 固件产物，无需连接开发板。

```bash
idf.py -C firmware/esp32-p4-companion build
```

新建配置会从 [sdkconfig.defaults](sdkconfig.defaults) 启用 Hosted、BLE、BLE 4.2 GAP API 和自定义分区表；依赖锁定在 `espressif/esp_hosted` 1.4.7。`sdkconfig` 是本地的被忽略文件：如果工程里已有旧预览构建留下的 `sdkconfig`，它不会自动继承新增的默认值，请先备份并移走后重新构建。

当前固件约 1.76 MB，超过旧单应用分区的 1 MB；[partitions.csv](partitions.csv) 将应用区扩大为 3 MB，同时保留 NVS（`0x9000`，24 KB）、PHY（`0xf000`，4 KB）和 `0x10000` 的应用起始地址。**不能只把新应用写到旧 1 MB 分区**；完整构建的布局是 bootloader `0x2000`、新分区表 `0x8000`、应用 `0x10000`。写入 `0x8000` 会改变引导程序读取的分区元数据，刷写前必须备份并单独确认，不能把它当作普通的仅应用更新。

[hosted_guard.cmake](hosted_guard.cmake) 在构建时为 Hosted 1.4.7 生成源码副本，将初始化放到 BLE 任务中，并让 GPIO54 将 C6 EN 拉低 50 ms 后拉高。SDIO 初始化失败或连接等待超时时，板端仍可显示离线界面。已在 ESP32-P4 rev3.2 实板上复用板载 C6 固件，验证了 SDIO 初始化、Hosted 握手、HCI over SDIO 和 GATT 服务注册。

使用 ESP-IDF 5.5.5 和默认的 TinyCrypt 时，构建会自动应用 Espressif 的 ECC 修复到构建目录中的源码副本。该修复处理 P4 在 LE Secure Connections 密钥校验阶段出现的 `0x58` 错误。详见 [Espressif 问题 #19002](https://github.com/espressif/esp-idf/issues/19002) 和[上游修复](https://github.com/espressif/esp-idf/commit/9fd7cb7e606)。

在 `idf.py -C firmware/esp32-p4-companion menuconfig` 的 **Islet Pet** 菜单启用 **Enable offline snapshot preview** 后重建，可从 **设置 → 状态预览** 打开预览，用 **下一项** 浏览内置状态，点 **返回** 回到设置。该选项默认关闭；样例不来自桌面，不使用无线，也不写屏幕方向设置。界面统一使用 [思源黑体子集](main/SourceHanSansSC-OFL.txt)。构建下载锁定的 LVGL 组件后，从仓库根目录运行 `python3 firmware/esp32-p4-companion/generate_fonts.py` 可按界面文字生成 20 和 28 像素字库。加 `--check` 可检查字库是否覆盖当前文案并与生成结果一致。

设备数据格式见 [伴侣设备协议](../../docs/device-protocol.md)。v3 和 v4 需要启用 Mbed TLS 的 TLS 1.3、密钥导出及 ALPN。使用已有本地配置时请确认 `CONFIG_MBEDTLS_SSL_ALPN=y`。桌面设备设置页可演示固件更新流程，当前板端仅提供 v4 查询并拒绝实际固件传输。

构建固件获取 LVGL 后，安装本机 C/C++ 编译器、CMake 和 zlib 开发文件，在仓库根目录执行以下无头测试。测试通过内存帧缓冲模拟横竖屏与触摸，不打开串口或蓝牙。

~~~bash
ISLET_TEST_UBSAN=1 bash scripts/test-firmware-host.sh
ISLET_TEST_UBSAN=1 bash scripts/test-companion-ui.sh
~~~

## 仅更新 P4 应用

这一步只适用于**已确认安装了与本工程相同的 3 MiB `factory` 分区表**的板。如果现有分区布局未知，先备份并核对板上的分区表，不要用镜像大小或默认的 `0x10000` 起始地址推断分区容量。先保留一个可用的 P4 镜像，便于在同一分区布局下回退。

构建完成后，检查构建目录内 `app-flash_args` 仅列出 `0x10000 islet_p4_companion.bin` 一条镜像记录。将 `PORT` 设为实际的 P4 USB 下载串口，确认后执行下列命令（若构建时指定了 `-B` 或 `-D SDKCONFIG=…`，这里用相同参数）：

```bash
idf.py -C firmware/esp32-p4-companion -p "$PORT" app-flash
```

`app-flash` 不更新引导、分区表、NVS、PHY 或 C6。不要用 `flash`、`erase-flash` 或微雪的一键恢复替代此操作。

### 独立回读应用区

刷写成功后、启动串口监视器前，可用 ESP-IDF 5.5.5 环境中的 esptool 4.x 做一次独立回读。先把 `BUILD_DIR` 设为本次刷写使用的构建目录。只从 `0x10000` 读取与原镜像相同的字节数，不回读 NVS 或其他分区：

```bash
(
  set -e
  APP_BIN="${BUILD_DIR:?请指定本次刷写的构建目录}/islet_p4_companion.bin"
  test -s "$APP_BIN"
  APP_BYTES=$(wc -c < "$APP_BIN" | tr -d '[:space:]')
  test "$APP_BYTES" -le 3145728
  READBACK_DIR=$(mktemp -d "${TMPDIR:-/tmp}/islet-p4-readback.XXXXXXXX")
  READBACK="$READBACK_DIR/app.bin"
  python -m esptool --chip esp32p4 --port "${PORT:?请指定 P4 下载串口}" \
    read_flash 0x10000 "$APP_BYTES" "$READBACK"
  cmp "$APP_BIN" "$READBACK"
  shasum -a 256 "$APP_BIN" "$READBACK"
)
```

`cmp` 无输出、退出码为 0，且两份 SHA‑256 一致，表示应用区字节与本次镜像相同。`read_flash` 会让 P4 进入下载模式并可能重启，但不刷写；若回读失败或字节不一致，先核对串口、构建目录和设备是否允许明文回读，不要用擦除或改变安全设置来绕过。回读一致仍不证明应用正常启动：再用 `idf.py -C firmware/esp32-p4-companion -p "$PORT" monitor`（如有自定义构建参数则沿用）查看冷启动日志。

### 从启动日志定位无线故障

先核对冷启动日志中的 `ELF file SHA256` 是否对应刚写入的应用，再按顺序看以下标志：

| 日志或实板现象 | 如何判断 |
| --- | --- |
| `Reset slave using GPIO[54]`，随后 `sdmmc_init_ocr … 0x107` / `sdio card init failed` | P4 发出了复位，但 SDIO 初始化未完成；还没到 Hosted 握手。不能仅凭超时判断 C6 固件版本、损坏或未烧录。 |
| `SDIO Host operating in STREAMING MODE`，但没有 `Base transport is set-up`，随后 `Failed to get ESP_Hosted slave transport up` | SDIO 初始化已完成，Hosted 握手未完成。优先核对从端是否运行与主机兼容的 Hosted 传输，以及双方配置，而不是排查桌面蓝牙。 |
| `Base transport is set-up`，但没有 `GATT service ready`，或实屏未显示「等待电脑连接」 | 先查 P4 的蓝牙初始化和广播错误。单独出现 `GATT service ready` 不等于已成功广播。 |
| 实屏显示「等待电脑连接」，电脑扫描到设备 | 可以继续做显式连接、配对和状态同步验收，不以广播名称作为可信依据。 |

[微雪 `04_wifistation` 例程](https://docs.waveshare.net/ESP32-P4-WIFI6-Touch-LCD-4.3/ESP-IDF/#04_wifistation)可作为 SDIO 对照，但不验收 BLE。在 ESP-IDF 5.5.5 下将其依赖固定为 Hosted 1.4.7 和 Wi-Fi Remote 0.14.5，生成的 SDIO 配置使用与本工程相同的引脚、4 位总线和流模式。例程默认上限 40 MHz，本工程配置 20 MHz；IDF 在切换至运行频率之前就进行设备识别，因此这个差异本身不能解释 `sdmmc_init_ocr` 超时。未修改的例程依赖仍会执行高→低→高，最后释放 C6，不能用它的复位行为推断修改前的本工程行为。例程只做了离线构建，且有自己的分区布局；不要把它当成本工程应用区更新镜像或 C6 恢复镜像。

## 实板验收：发现、配对与状态同步

v1 已用 macOS 和 ESP32-P4 rev3.2 验证扫描、首次配对、受保护的订阅、状态同步和显式重连。v2 已在同型实板验证受保护的订阅与 TLS 握手，双端人工确认及其后的宠物、待办和重连按下列步骤验收。

使用一个未配对过的电脑与设备组合验证首次配对；已绑定的设备重连不一定再次显示配对码。板端留在产品主界面，不打开内置状态预览。

### 准备 macOS 桌面应用

安装仓库锁定的前端依赖后，从仓库根目录构建测试用应用包。使用新包，避免拿不含蓝牙功能的旧包验收：

```bash
node scripts/bundle.mjs --debug --bundles app --ci --no-sign
APP="target/$(rustc --print host-tuple)/debug/bundle/macos/Islet Pet.app"
plutil -extract NSBluetoothAlwaysUsageDescription raw -o - "$APP/Contents/Info.plist"
```

最后一行应打印蓝牙用途声明。用空目录隔离桌面数据与宿主检测，不需要真实宿主。以下命令从同一终端启动这个包；验收结束后退出应用：

```bash
TEST_HOME="$(mktemp -d "${TMPDIR:-/tmp}/islet-pet-ble.XXXXXXXX")"
mkdir "$TEST_HOME/data" "$TEST_HOME/hosts"
ISLET_PET_HOME="$TEST_HOME/data" ISLET_PET_HOSTS_HOME="$TEST_HOME/hosts" \
  "$APP/Contents/MacOS/islet-pet-desktop"
```

如果 macOS 在首次扫描时提示蓝牙权限，由操作者决定是否允许。若扫描报蓝牙不可用，先确认系统蓝牙开启、当前应用有蓝牙权限，再判断是否是板端问题。临时目录不会隔离 macOS 系统保存的蓝牙绑定，不能用它模拟首次配对。

### 验收步骤

1. 板端点 **进入配对**。桌面在 **设置 → 设备** 扫描并连接这块板，按 macOS 系统提示输入板端的蓝牙配对码。
2. 分别核对两端显示的设备确认码，在板上点 **确认设备**，电脑上点 **号码一致**。设备确认成功后显示主界面并开始同步当前宠物。
3. 在桌面切换 iPets-default 和 iPets-round，查看板端进度和资源替换。桌面演示可用于测试工作中、待处理、待办内容和转到电脑输入。
4. 两端均支持 v3 时，打开 **设置 → 宿主接入**，逐页核对八个来源和刷新结果。使用空的宿主目录时，通用应显示「按请求」。回到主页，点有待办的来源，核对筛选和倒计时。使用测试请求检查取消、过期及电脑接续。
5. 锁定电脑，观察板端保留待机宠物并显示「电脑已锁定」，确认待办和宿主接入页均不可用。主动断开时应返回蓝牙页，电脑再次手动连接后恢复自动重连。
6. 分别切换横屏和竖屏，确认主界面、待办、设置和触摸自检均可操作。

## C6 协处理器固件

需要先完成上面的 P4 配置，使组件管理器展开 `espressif__esp_hosted` 的 `slave` 源码；然后在已激活的 ESP-IDF 5.5.5 环境中运行：

```bash
bash scripts/build-c6-hosted-slave.sh
```

脚本只在 `.tmp/p4-radio/` 下复制源码并构建，不打开串口也不刷写。它应用两处 IDF 5.5.5 兼容改动：关闭 Hosted 1.4.7 引用但当前 IDF 未提供的 Wi-Fi VHT 位宏，以及把 STA 保留字段名改为 `reserved1`。成功产物是 ESP32-C6、4 MB Flash 的 `network_adapter.bin`（当前约 1.15 MB），布局为 bootloader `0x0`、分区表 `0x8000`、`ota_data_initial` `0xd000`、应用 `0x10000`；完整路径和 SHA-256 由脚本末尾打印。此脚本不负责烧录，C6 的下载模式接线与实板刷写尚未验证。

按[微雪原理图](https://github.com/waveshareteam/ESP32-P4-WIFI6-Touch-LCD-4.3/blob/main/schematic/ESP32-P4-WIFI6-Touch-LCD-4.3-schematic.pdf)，板载 USB 下载串口接 P4；C6 的 UART、IO9 和 GND 单独引出到 P1。若 P4 日志在 `sdmmc_init_ocr` 报 `0x107`，表示 SDIO 初始化超时，不能仅凭此判断 C6 固件版本。此时也不能使用 [Hosted SDIO OTA](https://github.com/espressif/esp-hosted-mcu/blob/3654005fa4b0306a1d85e15b3157b0e76da5ca06/docs/sdio.md)，该方式需要已建立的 Hosted 链路。

分片、状态快照、接收器和预览数据源可以在宿主机测试，无需 ESP-IDF、蓝牙或开发板。测试以模拟界面回调验证快照应用顺序和 `state.ack`；这些测试不打开无线，也不代替实板 GATT 验收。需要 Bash 和 GCC/Clang 兼容的 C 编译器（默认 `cc`，可用 `CC` 指定可执行文件）。从仓库根目录执行：

```bash
bash scripts/test-firmware-host.sh
# 若编译器支持 UBSan，可按 macOS CI 的配置执行：
ISLET_TEST_UBSAN=1 bash scripts/test-firmware-host.sh
```

也可从仓库根目录运行桌面 Rust 与板端 C 的双向互操作测试。它需要桌面 Rust 测试环境和 GCC/Clang 兼容的 C 编译器（默认 `cc`，可用 `CC` 指定可执行文件），无需连接设备：

```bash
cargo test --locked -p islet-pet-desktop --lib devices::tests::cross_language::c_receiver_interop -- --ignored --exact
```
