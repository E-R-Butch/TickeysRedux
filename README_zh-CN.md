# Tickeys Redux

为 **Windows x64** 和 **Apple Silicon Mac** 提供本地打字音效。

[English](README.md) | 简体中文 · [Windows](#windows) · [macOS](#macos) · [发布页](https://github.com/E-R-Butch/TickeysRedux/releases)

![Tickeys Redux 预览](docs/hero.svg)

Tickeys Redux 源自应元东的 [Tickeys](https://github.com/yingDev/Tickeys)。两个平台共用 Rust 音频引擎，内置 **10 套音效**，都能调节音量和音调。

喜欢低沉柔和的键声可以试试**奶油轴**，喜欢笔记本键盘的清脆声可以选**剪刀脚**。两套各有 8 种普通键声，空格、退格和回车各用独立音效。还可选择机械键盘、泡泡、架子鼓、合成脆响、合成闷响、合成打字机、合成刀剑和合成太空。

按键只用于选择本地 WAV 采样。应用不还原输入文本，不保存或上传击键记录。播放无需麦克风，全程在本机完成。

**源码版本 1.0.8。** 当前源码包含 Windows 版。原有的 macOS 签名和发布说明仅适用于 Mac 版。

## Windows

在 Windows 10 1607 及以上版本或 Windows 11 的 x64 系统上，双击 `Tickeys Redux.exe` 即可使用。全部 75 个 WAV 已嵌入程序。分发时请保留旁边的 `Notices` 许可证文件夹。

设置窗口使用原生 Win32 控件，由 Direct2D 和 DirectWrite 绘制 Fluent Design 风格的界面。窗口跟随系统主题、强调色和动画设置，在支持云母材质（Mica）的 Windows 11 上开启透明效果后即可显示云母背景。按 Tab 切换控件，用方向键选择音效或微调滑块。

![Windows 版设置窗口，可点击键帽试听奶油轴](docs/windows-settings.png)

- 点击「音色」切换方案。首次使用 Windows 版默认选中奶油轴，升级时保留原有选择。点击键帽可单独试听，点击「试听」可听一小段连续打字声。只有设置窗口在前台时，键帽才会随实际按键亮起。
- 音量和音调实时生效，音调范围为 0.25× 至 2.00×。「暂停音效」会停止接收键盘事件，此时仍可手动试听。
- 关闭窗口后程序留在系统托盘。点击图标或再次启动即可打开设置。右键菜单可切换音效、调整音量和音调、重新连接设备或退出。
- 声音跟随系统默认播放设备。程序优先使用 WASAPI 共享模式的音效通道，设备不支持时由 rodio 在同一默认设备上尝试播放。
- Windows 版通过 Raw Input 接收当前交互桌面上的按键。松键和单独按修饰键保持静音。主键盘和小键盘回车使用相同的回车音效。
- 设置保存在 `%LOCALAPPDATA%\Tickeys Redux\settings.json`。「登录时自动启动」默认关闭，开启后仅为当前用户注册 `--tray` 启动项。移动程序前请先关闭自启动，移动后可重新开启。命令行参数 `--quit` 可退出运行中的实例。

### 从源码构建 Windows 版

准备 Rust 1.85 及以上版本的 x64 MSVC 工具链、Visual Studio C++ 生成工具、Windows SDK、Git 和 Python 3.10 及以上版本。在源码目录打开 PowerShell，运行以下命令。

```powershell
cargo test --all-targets --locked
python -X utf8 scripts/package_windows.py
```

脚本会校验嵌入的 WAV，按实际 Windows 依赖生成许可声明，并输出 `dist` 下的 EXE 路径和 SHA-256。已有同名目录时可用 `--output "dist\新构建"` 指定新位置。使用 GNU 工具链时，请将匹配的 MinGW-w64 binutils、GCC 和 `windres` 加入 PATH。资源编译器也可用 `RC` 指定。

实机测试需要 Windows 11 和可用的播放设备。先退出正在运行的 Tickeys。第一条命令逐一验证 10 套音效，再检查连续快速选择 100 次后的播放效果，并重建音频流 3 次，逐次验证重建后的第一声。第二条命令用独立配置启动托盘实例，请按测试窗口提示依次按四个键。

```powershell
cargo test --release --locked --test windows_loopback -- --ignored --nocapture
cargo test --release --locked --test windows_tray -- --ignored --nocapture
```

两项测试只用 [WASAPI 进程回环](https://learn.microsoft.com/en-us/samples/microsoft/windows-classic-samples/applicationloopbackaudio-sample/) 检查测试进程及其子进程的输出。时间差测到首个非静音采样为止。扬声器实际发声延迟、耳机物理插拔仍需单独验证。

## macOS

支持搭载 Apple Silicon 的 Mac，系统要求为 macOS 13 及以上。可以使用菜单栏或三标签偏好设置窗口。

从 [Releases](https://github.com/E-R-Butch/TickeysRedux/releases) 下载最新 `.dmg`，打开后把 `Tickeys Redux.app` 拖到 Applications。

正式发布版使用一张长期不变的免费自签名证书，不购买 Apple Developer ID，也不做公证。如果 macOS 首次启动时拦截，请先尝试打开一次，再前往「系统设置 → 隐私与安全性」，滚动到“安全性”，点击「仍要打开」，最后确认「打开」。由管理员管控的 Mac 可能不允许这样放行。

首次启动时，macOS 会请求「输入监控」权限。Tickeys Redux 只使用按键码选择本地音效，不把输入内容写入日志或持久化、不还原文本内容、也不传输输入事件，更不会使用麦克风。v1.0.8 在返回应用或打开偏好设置时会重新检查权限。偏好设置显示监听状态，并提供系统设置入口；若升级后旧权限仍失效，可从该入口修复应用条目。

## v1.0.8 源码更新

- 启动、重新激活、打开偏好设置、唤醒和 Event Tap 失效时统一重检「输入监控」；重新启用失败后，在回调返回后由主线程延迟重建。系统授权请求每次启动最多一次，不用应用模态提示阻塞偏好设置。
- 菜单栏与偏好设置共用状态，正确显示小数音量，音调范围统一为 `0.25×–2.0×`；提供音频/监听状态及无需键盘权限的「测试声音」。
- 最新设置与有界击键队列分离，后台解码，共享 PCM 采样，并丢弃过期击键。
- 百分比设置带版本标记；旧版无法区分的低值原样保留，避免意外放大。若旧分数设置导致音量过轻，请重新选择所需音量。
- 「关于」完整支持中英文，提供五个可点击入口；许可证和第三方声明优先打开 App 内的离线文件。
- **奶油轴和剪刀脚新增 22 个原创合成 WAV**。另外五套音效的 32 个 WAV 已改为程序合成，替换了原星球大战、真实 Cherry 等录音。泡泡、机械键盘和架子鼓保留 21 个有许可的录音。旧方案 ID 与按键映射继续有效。详见[音效来源](docs/audio-assets.md)。
- 打包附带依赖、音效和 Rust 运行时许可，核对源码与资源，每次输出独立的新构建目录；正式发布强制检查版本标签、干净工作树及原签名证书。

### 已知限制与验收状态

输入生命周期和发布策略已有自动化回归覆盖；真实 macOS 权限授予/撤销、全局键盘捕获、睡眠唤醒，以及菜单栏与窗口交互仍需实机验收。异步 CoreAudio 设备或路由切换可能仍需重启；v1.0.8 没有新增已验证的设备热插拔恢复功能。运行时导入音效仍在计划中。托管 CI、正式签名和发布状态单独记录在 [验证记录](docs/development-audio-settings.md)。

## macOS 版与原版 Tickeys 的功能对照

对照基线是原作者最终发布的 macOS [Tickeys 1.1.0](https://www.yingdev.com/projects/tickeys)，而不只是 GitHub 上较旧的源码快照。Redux 已经更新了运行时和权限模型，但 v1.0.8 还没有恢复原版全部用户功能。

| 能力 | 原版 macOS 1.1.0 | Redux 1.0.8 源码 |
|---|---|---|
| **平台与运行时** | Intel 时代版本 | **Apple Silicon 原生** |
| **权限** | 辅助功能 | **仅输入监控** |
| **设置界面** | 偏好设置和状态栏控制 | **三标签偏好设置**和菜单栏控制 |
| **基础控制** | 方案、音量、音调、快速启用/禁用 | 方案、音量、手动音调；快速开关待补 |
| **App 过滤** | 当前 App 排除、黑/白名单 | 待补 |
| **按键选项** | 可选修饰键、模拟按键音效 | 待补 |
| **自动音调** | 随打字速度提升音调 | 待补 |
| **隐藏图标后唤出** | 全局修饰键序列 | 重新打开 App；全局手势待补 |
| **自定义方案** | 公开源码版[文档说明的 App 资源编辑](https://github.com/yingDev/Tickeys#add-custom-schemes) | 仅开发者源码定制；安全导入待补 |
| **更新检查** | 内置 | 坚持无后台更新 beacon；计划提供用户主动检查 |
| **macOS 支持** | 10.15+；允许 10.14 运行但未经测试 | 13+ |

功能对齐与超越原版的安排见 [ROADMAP.md](ROADMAP.md)。

原版公开的 0.5 源码使用 OpenAL + libalut；Redux 将其替换为 rodio + CoreAudio。原版 1.1.0 发布说明没有公开其内部音频引擎版本。

## macOS 使用方法

1. 启动 `Tickeys Redux.app`
2. 系统弹出权限提示时，授予「输入监控」权限
3. 点击菜单栏 🎹 图标，或打开「偏好设置」：
   - 选择音效方案，当前源码构建版共 10 套
   - 调整音量（25%/50%/75%/100%）
   - 调整音调（菜单预设 0.5×–2.0×；偏好设置 0.25×–2.0×）
4. 开始打字 — 即时键音

## 打包 App Bundle

需要 Apple Silicon Mac、macOS 13+、Command Line Tools、Rust 1.85+ 和 Python 3。

```sh
git clone https://github.com/E-R-Butch/TickeysRedux.git
cd TickeysRedux
./scripts/package_app.sh
# 可选：本地 debug 构建
./scripts/package_app.sh --debug
# 可选：本地 DMG，需要 create-dmg
./scripts/package_app.sh --dmg dist/Tickeys.Redux.v1.0.8.local.dmg
```

每次成功构建都会输出并打印新的 `dist/builds/v<版本>-<提交>-<profile>-<mode>-<随机值>/Tickeys Redux.app` 路径，保留以前的构建。`--dmg` 可以不带路径，默认使用 `dist/` 中带版本号的本地 DMG 名称；已有 DMG 不会被覆盖。

脚本构建面向 macOS 13 的 arm64 程序，组装资源与语言元数据，复制项目、依赖、音效及实际 Rust 工具链的运行时许可，记录源码提交，默认进行 ad-hoc 签名并验证完整 App。单独执行 `cargo build` 只产生二进制，不生成可安装的 App Bundle。

正式产物使用 `scripts/package_release.sh`：要求干净工作树、指向 HEAD 的附注标签 `v1.0.8`，以及维护者原签名 Mac 上的既有证书/私钥。脚本硬固定证书 SHA-1 和 SHA-256，校验 ZIP、DMG 内的 App，生成校验和及构建信息，并拒绝覆盖已有正式产物。见 [签名政策](docs/signing.md)；无需建立新身份或购买 Developer ID。

### 校验

```sh
cargo fmt --all -- --check
cargo test --all-targets --locked
cargo clippy --all-targets --locked -- -D warnings
python3 scripts/generate_audio_assets.py --check
python3 scripts/generate_notices.py --check
python3 -m unittest discover -s scripts/tests -v
```

已完成检查与实机验收边界见 [验证记录](docs/development-audio-settings.md)。

## 开发者自定义音效方案

目前没有运行时导入功能。不要修改已安装的签名 App Bundle，否则会改变签名并可能影响输入监控身份。源码定制需要在 `assets/data/` 添加 WAV、在 `assets/data/schemes.json` 定义方案，并在 `scripts/generate_audio_assets.py` 登记作者和许可策略，以便重新生成和校验完整音频清单。

```json
{
    "name": "myScheme",
    "display_name": "我的方案",
    "files": ["1.wav", "2.wav", "3.wav"],
    "non_unique_count": 3,
    "key_audio_map": {}
}
```

`name` 必须与音效目录一致；没有本地化项时使用 `display_name`。打包前同步 [音效来源](docs/audio-assets.md)、包内许可及生成的清单。从 Application Support 安全导入仍属于 [Roadmap](ROADMAP.md) 的后续功能。

## 技术栈

| 组件 | 库 | 用途 |
|---|---|---|
| 音频 | rodio 0.20 和 hound | 共用解码与混音，分别对接 CoreAudio 和 WASAPI |
| 界面 | objc2 和 Win32 | Mac 菜单栏与偏好设置，Windows 托盘与设置窗口 |
| 键盘 | CGEventTap 和 Raw Input | 接收按键按下事件 |
| 并发 | crossbeam-channel 0.5 | 有界击键队列与设置唤醒通道 |
| 配置 | serde + serde_json | 方案定义解析 |
| 偏好 | NSUserDefaults 和本地 JSON | 保存音效方案、音量和音调 |

## macOS 权限说明

Tickeys Redux 使用 `CGEventTapCreate` 接收全局按键码，并据此选择本地音效，需要 macOS「输入监控」权限。应用不会把事件写入磁盘或传输到外部。缺少权限时，每次进程启动最多请求一次系统授权。偏好设置保持可操作，显示状态并提供「测试声音」和系统设置入口；重新激活、再次打开偏好设置及唤醒会触发重检，不需要辅助功能权限。

在 Apple Silicon 上，`cargo build` 生成由链接器 ad-hoc 签名的 Mach-O，而不是项目的长期发布身份。`scripts/package_app.sh` 默认对完整本地 App Bundle 进行 ad-hoc 签名，因此重新打包后 macOS 可能要求再次授予「输入监控」权限。从 v1.0.7 起，正式发布版使用 [docs/signing.md](docs/signing.md) 记录的长期自签名身份。从旧的 ad-hoc 版本升级时需要修复一次权限；后续使用同一身份签名的版本可以继续沿用。

开机自启使用 Apple 的 `SMAppService`，因此需要 macOS 13 或更高版本。应用会显示 macOS 返回的真实注册错误，不再静默假装设置成功。

## 项目元数据

建议设置的 GitHub topics 写在 [docs/github-metadata.md](docs/github-metadata.md)。

## 许可证与音效资源

Redux 源代码采用 MIT 许可证。原版作者 [应元东](https://github.com/yingDev)，Redux 移植 [Sinclair](https://github.com/E-R-Butch)。21 个保留录音采用 CC BY 3.0 或 CC0，54 个合成 WAV 采用项目 MIT 许可证。完整的[音效来源](docs/audio-assets.md)、[依赖声明](THIRD_PARTY_NOTICES.md) 和许可文本随 App 提供离线访问。仓库中的依赖清单覆盖 Mac 版的 46 项依赖。Windows 版打包时按目标平台生成清单。两个平台的运行时许可均来自实际构建工具链。
