# ZYWindWinPEShell · 竹影清风PE启动核心

[English](README.md) | 简体中文

用 Rust 从零手写的 WinPE 图形外壳。它接过 explorer 的位置，在一颗 exe 里提供**启动加载界面 → 自绘桌面 → 任务栏 → 两级开始菜单 → 系统托盘与各类浮层**整套环境，并把「开机做什么」「桌面图标指向哪个程序」外置为同目录的 `.ini`。

基于 `iced 0.13` 的 `tiny-skia` 纯软件渲染，**不依赖显卡驱动、不依赖 VC 运行库、不依赖 PE 里有没有中文字体**（字体与品牌字标内嵌）。

竹影清风制作 · FirTeam 出品 · 许可证：[Apache License 2.0](LICENSE)

## 目录

- [它能解决什么问题](#它能解决什么问题)
- [功能](#功能)
- [界面](#界面)
- [外置接口](#外置接口)
- [环境变量与日志](#环境变量与日志)
- [源码结构](#源码结构)
- [编译与测试](#编译与测试)
- [部署到 WinPE](#部署到-winpe)
- [已知限制](#已知限制)
- [FAQ](#faq)
- [声明 & 许可证](#声明--许可证)

---

## 它能解决什么问题

WinPE 本身只有一个命令行。想给它一个图形环境，通常是把 explorer 或第三方外壳拼进去，结果是风格不统一、配置散落在多个 ini、出问题只能猜。

ZYWindWinPEShell 是一套**单文件、全自绘、配置外置**的替代方案：

- 只有一个进程，进程内完成加载界面、桌面、任务栏、托盘、WiFi、音量、输入法、日历；
- 界面图标全部是 canvas 矢量绘制，不依赖图标字体与 shell32 图标资源；
- 开机流程、桌面图标目标、外置工具加载全部由 ini 驱动，改配置不用重编译；
- 某一步或某条命令失败只标红该行并继续，不会白屏或卡死。

---

## 功能

- **启动加载界面**：参考 EasyU 的深灰纵向步骤列表，显示 `Boot.ini` 的全部步骤；居中标题左侧配启发式流程图标（齿轮 / 扳手 / 芯片），最左侧显示状态标记（执行中为旋转圆环、完成绿色对勾、失败红色叉），当前步骤标题高亮。当前步骤下方固定一行高度并居中显示命令：成功变绿、失败变红，切换命令时上下滚动，长命令折行后逐行上下滚动；步骤过多或分辨率较矮时列表整体上下滚动自动跟随当前步骤，底部为标准版权信息，所有尺寸分辨率自适应。
- **自绘桌面**：无边框全屏窗口 + DPI 感知；左侧 9 个固定矢量桌面图标，采用 Windows 实测网格（逻辑格子节距 76×98.67 px、矢量图标 40 px、名称 11.5 px 且最多两行均分并逐行居中）。网格按列优先从上往下填充：先把当前列尽量填满，确实放不下才换下一列；临近一整行放不下时纵向节距会在 94–98.67 逻辑像素内轻微压缩，避免下方还有空隙就提前排到第二列。每个图标启动的程序由 `Desktop.ini` 序号关联。
- **硬件面板（右上角）**：处理器型号与核心数、主板型号 / 厂商 / 固件 / 启动方式、内存总量与每条插槽 SMBIOS 信息、硬盘型号 / 容量 / 分区表 / 类别；全部走 Win32 注册表、SMBIOS、`DeviceIoControl`（不用 WMI）。含 10 套强调色板、署名与 Breeze10 `Go →` 入口。
- **任务栏**：开始按钮 + 运行中程序按钮（提取真实 exe 图标，左键切换 / 最小化 / 置前，右键 `WM_CLOSE` 关闭）；高度在 480–1440 逻辑屏高范围内保持正常 44px（低分辨率不再缩小），4K 逻辑屏高（2160）平滑增到 52px，格子与图标等比派生。
- **任务栏右键菜单**：任务管理器、命令提示符（管理员）。
- **两级开始菜单**：纯白卡片、8px 圆角、1px 细线分隔。顶部品牌栏（PE Logo + 深绿渐变艺术字标「竹影清风PE维护系统」）；左侧图标轨道（切换主题 / 刷新系统 / 关机 / 重启）；分类列；工具列。悬停左轨按钮时胶囊动画展开显示完整名称（最上层不透明）；悬停分类时缓动展开该分类工具且切换分类不重播动画；打开 / 关闭 / 宽度变化 / Logo 呼吸完整动画。
- **系统托盘与浮层**：音量滑块 + 静音（只走 Core Audio `IAudioEndpointVolume`）；网络浮层内置自研 WiFi 中心（`wlanapi.dll` 扫描 → 选择 → 输密码 → 连接，四态结果、已保存网络、位置权限引导）；输入法列表（优先 TSF，回退 `ActivateKeyboardLayout`）；两行时钟 + 农历日历浮层；电池详情浮层。
- **主题**：10 套强调色（默认竹青），全局作用于图标、开始菜单高亮与控件；`RandomColor=1` 每次启动随机。
- **电源与刷新**：PE 内关机 / 重启优先 `wpeutil`（回退 `shutdown.exe`）；刷新系统给已打开的文件资源管理器窗口投递 `F5`。

---

## 界面

**桌面与硬件面板**

![主界面预览](Main-Preview.png)

**开始菜单**

![开始菜单预览](StartMenu-Preview.png)

---

## 外置接口

对 `src/*.rs` 全量通读后整理的全部配置接口。文件都放在 `ZYWBoot.exe` 同目录；缺少 `Boot.ini` / `Desktop.ini` 时首次运行会自动写出带注释的默认模板。`;` 或 `#` 开头的行是注释。

### 1. `Boot.ini` —— 启动流程

| 项 | 格式 / 含义 |
| --- | --- |
| `[Boot]` | `Title=<文本>` 加载界面标题；`RandomColor=1` 每次启动随机强调色（`0` = 固定默认）；`Wait=<毫秒>` 每个步骤结束后停顿（默认 200） |
| `[Steps]` | 每行 `键=步骤名` 注册一个步骤，**执行顺序即 `[Steps]` 中的行顺序**；`步骤名` 必须与下方 `[步骤名]` 节名一致（不区分大小写） |
| `Run=<命令行>` | 启动程序。相对路径按 PE 根（`X:\...`）补全，保留引号参数，`/x` `-x` `\x` 开头视为开关；`cmd` / `wpeutil` 解析到 `%SystemRoot%\System32`；`.cmd/.bat` 自动包 `cmd /c`。普通 GUI 程序启动即返回，不阻塞 |
| `7zextract=<压缩包>\|<目标目录>` | 内置 7z 解压（`sevenz-rust`，进程内同步阻塞）。两个路径相对 PE 根或写绝对路径（`D:\...`）；目标目录自动创建 |
| `CopyALLTools\|%search%="<目录>"\|CopyAll` | 遍历所有非网络盘根（含 PE 根）下该目录（如 `\BOOT\Tools`），把其中每个文件 / 子目录整树同步复制到 `X:\Tools\`，同名覆盖（阻塞） |
| `LoadWifiDrivers\|%search%="<目录>"\|LoadAll` | 在所有非网络盘根该目录下收集 `*.7z`，逐个用 `DrvIndex.exe -b` 加载 |
| `RunALLini=1`（旧写法 `LoadTools=1`） | 扫描所有非网络盘根目录深度 1 的 `*.ini`，按文件内出现的顺序执行其中任意节下的所有 `Run=` 行 |
| 顺序保证 | 步骤内动作严格按 Boot.ini 书写顺序执行；外部接口也可写成 `Run=7zextract=...` / `Run=CopyALLTools\|...`。复制与解压必须全部完成后才启动下一条命令；每条命令后固定间隔 1000 ms |

> 注：`LoadDrivers=` 当前源码**不解析**，请改用 `LoadWifiDrivers|...|LoadAll`。

### 2. `Desktop.ini` —— 桌面图标与 Breeze10

| 项 | 格式 / 含义 |
| --- | --- |
| `<序号>\|<exe 路径>` | 序号 1–9 对应内置桌面图标，指定点击时启动的程序；路径相对 PE 根或绝对路径，可带参数，含空格用引号包住 |
| `Breeze10\|<exe 路径>` | 命名 key（不是桌面图标）：硬件面板底部 `Go →` 按钮的后端程序 |
| 兜底 | 某序号缺失或被注释 → 走内置默认动作（智能搜索，找不到弹窗）；序号越界记警告并忽略；文件只在启动时读一次 |
| 内置图标顺序 | 1 我的电脑、2 竹影清风备份还原、3 引导修复、4 分区工具、5 Dism++、6 密码破解、7 浏览器、8 驱动总裁网卡版、9 更多工具 |

### 3. 外置驱动 ini —— 驱动总裁网卡版后端

查找顺序：`%ZYW_EXT_INI%` → `<PE 根>\Auto\ZYWBoot.ini` → `<PE 根>\ZYWBoot.ini` → `<PE 根>\Auto\DrvIndex.ini`。读取 `[Tools]` → `DrvIndexNet=<完整命令行>`；键不存在则回退到 `DrvIndex.exe`；ini 完全不存在时弹窗提示。

### 4. ZYWToolBox 导出接口 —— 开始菜单工具列表

| 项 | 格式 / 含义 |
| --- | --- |
| 调用方式 | `<工具箱.exe> export:<输出.json>`，同时传入环境变量 `ZYWPECORE_TOOLS=<Tools 目录>`；超时 30 秒，无控制台窗口 |
| 工具箱查找顺序 | `%ZYW_TOOLBOX_EXE%` → 开发源码 `dist\竹影清风PE工具合集.exe`、`target\x86_64-pc-windows-msvc\release\ZYWToolBox.exe`、`target\release\ZYWToolBox.exe`、源码根目录 `ZYWToolBox.exe` → PE 内还会查找 `<Tools>\竹影清风PE工具合集.exe` / `ZYWToolBox.exe` |
| JSON 格式 | `schema` 必须为 `"zytoolbox.apps.v1"`；`categories`: `[{index, name}]`；`apps`: `[{name, path, category_index, icon?, icon_base64?}]` |
| 图标 | 优先 `icon_base64`（`data:image/png;base64,...`），其次 `icon` 相对导出 JSON 的路径，再否则用自绘兜底图标 |
| 分组 | 无工具的分类被丢弃；存在其他分类时外壳会剔除 `全部` 分组（仅剩 `全部` 时保留）；缺少分类信息时全部工具兜底成单组 |

### 示例一：`Boot.ini`（发布版配置）

```ini
[Boot]
Title=正在加载竹影清风PE
RandomColor=1
Wait=200

[Steps]
1=初始化竹影清风PE
2=加载维护工具
3=加载外置驱动

[初始化竹影清风PE]
Run=Auto\DrvIndex.exe -h
Run=Auto\DrvIndex.exe -b "Auto\Drive\SRS.7z"
Run=Auto\Drive\drive.cmd
Run=net start AudioEndpointBuilder
Run=net start Audiosrv
Run=wpeutil InitializeNetwork
Run=Auto\PENetwork\PENetwork.exe /autostart
Run=Auto\Sogou\Sogou.exe

[加载维护工具]
Run=Tools\文件工具\Imagine\Imagine64.cmd
Run=Tools\文件工具\7-zip\7-zip.cmd

[加载外置驱动]
CopyALLTools|%search%="\BOOT\Tools"|CopyAll
7zextract=Tools\W11Drv\Drives.7z|Tools\WinDrv
Run=Tools\WinDrv\DrvInstaller.exe /S
;LoadWifiDrivers|%search%="\BOOT\DRIVERS"|LoadAll
;RunALLini=1
```

### 示例二：`Desktop.ini`（发布版配置）

```ini
1|Windows\竹影清风PE文件资源管理器.exe
2|Tools\备份还原\竹影清风备份还原.exe
3|Tools\系统维护\NT6引导修复.EXE
4|Tools\硬盘工具\DiskGenius.exe
5|Tools\备份还原\DISM++\DISM++X64.EXE
6|Tools\系统维护\NT密码修改.EXE
7|Tools\网络工具\360极速浏览器.EXE
8|Tools\W11Drv\WinDrv\DrvCeo.exe
9|Tools\竹影清风PE工具合集.exe
Breeze10|Tools\备份还原\竹影清风备份还原.exe
```

---

## 环境变量与日志

| 环境变量 | 作用 |
| --- | --- |
| `ZYW_PE_ROOT` | 强制指定 PE 根目录（覆盖自动推导） |
| `ZYW_FORCE_PE=1` | 开发机上强制以 PE 模式运行 |
| `ZYW_EXT_INI` | 显式指定外置驱动 ini 路径 |
| `ZYW_TOOLBOX_EXE` | 显式指定支持 `export:` 的工具箱 exe |
| `ZYWPECORE_TOOLS` | 覆盖工具箱扫描的 `Tools` 目录 |

PE 根推导顺序：`ZYW_PE_ROOT` → exe 所在目录或上级中含 `Auto` / `Tools` 的一级 → 盘根 → 开发机逐级向上找 `资源` / `Auto`。

日志：`<exe 同目录>\ZYWBoot.log`（运行期 `INFO/WARN/ERROR` 流水）；`X:\ZYWCore_StartLog.txt`（PE 内启动日志，非 PE 回退 exe 同级目录 / `%TEMP%`）。

---

## 源码结构

共 13,335 行 Rust（含 `build.rs`），34 个单元测试。

```
├─ Cargo.toml / Cargo.lock        # 依赖与发布档（静态 CRT 见 .cargo/config.toml）
├─ build.rs                       # 编译图标/版本/清单资源，检查内嵌字体
├─ build_core.bat                 # 编译脚本：[x64|x86] [release|debug]
├─ pe_compat_check.bat            # PE 运行环境自检（DLL / 字体 / 架构）
├─ 发布版配置文件/                  # 发布版 Boot.ini + Desktop.ini
├─ Main-Preview.png / StartMenu-Preview.png  # README 使用的真实界面截图
├─ res/                           # app.rc / app.ico / app.manifest / logo_128.rgba / wordmark.rgba
│  └─ font/                       # NotoSansSC-Regular.ttf + NotoSansSC-Bold.ttf（不入库，见 res/font/README.md）
└─ src/
   ├─ main.rs      (1352)   # 入口、App 状态、Message/update、订阅、窗口设置、调试窗口尺寸
   ├─ boot.rs       (704)   # 启动加载界面（步骤图标/勾叉/执行中圆环、命令变色与上下滚动）
   ├─ ui.rs        (2975)   # 桌面 / 任务栏 / 开始菜单 / 浮层
   ├─ icons.rs      (797)   # 矢量图标库（24×24 描边风格，canvas 路径）
   ├─ sys.rs       (2459)   # 路径、进程、音量、网络、输入法、窗口枚举、COM、日志、电源
   ├─ tools.rs     (1396)   # Boot.ini / Desktop.ini 解析、动作、外置接口、7z 解压
   ├─ tool_list.rs  (376)   # ZYWToolBox export: 调用与 JSON 解析
   ├─ wifi.rs      (1274)   # wlanapi 扫描 / 连接 / 因特网探测
   ├─ hw.rs         (542)   # 注册表 + SMBIOS + DeviceIoControl 硬件探测
   ├─ theme.rs      (377)   # 配色、10 套强调色、布局常量、BarMetrics、MenuMetrics
   ├─ calendar.rs   (383)   # 公历 / 农历 / 节气 / 节日计算
   ├─ lunar_table.rs(227)   # 农历数据表
   ├─ layout.rs     (289)   # Windows 实测桌面网格布局与名称拆行
   └─ fonts.rs       (71)   # 内嵌字体注册
```

---

## 编译与测试

需要 Rust stable（MSVC 工具链）与 Windows SDK（`rc.exe` 编译资源；缺失时自动跳过并给出警告）。

**编译前**把两套 Noto Sans SC 字体放到下列位置（字体文件不入库）：

```
res/font/NotoSansSC-Regular.ttf  Regular，family 名 "Noto Sans SC"，约 8.5 MB
res/font/NotoSansSC-Bold.ttf     Bold，family 名 "Noto Sans SC"，weight=700，约 8.7 MB
```

缺少任意一份 `build.rs` 会提前报错并说明放置方法；生成细节见 [`res/font/README.md`](res/font/README.md)。

```bat
build_core.bat              :: 默认 x64 release
build_core.bat x86          :: 32 位
build_core.bat x64 debug    :: 调试版
```

或手动：

```bat
cargo build --release
cargo test
```

发布版 exe 约 35.6 MB（其中约 27 MB 为两套内嵌字体）。

### 调试窗口尺寸

要看不同逻辑分辨率下的界面表现，可用 `--size 宽x高` 启动，或设置环境变量 `ZYW_DEBUG_SIZE`。调试窗口带标题栏、可拖动边缘缩放，标题实时显示当前客户区尺寸，拖动时桌面图标和布局同步刷新：

```bat
ZYWBoot.exe --size 1366x768
ZYWBoot.exe --size=800x600
set ZYW_DEBUG_SIZE=1024x768 && ZYWBoot.exe
```

不传这些参数时仍是原来的无边框全屏桌面。

**34 个单元测试**：`layout.rs`（5）不同分辨率保持固定 Windows 网格指标、五种分辨率按实时任务栏高度重排、列优先向下填满、名称两行均分、格子不越界与图标居中；`theme.rs`（2）任务栏高度曲线、开始菜单缩放与紧凑高度；`main.rs`（2）`--size` 参数解析、界面缩放钳制（低分辨率缩小且普通/高分屏不放大）；`tools.rs`（8）路径分词、外部接口解析、7z 指令解析、7z 往返解压、Boot.ini 动作顺序、桌面表/模板一致；`wifi.rs`（5）wlanapi 结构体布局与 0 网卡安全切片；`calendar.rs`（5）公历/农历/节气/日历网格；`tool_list.rs`（4）导出 JSON 解析；`icons.rs`（2）分类图标匹配；`boot.rs`（1）步骤图标启发式匹配。

---

## 部署到 WinPE

1. 把 `ZYWBoot.exe`、`发布版配置文件/Boot.ini`、`发布版配置文件/Desktop.ini` 放到同一目录（通常 `X:\Windows\`，配置从 exe 同目录读取）；
2. 在 `PECMD.INI` / `winpeshl.ini` 的 shell 阶段启动 `ZYWBoot.exe` 替代 explorer；
3. 按实际 PE 布局修改 `Boot.ini` / `Desktop.ini` 路径（相对 PE 根推导，不写死盘符）；
4. 把支持 `export:` 的 ZYWToolBox 放到 `Tools\` 下，开始菜单自动读取分类与工具。

---

## 已知限制

- 仅支持 Windows / WinPE；x64 为主，x86 可编译但未充分实测。
- WiFi 连接依赖系统 `wlanapi.dll` 导出完整；精简 PE 可能只能看列表。
- 桌面图标固定 9 个；网格复刻 Windows 资源管理器实测指标（76×98.67 px 节距、40 px 矢量图标、11.5 px 两行居中名称、列优先向下填满），但不支持拖拽排序。
- 主题仅切换强调色，无整套浅色/深色皮肤。
- 未做单实例保护，重复启动会出现两个外壳进程。
- `7zextract` 为整包同步解压，超大压缩包会多等待一段时间。

---

## FAQ

**汉字显示成方块？** iced 0.13 不加载系统字体，本项目内嵌 Noto Sans SC 正体与真 Bold 面（`res/font/NotoSansSC-Regular.ttf` / `NotoSansSC-Bold.ttf`）。自行替换字体时必须同名并提供真正的 Bold 面。

**WiFi 扫不出列表，提示位置服务已关闭？** Windows 10 1903 起扫描周边 WiFi 需要位置权限；面板会说明原因、提供「打开位置设置」入口，并退回已保存的网络供先连旧网络。

**调完音量整机没声音？** 本项目只写 Core Audio 主音量，不碰 waveOut。PE 默认不启动音频服务，需要 `net start AudioEndpointBuilder` + `net start Audiosrv`（发布版 Boot.ini 已包含）；服务缺失时音量浮层会明确提示 Core Audio 不可用。

**双击 exe 没反应？** 先看 `<exe 同目录>\ZYWBoot.log` 与 `X:\ZYWCore_StartLog.txt`。历史上最常见的原因是主线程 COM 被初始化为 MTA 导致 winit panic；请勿在主线程调用 `CoInitializeEx(COINIT_MULTITHREADED)`。

**Boot.ini 写错了会怎样？** 缺 `[Steps]` 直接进桌面；节名对不上跳过该步；某条命令失败只标红该行并记日志，不会白屏或卡住。

---

## 声明 & 许可证

本项目是竹影清风 PE 的配套外壳，仅用于系统维护与 PE 环境。仓库不包含 PENetwork、Dism++、DiskGenius、EasyRC、驱动总裁、HPM 等第三方工具本体，请自行准备并在配置中指向实际路径。`res/font/` 下的字体为 Noto Sans SC（SIL Open Font License 1.1），字体文件不随仓库分发。

本项目采用 **Apache License 2.0** —— Copyright 2026 竹影清风。许可证以仓库根目录 [`LICENSE`](LICENSE) 文件为准；如有不一致，以仓库中的 `LICENSE` 为准。