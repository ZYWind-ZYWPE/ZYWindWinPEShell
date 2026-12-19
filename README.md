# 竹影清风 PE 启动核心 · ZYWBoot

用 Rust 从零手写的 WinPE 图形外壳。它接过 explorer 的位置，提供**加载界面 → 自绘桌面 → 任务栏 → 开始菜单 → 托盘**这一整套环境，并且把「开机做什么」「桌面图标指向哪个程序」全部外置成同目录的 `.ini`。

不依赖显卡驱动（tiny-skia 纯软件渲染）、不依赖 VC 运行库（静态 CRT）、不依赖 PE 里有没有中文字体（字体内嵌）。一颗 exe 放进 PE 就能跑。

竹影清风出品 · FirTeam

许可证：[木兰宽松许可证 第 2 版](LICENSE)（`MulanPSL-2.0`）· 语言：Rust / iced

---

## 目录

- [它解决什么问题](#它解决什么问题)
- [功能](#功能)
- [界面](#界面)
- [外置配置](#外置配置)
  - [Boot.ini](#bootini--开机流程)
  - [Desktop.ini](#desktopini--桌面图标)
- [环境变量与日志](#环境变量与日志)
- [技术栈与关键取舍](#技术栈与关键取舍)
- [源码结构](#源码结构)
- [编译与测试](#编译与测试)
- [部署到 WinPE](#部署到-winpe)
- [已知限制](#已知限制)
- [FAQ](#faq)
- [声明](#声明)
- [许可证](#许可证)

---

## 它解决什么问题

WinPE 本身只有一个命令行。想给它一个图形环境，通常是把 explorer 或第三方外壳（PENetwork、WinXShell、EXPLORER++ 之类）拼进去，结果是：界面风格不统一、配置散落在多个 ini、出了问题只能猜。

ZYWBoot 是一套**单文件、全自绘、配置外置**的替代方案：

- 只有一个进程，进程内完成加载界面、桌面、任务栏、托盘、WiFi、音量、输入法；
- 界面元素全部矢量绘制，不依赖图标字体、不依赖 shell32 图标资源；
- 开机流程、桌面图标、外置工具加载顺序都在 ini 里，改配置不用重新编译；
- 每个可能失败的系统调用都有兜底，单步失败不中断整个启动。

源码约 9100 行 Rust，10 个模块，无 unsafe-free 洁癖（大量直接 Win32 调用），但所有指针解引用、结构体布局、COM 套间都有注释与测试兜底。

---

## 功能

| 模块          | 说明                                                                                                     |
| ----------- | ------------------------------------------------------------------------------------------------------ |
| **加载界面**    | 居中 640×340 预览框，逐行滚动展示 `Boot.ini` 的每一步；每步下面是**真实要执行的命令行**（从 ini 解析出来的，不是占位文案），状态分「等待 / 执行中 / 完成 / 失败」   |
| **自绘桌面**    | 无边框全屏、跟随分辨率自适应；纯色壁纸 + 图标网格；图标是 24×24 描边风格矢量路径                                                          |
| **自绘任务栏**   | 开始按钮、运行中程序条目（**真实 exe 图标**，点击切换/还原，右键最小化或关闭）、托盘（音量 / 网络 / 输入法 / 时钟 / 电量）；**高度按逻辑屏高实时算**（1080 高 = 40px，4K@100% 2160 高 = 64px），格子宽度 / 图标 / 字号全部随高度等比派生 |
| **WiFi 中心** | 直接绑 `wlanapi.dll`：主动 `WlanScan` + 轮询取列表、按信号强度排序去重、输密码连接、连「已保存的网络」；四种结果态（连上且有外网 / 连上但无外网 / 密码错误 / 连接失败） |
| **音量 / 静音** | 只走 Core Audio `IAudioEndpointVolume`，与系统音量条数值完全一致                                                      |
| **输入法切换**   | 语言栏列出系统已装输入法；优先按 TSF 激活（能列出搜狗、微软拼音这类不在 HKL 列表里的现代输入法），TSF 不可用时退回 `ActivateKeyboardLayout`              |
| **硬件面板**    | 桌面右上角小工具：CPU / 内存 / 主板 / BIOS / 固件类型 / 磁盘容量与型号 / 安全启动与签名状态，全部走 Win32，不用 WMI                            |
| **主题换肤**    | 10 套强调色，只影响开始按钮与图标色调；可设每次开机随机取一套                                                                       |
| **命令执行**    | 全部走 `CreateProcessW` + `CREATE_NO_WINDOW`，命令用 cmd 风格分词（引号内不拆词），并识别 `/ - \` 开头的开关参数不当作路径                |
| **单 exe**   | 静态链接 CRT、无控制台窗口、资源内嵌，约 34 MB（其中 27 MB 是两套内嵌中文字体）                                                       |

> 任务栏图标不是猜的：`EnumWindows` 枚举可见顶层窗口 → 取 PID → `QueryFullProcessImageNameW` 拿 exe 路径 → 从 PE 资源里抠 `RT_GROUP_ICON` 转 RGBA。所以在 PE 里点开任何程序都能出现在任务栏。

---

## 界面

![竹影清风PE 桌面预览](docs/ui-preview.png)

> 实机截图（i5-13500H / 16 GB / UEFI）。左侧桌面图标、右上硬件小工具、底部任务栏全部由本程序自绘，不含任何 explorer 组件。

按区域说明：

- **桌面图标区（左）**：固定 9 个图标，**列优先填充**——先往下排满一列，装不下才换到下一列（跟 Windows 桌面/PE 的肌肉记忆一致），格数由可用宽高反算。名字与图标图形内置，**点下去启动哪个程序由 `Desktop.ini` 的序号决定**。当前截图里依次是我的电脑、竹影清风备份还原、引导修复、分区工具、Dism++、密码破解、浏览器、驱动总裁网卡版、更多工具。
- **硬件小工具（右上）**：CPU（型号 + 核心数）、主板（厂商 / 固件版本与日期 / 启动方式 UEFI 或 Legacy）、内存（总容量 + 每通道每条的内存型号与频率）、硬盘（型号 / 容量 / 分区表格式 / 介质类型）、主题色板（10 套强调色，点一下即时换）、署名与 Breeze10 入口。全部读 Win32（注册表 + SMBIOS + `DeviceIoControl`），不走 WMI。
- **Breeze10 一行**：小工具最底部，「Go →」按钮的后端程序由 `Desktop.ini` 的命名 key `Breeze10|真实exe路径` 指定。
- **任务栏（底）**：左边是开始按钮与运行中程序条目（真实 exe 图标，点击切换 / 还原，右键最小化或关闭）；右边是托盘。**高度随分辨率变化**：按逻辑屏高算，1080 逻辑高（含 4K@200%）仍为 40px，逻辑高越大越厚（上限 72px），托盘格宽、图标边长、字号全部由同一套 `BarMetrics` 派生，所以栏变高时图标与点击区不会错位。
- **语言标志（托盘）**：显示当前输入法简称——取输入法全名的前两个字符，例如「中文」「微软」「搜狗」；英文键盘布局固定显示 **EN**。点它展开语言浮层，列出系统已装的**全部**输入法（优先用 TSF 枚举，所以搜狗、微软拼音这类不在 HKL 列表里的现代输入法也能出现），点哪个切哪个；再点一次收起，**收起不改变输入法**。浮层打开时刷新并冻结一份列表快照，绘制与点击共用同一份，避免「点第 i 项切错」。另一条切换路径是应用内 **Ctrl+Shift**，由 Windows/输入法自身处理，外壳不注册键盘钩子（自建低级钩子会与系统叠加，一次按键跳两个输入法）。
- **音量浮层**：Win10 式**连贯音量条**（0–100 连续拖动），点喇叭静音；数值与系统音量条一致。
- **网络浮层**：连接状态 → WiFi 列表 / 已保存的网络 → 输密码 → 结果；底部两个入口「打开网络管理 (PENetwork)」「重新初始化网络 (wpeutil InitializeNetwork)」。
- **开始菜单**：三列展开式。**左列是纯图标窄条**（54px，只有图标没有文字）：切换主题 / 刷新 在上，关机 / 重启 贴底，避免误点重启；中间只显示工具分类（全部 / 备份还原 / 硬盘工具 / 硬件检测 / 文件工具 / 系统维护 / 网络工具 / 未分类，带数量）；**右列默认隐藏**，鼠标悬停或点击某个分类才展开该类的完整软件（真实图标 + 名称，无副标题），鼠标离开分类 + 工具整块区域后自动收起。分类与工具在启动时通过新版工具箱 `export:` 接口读取一次。开发机使用 `竹影清风PE工具箱源码` 的新编译产物，真实 PE 使用挂载盘 `Tools` 下的工具箱。
- **刷新（文件资源管理器）**：`Action::Refresh` → `sys::refresh_explorer()`。枚举「竹影清风PE文件资源管理器」的顶层窗口，逐个投 `WM_KEYDOWN/WM_KEYUP` + `VK_F5`——对端 `files.cpp` 里 `case VK_F5: LoadDir(w)` 就是这条路，于是每个窗口重新枚举当前目录。**不再是重启外壳**（原来 `relaunch_self + exit` 会闪一下、任务栏条目全丢）。没有已打开窗口时弹窗说明，不静默。对端已知行为：焦点停在地址栏时它自己会吞掉 F5，跨进程无法替它挪焦点。
- **关机 / 重启**：`Action::Shutdown` / `Action::Reboot` → `sys::power_off()` / `sys::reboot()`。PE 里走 `wpeutil shutdown|reboot`（`ExitWindowsEx` 在 PE 必然失败，因为 winlogon 没有登录会话），非 PE 环境回退 `shutdown.exe`；两条都失败才弹窗，不静默失败。
- **任务栏右键菜单**：任务栏空白处右键，在鼠标位置弹出「任务管理器」「命令提示符(管理员)」。PE 内无 PowerShell，故不提供该项。
- **加载界面**：居中 640×340 预览框，逐行滚动显示 `Boot.ini` 的每一步与其真实命令行，完成 / 失败分色标注。

---

## 外置配置

两个文件，都放在 **exe 同目录**。程序启动时若发现 `Desktop.ini` 不存在，会自己写一份带注释的默认模板。

### Boot.ini —— 开机流程

```ini
[Boot]
Title=正在加载竹影清风PE
RandomColor=1        ; 1 = 每次开机随机主题色
Wait=200             ; 预留：每条命令后的停顿时长（ms）

[Steps]
1=加载内置驱动
2=加载网络
3=加载音频

[加载内置驱动]
Run=Auto\DrvIndex.exe -h
Run=Auto\DrvIndex.exe -b "Auto\Drive\SRS.7z"

[加载网络]
Run=wpeutil InitializeNetwork
Run=Auto\PENetwork\PENetwork.exe /autostart

[加载音频]
Run=net start AudioEndpointBuilder
Run=net start Audiosrv
```

规则（与 `src/tools.rs` 实现一致）：

- `[Steps]` 的键是序号，值是**步骤名**；步骤名必须与下面某个节名完全一致。序号顺序就是加载界面的显示顺序，也是执行顺序。
- 每个步骤节里可用的指令：

| 指令                                          | 作用                                                                             |
| ------------------------------------------- | ------------------------------------------------------------------------------ |
| `Run=<命令行>`                                 | 执行一条命令。可写多行，按书写顺序执行。相对路径按 PE 根补全；被 `cmd` 风格分词，引号内不拆词；`/x` `-x` `\x` 开头视为开关不补路径 |
| `LoadDrivers=<目录>`                          | 遍历该目录下所有 `*.7z` 驱动包，逐个用 `DrvIndex.exe -b` 加载                                   |
| `RunALLini=1`                               | 全盘根目录**深度 1** 扫描 `*.ini`，按其内部 `Run=` 启动外置工具（旧写法 `LoadTools=1` 仍然兼容）            |
| `LoadWifiDrivers\|%search%="<目录>"\|LoadAll` | 外部接口：遍历**每个盘**根下的该目录，逐个加载 `*.7z` 网卡驱动包                                         |
| `CopyALLTools\|%search%="<目录>"\|CopyAll`    | 外部接口：遍历每个盘根下的该目录，整树复制到 `X:\Tools\`                                             |

- 外部接口行也可以写成 `Run=LoadWifiDrivers|...|LoadAll`。
- **单条命令失败不会中断流程**，失败原因写日志并在加载界面标红该步；后续步骤照常执行。
- 命令之间的固定间隔 `CMD_DELAY_MS = 1000`（`src/tools.rs` 常量），给驱动加载留出时间。

仓库自带的 `Boot.ini` 是 10 步实测版本（驱动 → 网络 → 输入法 → 文件管理器 → HPM → 桌面任务栏 → 文件关联 → 外置网卡驱动 → 外置工具 → 音频），可以直接对照改。

### Desktop.ini —— 桌面图标

**格式只有一个功能：桌面图标序号 → 真实 exe 路径。** 图标的名字、图标图形、排列顺序由程序内置固定（9 个），ini 只决定每个序号点下去启动哪个程序。

```ini
; 格式：序号|真实exe路径
1|Windows\竹影清风PE文件资源管理器.exe
2|Tools\备份还原\竹影清风备份还原.exe
3|Tools\备份还原\EaasyRC\EasyRCV3.exe
4|Tools\硬盘工具\DiskGenius.exe
5|Tools\备份还原\DISM++\DISM++X64.EXE
6|Tools\系统维护\NTPWEDIT.EXE
7|Tools\网络工具\360浏览器.EXE
8|Auto\DrvIndex.exe
9|Tools\竹影清风PE工具合集.exe

; 命名 key（不是桌面图标）：右上角小工具 Breeze10 那行「Go →」的后端
Breeze10|Tools\Breeze10\Breeze10.exe
```

内置序号对应关系（固定，不可改）：

| 序号 | 显示名      | 未配置时的默认动作            |
| -- | -------- | -------------------- |
| 1  | 我的电脑     | 启动竹影清风文件资源管理器        |
| 2  | 竹影清风备份还原 | 智能搜索备份还原程序           |
| 3  | 引导修复     | EasyRC `/FixAllBoot` |
| 4  | 分区工具     | DiskGenius           |
| 5  | Dism++   | Dism++               |
| 6  | 密码破解     | NTPWEDIT             |
| 7  | 浏览器      | 360 浏览器              |
| 8  | 驱动总裁网卡版  | 驱动总裁                 |
| 9  | 更多工具     | 竹影清风PE工具合集           |

- 路径相对 PE 根（`X:\`）自动补全，也可写绝对路径，可带参数；含空格的路径用引号包住。
- 某行注释掉或写空 → 该图标回退到「内置默认动作」（智能搜索，找不到弹窗提示）。
- 序号超出 1–9 会记一条警告并忽略，不会崩。
- 改完保存后需要**重启一次外壳**才能生效（`Desktop.ini` 只在启动时读一次）。开始菜单的「刷新」现在只刷文件资源管理器窗口，不再重载外壳。

> **注意**：如果你的部署目录里还留着老版本 `Desktop.ini`（形如 `我的电脑|@FileManager|pc` 的三段式），新版解析器会把 `@FileManager|pc` 当成路径，图标点击会失败。删掉它让程序重新生成，或按上面的两段式改。

---

## 环境变量与日志

| 名称               | 作用                                |
| ---------------- | --------------------------------- |
| `ZYW_PE_ROOT`    | 强制指定 PE 根目录，覆盖自动推导                |
| `ZYW_FORCE_PE=1` | 强制以 PE 模式运行（开发机上模拟 PE 行为）         |
| `ZYW_EXT_INI`    | 指定外置工具 ini 的路径，供 `RunALLini` 扫描使用 |
| `ZYW_TOOLBOX_EXE` | 可选：显式指定支持 `export:` 的新版工具箱 exe；默认自动识别开发源码产物或 PE 的 `Tools` 目录 |
| `ZYWPECORE_TOOLS` | 可选：覆盖工具箱实际扫描的 Tools 目录 |

PE 根判定顺序：`ZYW_PE_ROOT` → exe 所在目录及其上级中含 `Auto` 或 `Tools` 的那一级 → 逐级向上查找 → 盘根。开发机与真机因此能共用同一份配置。

日志：

- `X:\ZYWCore_StartLog.txt`（PE 环境优先）
- 回退 `exe目录\ZYWCore_StartLog.txt`
- 再回退 `%TEMP%\ZYWCore_StartLog.txt`
- `exe目录\ZYWBoot.log`：运行期 `INFO/WARN/ERROR` 流水，排查启动问题先看这个

启动日志会记录：PE 根判定结果、Boot.ini 解析出的步骤数与每步命令、Desktop.ini 关联了几个图标、硬件探测结果、音量/网络初始化状态。

---

## 技术栈与关键取舍

| 项    | 说明                                                                                 |
| ---- | ---------------------------------------------------------------------------------- |
| 语言   | Rust stable / MSVC 目标                                                              |
| GUI  | `iced 0.13`，只启用 `tiny-skia` 软件渲染 + `canvas` + `image`（**不启用 wgpu**，PE 无 GPU 驱动也能跑） |
| 系统调用 | `windows-sys 0.61`（进程、服务、注册表、wlanapi、Core Audio、TSF、窗口枚举、磁盘 IOCTL）                 |
| 字体   | 内嵌 `ZYWUI` 正体 + `ZYWUI Bold` 两套 `include_bytes!` 字体，family 名注册为 `ZYWUI`（字体文件不入库，需自行放入，见 `res/font/README.md`）            |
| CRT  | `-C target-feature=+crt-static`，静态链接，PE 里不需要 VC 运行库                                |
| 发布档  | `strip = true`、`codegen-units = 4`、`panic = "unwind"`                              |

几个踩过坑、刻意为之的决定：

- **主线程只允许 STA。** iced/winit 建窗前会 `OleInitialize`；如果主线程被先初始化成 MTA，它会返回 `RPC_E_CHANGED_MODE` 并直接 panic——表现为双击 exe 一闪就没、没窗口没日志。需要 MTA 的组件一律开独立线程；本线程已是他模式时复用而不硬切。
- **绝不写 `waveOutSetVolume`。** 它设置的是波形通道音量而不是系统主音量，很多声卡驱动会把整机声音压没。音量只走 Core Audio `IAudioEndpointVolume` 的 vtable（`SetMasterVolumeLevelScalar` / `GetMasterVolumeLevelScalar` / `SetMute` / `GetMute`），端点缓存带失败冷却与失效重建，应对设备热插拔和音频服务重启。
- **`WlanGetAvailableNetworkList` 只返回缓存**，必须先 `WlanScan` 再轮询；`WlanEnumInterfaces` 返回成功但 `dwNumberOfItems == 0` 时缓冲区只有 8 字节计数头，**不能**按 532 字节的 `WLAN_INTERFACE_INFO` 解引用（会访问冲突）；`GetProcAddress` 必须传 ANSI 字节串，不能传 UTF-16。这些都有单测锁死。
- **一个窗口只用一个 Canvas。** iced 0.13 + tiny-skia 下小控件 Canvas 的 `clip_bounds` 不可靠，会出现图形错位；因此全窗只有一个覆盖整屏的 icon canvas，文本层和图标层共用同一批几何常量对齐。
- **必须内嵌真 Bold 面。** iced 0.13 的 cosmic-text 文字路径不会加载系统字体，只认 `iced` 内置图标字体；不做合成加粗，否则标题会回退到图标字体、汉字变方块。
- **`Mutex` 取锁一律用容错版**（`lock().unwrap_or_else(|e| e.into_inner())`），后台线程 panic 中毒后不会让 UI 线程二次 panic。
- **UI 每帧路径不碰 COM / 注册表 / 网络**。音量、联网状态在 `Tick` 里每 5 拍同步一次并缓存进 `App`，绘制只读缓存。
- **`codegen-units = 4`**：16 个并行代码生成单元在 16 GB 内存机器上会把 LLVM 吃穿（`rustc-LLVM ERROR: out of memory`，进程以 `0xc0000409` 退出）；1 又会单线程编译巨型单元同样 OOM。4 是实测稳定值。

---

## 源码结构

```
.
├─ Cargo.toml                 # 依赖 / 发布档 / 静态 CRT 说明
├─ build.rs                   # 自动查找 Windows Kits 的 rc.exe 编译资源（找不到则静默跳过）
├─ .cargo/config.toml          # +crt-static
├─ build_core.bat              # 一键编译：[x64|x86] [release|debug]
├─ R15_编译并部署.bat           # 编译并复制到部署目录
├─ pe_compat_check.bat         # PE 兼容性自检
├─ Boot.ini                    # 加载流程配置（随 exe 分发）
├─ res/
│  ├─ app.manifest             # DPI 感知 + 管理员权限
│  ├─ app.rc / app.ico         # manifest / 图标 / 版本信息
│  └─ font/zhw.ttf             # 内嵌中文字体 正体  ≈15.0 MB  ← 不入库，需自备
│      font/zhw_bold.ttf       # 内嵌中文字体 Bold ≈12.3 MB  ← 不入库，需自备
│      font/README.md          # 字体要求与子集化生成方法
├─ docs/ui-preview.png         # 界面预览（本 README 用图）
└─ src/
   ├─ main.rs      (767)  # 程序状态、Message、update 循环、窗口创建
   ├─ ui.rs       (2009)  # 加载界面 / 桌面 / 任务栏 / 开始菜单 / 各浮层（view 层）
   ├─ icons.rs     (661)  # 全部矢量图标与状态符号（canvas 填充路径）
   ├─ sys.rs      (2210)  # 进程/服务/音量/网络/输入法/窗口枚举/COM/日志
   ├─ tools.rs    (1224)  # Boot.ini 与 Desktop.ini 解析、工具搜索、命令执行、外置接口
   ├─ tool_list.rs         # 开始菜单分类列 / 工具列：调用新版工具箱 export:，解析分类与内嵌图标
   ├─ wifi.rs     (1272)  # wlanapi 扫描 / 连接 / 配置 / 因特网探测
   ├─ hw.rs        (540)  # 硬件信息（注册表 + SMBIOS + DeviceIoControl）
   ├─ theme.rs     (169)  # 配色、10 套强调色、尺寸常量
   ├─ layout.rs    (122)  # 桌面图标网格计算
   └─ fonts.rs      (69)  # 内嵌字体注册
```

模块职责边界：`ui.rs` 只负责「画什么、点哪里发什么消息」，不直接调系统 API；所有系统调用集中在 `sys.rs` / `hw.rs` / `wifi.rs`；配置解析与进程启动集中在 `tools.rs`。

---

## 编译与测试

需要：Rust stable（MSVC 工具链）+ Windows SDK（编译资源用；缺失会自动跳过，程序仍可运行但没有图标和 manifest）。

### 前置：先放字体（必做）

仓库**不收录**字体文件（微软雅黑子集，授权原因），但编译时必须存在：

```
res/font/zhw.ttf        Regular，family 名必须是 ZYWUI，约 15.0 MB
res/font/zhw_bold.ttf   Bold，family 名必须同为 ZYWUI、weight=700，约 12.3 MB
```

缺任意一份，`build.rs` 会在编译最开始时直接停下并打印缺哪个文件、该放哪里，不会让你对着 `include_bytes!` 的报错发呆。要求细节与子集化生成脚本见 [`res/font/README.md`](res/font/README.md)。

```bat
build_core.bat              :: 默认 x64 release
build_core.bat x86          :: 32 位
build_core.bat x64 debug    :: 调试版
```

手动：

```bat
cargo build --release
cargo test --release
```

产物：`target\release\ZYWBoot.exe`（约 34 MB，其中 27 MB 是两套内嵌字体）。

测试共 10 个，锁的都是「错了会崩或错位」的历史坑：

| 测试                                          | 锁定的内容                                                        |   |                        |   |              |
| ------------------------------------------- | ------------------------------------------------------------ | - | ---------------------- | - | ------------ |
| `avail_net_matches_wlanapi_layout`          | `WLAN_AVAILABLE_NETWORK` = 628 B，含 `dot11PhyTypes[8]`，字段偏移正确 |   |                        |   |              |
| `conn_params_layout`                        | `WLAN_CONNECTION_PARAMETERS` x64 = 40 B                      |   |                        |   |              |
| `if_info_matches_wlanapi_layout`            | `WLAN_INTERFACE_INFO` = 532 B                                |   |                        |   |              |
| `iface_slice_survives_zero_interfaces`      | 0 个网卡时不越界解引用                                                 |   |                        |   |              |
| `iface_slice_reads_real_list`               | 正常列表按 8 字节头 + 步长正确切片                                         |   |                        |   |              |
| `slash_switch_is_not_a_relative_path`       | `/x` `-x` `\x` 不当作相对路径补全                                     |   |                        |   |              |
| `tokenize_keeps_quoted_args_whole`          | 引号内空格不拆词                                                     |   |                        |   |              |
| `builtin_desktop_table_is_consistent`       | 内置桌面表序号/图标唯一性                                                |   |                        |   |              |
| `default_desktop_ini_matches_builtin_count` | 默认模板行数 = 内置图标数                                               |   |                        |   |              |
| `ext_cmd_recognition_and_parse`             | \`LoadWifiDrivers                                            | … | LoadAll`/`CopyALLTools | … | CopyAll\` 解析 |

> 如果编译时 `rustc` 直接以 `0xc0000409` 退出、没有正常报错，那是 LLVM 内存不足留下的坏中间产物：`cargo clean -p zywboot` 后重试。

---

## 部署到 WinPE


1. 把 `ZYWBoot.exe`、`Boot.ini`、`Desktop.ini` 放进 PE 同一目录（建议 `X:\Windows\` 或 `X:\`）；
2. 在 `PECMD.INI` / `winpeshl.ini` 的 shell 阶段启动它，替代 explorer；
3. 按实际 PE 布局修改 `Boot.ini` 的命令路径、`Desktop.ini` 的 exe 路径——全部相对 PE 根推导，不要写死盘符。

最小验证：先只放 exe + `Boot.ini`（`[Steps]` 留空也能进桌面），确认桌面出来后再逐步加步骤，避免一条错误命令掩盖整个流程。

---

## 已知限制

- 仅支持 Windows / WinPE；x64 为主，x86 可编译但未充分实测。
- WiFi 连接依赖系统 `wlanapi.dll` 导出完整性，精简 PE 可能缺连接相关函数（此时仍能看列表）。
- 桌面图标是固定网格，不支持拖拽排序；图标集合固定 9 个，只能改指向。
- 主题只换强调色，没有浅色/深色整套皮肤。
- 加载界面的 `Wait=` 目前是预留项，命令间隔实际由 `CMD_DELAY_MS`（1000 ms）控制。
- 未做单实例保护：重复启动会出现两个外壳进程。

---

## FAQ

**汉字显示成方块？**  
iced 0.13 的文字路径不加载系统字体，PE 里有没有 `msyh.ttc` 都一样。本项目靠内嵌字体解决（仓库不含字体文件，构建前需自行放入 `res/font/`）。若自行替换字体，必须同时提供**真正的 Bold 面**，否则标题会回退到图标字体、汉字变方块。

**WiFi 扫不出列表，提示位置服务已关闭？**  
Windows 10 1903 起，枚举周围 WiFi 需要**位置权限**；系统位置服务关闭时，`WlanScan` 直接返回拒绝访问，`netsh wlan show networks` 也一样。这是系统策略而非程序 bug（真 PE 没有 ConsentStore，通常不拦）。界面会说明原因、给「打开位置设置」入口，并退回「已保存的网络」让你先连回旧网络。

**调完音量整机没声音？**  
本项目只写 Core Audio 主音量，从不碰 waveOut 波形通道。Windows PE 默认不启动音频服务，需要 `net start AudioEndpointBuilder` + `net start Audiosrv`（自带 `Boot.ini` 第 10 步已包含）；服务没起来时音量控制会显示「Core Audio 不可用」而不是假装成功。

**双击 exe 没反应？**  
先看 `exe目录\ZYWBoot.log` 和 `X:\ZYWCore_StartLog.txt`。最常见原因是主线程 COM 被初始化成 MTA 导致 winit panic——本仓库已修复，二次开发时请勿在主线程调用 `CoInitializeEx(COINIT_MULTITHREADED)`。

**`Boot.ini` 写错了会怎样？**  
解析失败只影响对应步骤：缺 `[Steps]` 就一步都不跑直接进桌面；某步节名对不上就跳过该步；某条 `Run=` 失败只标红该行。不会白屏，也不会卡住。

---

## 声明

本项目是竹影清风 PE 的配套外壳，仅用于系统维护与 PE 环境。

仓库不包含任何第三方工具本体（PENetwork、Dism++、DiskGenius、EasyRC、驱动总裁、HPM 等），请自行准备并在 `Boot.ini` / `Desktop.ini` 中指向实际路径。

`res/font/` 下的两套字体为 Microsoft YaHei 的子集化产物，**不随本仓库分发**（`.gitignore` 已排除）。构建前请自行准备：使用正版 Windows 字体自行子集化，或替换为你拥有授权的字体（family 名改成 `ZYWUI` 即可，见 `res/font/README.md`）。字体版权归原作者所有。

---

## 许可证

本项目采用 **木兰宽松许可证，第 2 版**（Mulan Permissive Software License, Version 2）。

```
SPDX-License-Identifier: MulanPSL-2.0
Copyright (c) 2026 竹影清风 (FirTeam)
```

- 许可证全文见仓库根目录 [`LICENSE`](LICENSE)。中英文双语，两种文本具有同等法律效力，如有冲突以中文版为准。
- 这是**宽松型**许可证（性质接近 Apache-2.0，不是 copyleft）：允许商用、闭源修改、随 PE 镜像打包分发，只需保留版权声明、许可证副本与变更说明。
- 明确授予版权与专利许可；**不授予商标许可**（不得使用「竹影清风」「FirTeam」作为你自己产品的名称或标识）。
- 覆盖范围仅限本仓库代码。`res/font/` 的字体不随仓库分发；`Boot.ini` / `Desktop.ini` 指向的第三方工具（PENetwork、Dism++、DiskGenius、EasyRC、驱动总裁、HPM 等）各自遵守其原有许可。
