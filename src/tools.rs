// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  tools.rs - 工具发现 / 启动动作 / 加载流程
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  · 桌面 / 任务栏 / 开始菜单的「图标 → 动作」映射
 *  · 根据 PE 根目录把动作解析成具体的命令行（找不到就报缺）
 *  · 九个加载步骤（加载界面用），后台线程跑，失败不中断
 *  · 外置驱动加载 / 外置工具加载 / 命令行 ini
 ******************************************************************************/

use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

use crate::icons::Icon;
use crate::sys;

/* ============================ 动作 ============================ */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Action {
    FileManager,    // 我的电脑
    Backup,         // 竹影清风备份还原
    BootFix,        // 引导修复  (EasyRC.exe /FixAllBoot)
    Partition,      // 分区工具  (DiskGenius)
    Dism,           // Dism++
    Key,            // 密码破解
    Browser,        // 浏览器    (360浏览器)
    DriverChief,    // 驱动总裁网卡版 / 驱动总裁（外置 ini 控制）
    MoreTools,      // 更多工具  (竹影清风PE工具合集)
    ThemeMenu,      // 切换主题（界面动作，不启动程序）
    Refresh,        // 刷新系统（重启外壳）
    Network,        // 网络管理  (PENetwork)
    Breeze,         // Breeze10（真实程序由 Desktop.ini 第 11 行控制）
    Module,         // 模块管理  (HPM)
    Quit,           // 退出
    Shutdown,       // 关机（wpeutil shutdown / shutdown.exe，见 sys::power_off）
    Reboot,         // 重启（wpeutil reboot / shutdown.exe，见 sys::reboot）
}

/* 解析结果：要么能启动，要么缺东西（交给界面弹窗） */
pub enum Launch {
    Run(String),
    Shell(String, String),
    Missing(&'static str),
}

/* ============================ 桌面图标（外置 Desktop.ini 驱动） ============================
 * 用户需求（定稿）：Desktop.ini 只有一个功能 —— 关联「桌面快捷方式 → 真实 exe 路径」。
 * 桌面图标本身（名字/图标/顺序）由程序内置固定 11 个（BUILTIN_DESKTOP，序号 1~11），
 * ini 只决定每个序号启动哪个真实程序。
 *
 * Desktop.ini 格式（每行一条）：
 *   ; 分号或 # 开头是注释，空行忽略
 *   桌面图标序号|真实exe路径
 *
 *   · 路径相对 PE 根（X:\）自动补全为绝对路径，也可写绝对路径；可带参数，
 *     带空格的路径用引号包住（解析规则与 Boot.ini 的 Run= 完全一致）。
 *   · 某序号没有对应行（或该行被注释）→ 该图标走内置默认动作（智能搜索，找不到弹窗提示）。
 *
 * 例：
 *   5|Tools\备份还原\DISM++\DISM++X64.EXE
 *   10|Auto\PENetwork\PENetwork.exe
 *   Breeze10|Tools\Breeze10\Breeze10.exe   ← 右上角小工具 Go 按钮的后端（命名 key）
 */

/* 桌面图标项（从 Desktop.ini 解析而来） */
pub struct DesktopItem {
    pub name: String,  // 显示名
    pub target: String, // 命令行（已按 = / @ 规则解析成实际命令行）
    pub icon: Icon,    // 图标
    /// 点击时如果 target 为空、且能映射到一个内置 Action，就用这个
    pub action: Option<Action>,
}

/// Desktop.ini 路径：与 exe 同目录
pub fn desktop_ini_path() -> PathBuf {
    sys::exe_dir().join("Desktop.ini")
}

/// Breeze10 的 Go 按钮后端（Desktop.ini 里「Breeze10|真实exe路径」解析结果）。
/// load_desktop_items 时刷新；None = 没配置（Go 走智能搜索/弹窗提示）。
static BREEZE_LINE: std::sync::Mutex<Option<String>> = std::sync::Mutex::new(None);

pub fn breeze_cmd() -> Option<String> {
    BREEZE_LINE.lock().unwrap().clone()
}

/// 缺省 Desktop.ini 模板（仅当同目录没有时写出）。路径取自标准 PE 布局实测。
const DEFAULT_DESKTOP_INI: &str = r#"; 竹影清风PE 桌面图标关联配置
; 只有这一个功能：桌面图标序号 → 真实 exe 路径。
; 内置桌面图标（序号固定，名字/图标由程序决定）：
;   1=我的电脑            2=竹影清风备份还原  3=引导修复
;   4=分区工具            5=Dism++            6=密码破解
;   7=浏览器              8=驱动总裁网卡版    9=更多工具
; （网络管理在托盘网络菜单里；Breeze10 只保留右上角小工具的 Go 按钮）
; 格式：桌面图标序号|真实exe路径
;   路径相对 PE 根自动补全（也可写绝对路径），可带参数，含空格的路径用引号包住。
;   某行行首加分号注释掉 = 该图标恢复内置默认动作（智能搜索）。
; Breeze10 的 Go 按钮后端（非桌面图标，用名字做 key）：
;   Breeze10|真实exe路径
; 改完保存，重启外壳（或开始菜单「刷新系统」）生效。

1|Windows\竹影清风PE文件资源管理器.exe
2|Tools\备份还原\竹影清风备份还原.exe
3|Tools\备份还原\EaasyRC\EasyRCV3.exe
4|Tools\硬盘工具\DiskGenius.exe
5|Tools\备份还原\DISM++\DISM++X64.EXE
6|Tools\系统维护\NTPWEDIT.EXE
7|Tools\网络工具\360浏览器.EXE
8|Auto\DrvIndex.exe
9|Tools\竹影清风PE工具合集.exe
Breeze10|Tools\Breeze10\Breeze10.exe
"#;

/// 内置桌面图标表：序号（1 起）→ (显示名, 图标, 无 ini 关联时的默认动作)。
/// 名字/图标/顺序由程序固定；Desktop.ini 只改「启动哪个 exe」。
const BUILTIN_DESKTOP: &[(&str, Icon, Action)] = &[
    ("我的电脑",         Icon::Pc,       Action::FileManager),
    ("竹影清风备份还原", Icon::Backup,   Action::Backup),
    ("引导修复",         Icon::BootFix,  Action::BootFix),
    ("分区工具",         Icon::Partition, Action::Partition),
    ("Dism++",           Icon::Dism,     Action::Dism),
    ("密码破解",         Icon::Key,      Action::Key),
    ("浏览器",           Icon::Browser,  Action::Browser),
    ("驱动总裁网卡版",   Icon::Driver,   Action::DriverChief),
    ("更多工具",         Icon::More,     Action::MoreTools),
];

/// 读取 Desktop.ini → 桌面图标列表（固定按内置顺序输出，个数 = BUILTIN_DESKTOP.len()）。
/// ini 只提供「序号 → 真实 exe」关联；没有关联的序号走内置默认动作。
pub fn load_desktop_items() -> Vec<DesktopItem> {
    let path = desktop_ini_path();
    if !path.exists() {
        if let Err(e) = std::fs::write(&path, DEFAULT_DESKTOP_INI) {
            sys::log("WARN", &format!("写默认 Desktop.ini 失败: {}", e));
        } else {
            sys::log("INFO", &format!("已写出默认 Desktop.ini: {}", path.display()));
        }
    }

    // 序号(1 起) → exe 路径行；另有命名 key（如 Breeze10）供非桌面图标的按钮取后端
    let mut assoc: std::collections::BTreeMap<usize, String> = Default::default();
    let mut named: std::collections::BTreeMap<String, String> = Default::default();
    match std::fs::read_to_string(&path) {
        Ok(txt) => {
            for line in txt.lines() {
                let line = line.trim();
                if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
                    continue;
                }
                let (a, b) = match line.split_once('|') {
                    Some(x) => x,
                    None => continue,
                };
                let p = b.trim();
                if p.is_empty() {
                    continue;
                }
                match a.trim().parse::<usize>() {
                    Ok(n) if n >= 1 && n <= BUILTIN_DESKTOP.len() => {
                        assoc.insert(n, p.to_string());
                    }
                    _ => {
                        // 命名 key：Breeze10|真实exe路径（右上角 Go 按钮的后端）
                        let key = a.trim().to_ascii_lowercase();
                        if key == "breeze10" {
                            named.insert(key, p.to_string());
                        } else {
                            sys::log("WARN", &format!("Desktop.ini: 忽略无效序号行「{}」", line));
                        }
                    }
                }
            }
        }
        Err(e) => sys::log("WARN", &format!("读 Desktop.ini 失败: {}（全部走内置默认动作）", e)),
    }
    // 保存命名行，供 breeze_cmd() 取用（Go 按钮的后端真实程序）
    if let Some(cmd) = named.get("breeze10") {
        *BREEZE_LINE.lock().unwrap() = Some(resolve_pe_cmd(cmd));
    } else {
        *BREEZE_LINE.lock().unwrap() = None;
    }

    let out: Vec<DesktopItem> = BUILTIN_DESKTOP
        .iter()
        .enumerate()
        .map(|(i, (name, icon, action))| {
            let idx = i + 1;
            match assoc.remove(&idx) {
                Some(raw) => DesktopItem {
                    name: name.to_string(),
                    target: resolve_pe_cmd(&raw),
                    icon: *icon,
                    action: None,
                },
                None => DesktopItem {
                    name: name.to_string(),
                    target: String::new(),
                    icon: *icon,
                    action: Some(*action),
                },
            }
        })
        .collect();

    let linked = out.iter().filter(|it| !it.target.is_empty()).count();
    sys::log(
        "INFO",
        &format!(
            "Desktop.ini 关联 {}/{} 个桌面图标 → 真实 exe，其余走内置默认动作",
            linked,
            out.len()
        ),
    );
    out
}

/* ============================ 开始菜单 ============================ */
/// 开始菜单左列（纯图标条）。用户定稿：只保留 4 项，
/// 「我的电脑 / 所有工具 / 驱动总裁 / 网络管理 / 模块管理」全部移除
/// （桌面图标与工具列已有入口），「退出」拆成「关机」「重启」。
pub fn start_items() -> &'static [(Icon, &'static str, Action)] {
    &[
        (Icon::Palette, "切换主题", Action::ThemeMenu),
        (Icon::Refresh, "刷新系统", Action::Refresh),
        (Icon::Power,   "关机",     Action::Shutdown),
        (Icon::Restart, "重启",     Action::Reboot),
    ]
}

/* ============================ 工具搜索根目录 ============================ */
/// 综合 PE 根、Auto、Tools，以及开发机的常见布局，给出一组要搜的目录。
fn search_roots() -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = vec![sys::pe_root(), sys::pe_path("Tools"), sys::pe_path("Auto")];
    if let Some(p) = sys::pe_root().parent() {
        if !v.iter().any(|x| x == p) {
            v.push(p.to_path_buf());
        }
    }
    // 开发机：本程序在 竹影清风PE\竹影清风PE启动核心\target\release，
    // 祖父目录就是 竹影清风PE，下面有 Tools / 资源\Auto
    let ed = sys::exe_dir();
    if let Some(gp) = ed.parent().and_then(|p| p.parent()) {
        for sub in ["Tools", "资源", "资源\\Auto", "竹影清风PE文件资源管理器"] {
            let cand = gp.join(sub);
            if cand.is_dir() && !v.contains(&cand) {
                v.push(cand);
            }
        }
    }
    v.retain(|p| p.is_dir());
    v
}

/* ============================ 按关键字找一个 exe ============================ */
pub fn find_exe(keywords: &[&str]) -> Option<PathBuf> {
    let kws: Vec<String> = keywords.iter().map(|s| s.to_lowercase()).collect();
    for root in search_roots() {
        let files = sys::collect_files(&root, ".exe", 4, 240);
        for f in files {
            let stem = f
                .file_stem()
                .map(|s| s.to_string_lossy().to_ascii_lowercase())
                .unwrap_or_default();
            if kws.iter().any(|k| stem.contains(k.as_str())) {
                return Some(f);
            }
        }
    }
    None
}

fn drvindex_exe() -> Option<PathBuf> {
    // 首选 Auto 目录下的 DrvIndex.exe（驱动总裁）
    let a = sys::pe_path("Auto\\DrvIndex.exe");
    if a.exists() {
        return Some(a);
    }
    let b = sys::pe_path("Auto\\drive\\DrvIndex.exe");
    if b.exists() {
        return Some(b);
    }
    find_exe(&["drvindex", "驱动总裁"])
}

fn file_manager_exe() -> Option<PathBuf> {
    find_exe(&["文件资源管理器", "文件管理", "zywpefile"])
}

/* 外置 ini：控制「驱动总裁网卡版」的启动方式 */
fn external_ini_path() -> Option<PathBuf> {
    if let Ok(e) = std::env::var("ZYW_EXT_INI") {
        let p = PathBuf::from(e);
        if p.exists() {
            return Some(p);
        }
    }
    for rel in ["Auto\\ZYWBoot.ini", "ZYWBoot.ini", "Auto\\DrvIndex.ini"] {
        let p = sys::pe_path(rel);
        if p.exists() {
            return Some(p);
        }
    }
    None
}

fn read_ini_key(path: &Path, section: &str, key: &str) -> Option<String> {
    let txt = std::fs::read_to_string(path).ok()?;
    let mut cur = String::new();
    for line in txt.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            cur = line[1..line.len() - 1].to_string();
        } else if let Some((k, v)) = line.split_once('=') {
            if cur.eq_ignore_ascii_case(section) && k.trim().eq_ignore_ascii_case(key) {
                return Some(v.trim().to_string());
            }
        }
    }
    None
}

/* ============================ 解析动作 → 启动 ============================ */
pub fn resolve(action: Action) -> Launch {
    match action {
        Action::FileManager => match file_manager_exe() {
            Some(exe) => Launch::Run(sys::cmdline(&exe, "")),
            None => Launch::Missing("竹影清风文件管理器（未找到可执行文件）"),
        },
        Action::Backup => match find_exe(&["备份", "backup", "dism"]).or_else(|| Some(sys::pe_path("Tools"))) {
            Some(p) if p.is_file() => Launch::Run(sys::cmdline(&p, "")),
            Some(p) => Launch::Shell(p.to_string_lossy().to_string(), String::new()),
            None => Launch::Missing("竹影清风备份还原（未找到）"),
        },
        Action::BootFix => {
            let exe = sys::pe_path("Auto\\EasyRC.exe");
            if exe.exists() {
                Launch::Run(sys::cmdline(&exe, "/FixAllBoot"))
            } else {
                Launch::Missing("引导修复 EasyRC.exe（未找到，请检查外置工具）")
            }
        }
        Action::Partition => match find_exe(&["diskgenius", "分区", "partition"]) {
            Some(exe) => Launch::Run(sys::cmdline(&exe, "")),
            None => Launch::Missing("分区工具 DiskGenius（未找到）"),
        },
        Action::Dism => match find_exe(&["dism", "dism++"]) {
            Some(exe) => Launch::Run(sys::cmdline(&exe, "")),
            None => Launch::Missing("Dism++（未找到）"),
        },
        Action::Key => match find_exe(&["密码", "password", "pcunlocker", "ntpw"]) {
            Some(exe) => Launch::Run(sys::cmdline(&exe, "")),
            None => Launch::Missing("密码破解工具（未找到）"),
        },
        Action::Browser => match find_exe(&["360", "浏览器", "browser", "chrome", "edge"]) {
            Some(exe) => Launch::Run(sys::cmdline(&exe, "")),
            None => Launch::Missing("浏览器（未找到）"),
        },
        Action::DriverChief => {
            // 由外置 ini 控制：ini 在 → 读里面命令；ini 消失 → 报错弹窗
            match external_ini_path() {
                Some(ini) => {
                    if let Some(line) = read_ini_key(&ini, "Tools", "DrvIndexNet") {
                        if !line.trim().is_empty() {
                            return Launch::Run(line.trim().to_string());
                        }
                    }
                    match drvindex_exe() {
                        Some(exe) => Launch::Run(sys::cmdline(&exe, "")),
                        None => Launch::Missing("请检查外置工具是否存在（驱动总裁未找到）"),
                    }
                }
                None => Launch::Missing("请检查外置工具是否存在（外置 ini 已消失）"),
            }
        }
        Action::MoreTools => match find_exe(&["工具合集", "工具箱", "toolbox", "zywpe"]) {
            Some(exe) => Launch::Run(sys::cmdline(&exe, "")),
            None => Launch::Missing("竹影清风PE工具合集（未找到）"),
        },
        Action::Network => {
            // PENetwork 在 Auto 下是**文件夹** Auto\PENetwork\PENetwork.exe
            // （老代码写成 Auto\PENetwork.exe，实际不存在 → 托盘「网络管理」点了永远弹未找到）
            let exe = sys::pe_path("Auto\\PENetwork\\PENetwork.exe");
            if exe.exists() {
                Launch::Run(sys::cmdline(&exe, ""))
            } else {
                Launch::Missing("网络管理 PENetwork.exe（未找到 Auto\\PENetwork\\PENetwork.exe）")
            }
        }
        Action::Module => {
            // HPM 模块管理：Auto\HPM 下的管理器（没有 HPM.exe，实际是 HPMMGR.exe）。
            // 优先精确取 HPMMGR.exe，取不到再退化为该目录里第一个 exe。
            let dir = sys::pe_path("Auto\\HPM");
            let mgr = dir.join("HPMMGR.exe");
            if mgr.exists() {
                Launch::Run(sys::cmdline(&mgr, ""))
            } else {
                let files = sys::collect_files(&dir, ".exe", 2, 30);
                if let Some(exe) = files.into_iter().next() {
                    Launch::Run(sys::cmdline(&exe, ""))
                } else if dir.is_dir() {
                    Launch::Shell(dir.to_string_lossy().to_string(), String::new())
                } else {
                    Launch::Missing("模块管理 HPM（未找到 Auto\\HPM）")
                }
            }
        }
        Action::Breeze => {
            // Breeze10：真实程序由 Desktop.ini 的「Breeze10|真实exe路径」行控制。
            // 没配置时智能搜索，再找不到就提示去 Desktop.ini 配置。
            if let Some(cmd) = breeze_cmd() {
                return Launch::Run(cmd);
            }
            match find_exe(&["breeze", "轻风"]) {
                Some(exe) => Launch::Run(sys::cmdline(&exe, "")),
                None => Launch::Missing(
                    "Breeze10（未找到；请在 Desktop.ini 加一行「Breeze10|Breeze10真实程序路径」）",
                ),
            }
        }
        Action::ThemeMenu | Action::Refresh | Action::Quit | Action::Shutdown | Action::Reboot => {
            Launch::Missing("")
        }
    }
}

/* ============================ 加载流程（全部由同目录 Boot.ini 驱动） ============================
 * 设计：启动界面「显示哪些步骤」和「实际跑哪些命令」全部写在 Boot.ini 里，
 * 程序只负责解析并执行，不写死任何步骤。调试时改 Boot.ini 即可，无需重编译。
 *
 * Boot.ini 格式：
 *   [Boot]
 *   Title=正在加载竹影清风PE      ; 加载界面标题
 *   RandomColor=1                ; 1=每次随机主题色，0=固定竹青
 *   Wait=200                     ; 每步之间的间隔(ms)
 *
 *   [Steps]                      ; 步骤顺序，key=序号，value=步骤名（同时是下方节名）
 *   1=加载内置驱动
 *   2=加载网络
 *   ...
 *
 *   [步骤名]                     ; 每个步骤一节，可含多行
 *   Run=Auto\DrvIndex.exe -h             ; 直接执行命令（相对 PE 根，自动解析为 X:\...）
 *   Run=Auto\Drive\drive.cmd
 *   LoadWifiDrivers|%search%="\BOOT\DRIVERS"|LoadAll ; 外部接口：跨盘搜目录加载 .7z 驱动包
 *   CopyALLTools|%search%="\BOOT\"|CopyAll           ; 外部接口：跨盘搜目录复制到 X:\Tools\
 *   RunALLini=1                          ; 全盘根目录深度1扫描 .ini，按其中 Run= 启动
 *   7zextract=Tools\W11Drv\Drives.7z|Tools\W11Drv\WinDrv
 *                                        ; 内置 7z 解压：压缩包路径|解压目标目录（相对 PE 根，也支持绝对路径）
 */

/// [Boot] 段配置
pub struct BootConfig {
    pub title: String,
    pub random_color: bool,
    pub wait_ms: u32,
}

/// 步骤里的一个动作（严格保持 Boot.ini 中的书写顺序）
pub enum StepAction {
    /// Run= 普通命令行
    Run(String),
    /// 外部接口行：LoadWifiDrivers|... / CopyALLTools|... / 7zextract=包|目录（阻塞执行到底）
    Ext(String),
    /// RunALLini=1（旧写法 LoadTools=1 兼容）
    RunAllIni,
}

/// 单个加载步骤（来自 Boot.ini）：名称 + 按书写顺序排列的动作
pub struct BootStepDef {
    pub name: String,
    pub actions: Vec<StepAction>,
}

/// Boot.ini 路径：与当前 exe 同一目录
pub fn boot_ini_path() -> PathBuf {
    sys::exe_dir().join("Boot.ini")
}

/// 缺省 Boot.ini 模板（与 启动界面功能.md 一致）。仅当同目录没有 Boot.ini 时写出，
/// 方便首次调试；已有则不动。
const DEFAULT_BOOT_INI: &str = r#"[Boot]
Title=正在加载竹影清风PE
RandomColor=1
Wait=200

[Steps]
1=加载内置驱动
2=加载网络
3=加载输入法
4=初始化竹影清风文件管理器
5=加载HPM
6=初始化桌面和任务栏
7=设置常用应用关联
8=加载外置网卡驱动
9=加载外置工具

[加载内置驱动]
Run=Auto\DrvIndex.exe -h
Run=Auto\DrvIndex.exe -b "Auto\Drive\SRS.7z"
Run=Auto\Drive\drive.cmd

[加载网络]
; 先初始化 WinPE 网络栈（拿 DHCP 地址），否则网卡没有 IP，浏览器/网络图标都是废的。
; 没有网卡时这条会失败，不影响后续步骤。
Run=wpeutil InitializeNetwork
; PENetwork 在 Auto 下是个**文件夹**（Auto\PENetwork\PENetwork.exe），
; 之前写成 Auto\PENetwork.exe（不存在）所以一直加载失败。
Run=Auto\PENetwork\PENetwork.exe /autostart

[加载输入法]
Run=Auto\Sogou\Sogou.exe

[初始化竹影清风文件管理器]
; 文件管理器没有后台/静默模式，开机自启会直接弹出一个窗口，所以这里默认不启动；
; 桌面「我的电脑」图标（见 Desktop.ini）会按需启动 Windows\竹影清风PE文件资源管理器.exe。
; 需要开机自启，把下行开头的分号去掉即可。
;Run=Windows\竹影清风PE文件资源管理器.exe

[加载HPM]
; Auto\HPM 下没有 HPM.exe，实际的管理器是 HPMMGR.exe
Run=Auto\HPM\HPMMGR.exe

[初始化桌面和任务栏]
; 本程序即桌面/任务栏外壳，无需启动外部程序

[设置常用应用关联]
Run=cmd /c assoc .wim=WimFile
Run=cmd /c assoc .esd=WimFile
Run=cmd /c assoc .vhd=VhdFile

[加载外置网卡驱动]
; 外部调用接口（去掉行首分号即启用）：
;   LoadWifiDrivers|%search%="\BOOT\DRIVERS"|LoadAll  遍历各盘根 \BOOT\DRIVERS，逐个 DrvIndex.exe -b 加载 .7z 驱动包
;   CopyALLTools|%search%="\BOOT\"|CopyAll            遍历各盘根 \BOOT\，把内容（整树）复制到 X:\Tools\
;LoadWifiDrivers|%search%="\BOOT\DRIVERS"|LoadAll

[加载外置工具]
;CopyALLTools|%search%="\BOOT\"|CopyAll
;7zextract=Tools\W11Drv\Drives.7z|Tools\W11Drv\WinDrv   内置 7z 解压：压缩包|目标目录（相对 PE 根）
RunALLini=1
"#;

/// 读取 [Boot] 段配置
pub fn boot_config() -> BootConfig {
    let path = boot_ini_path();
    let txt = std::fs::read_to_string(&path).unwrap_or_default();
    let mut title = "正在加载竹影清风PE".to_string();
    let mut random_color = true;
    let mut wait_ms = 200u32;
    let mut in_boot = false;
    for line in txt.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_boot = line.eq_ignore_ascii_case("[Boot]");
            continue;
        }
        if !in_boot {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            match k.trim().to_ascii_lowercase().as_str() {
                "title" => title = v.trim().to_string(),
                "randomcolor" => random_color = v.trim() == "1",
                "wait" => wait_ms = v.trim().parse().unwrap_or(200),
                _ => {}
            }
        }
    }
    BootConfig { title, random_color, wait_ms }
}

/// 解析 Boot.ini → 步骤列表（顺序即 [Steps] 里的序号）
pub fn load_boot_steps() -> Vec<BootStepDef> {
    let path = boot_ini_path();
    if !path.exists() {
        // 首次运行：写出缺省模板，方便后续调试
        if let Err(e) = std::fs::write(&path, DEFAULT_BOOT_INI) {
            sys::log("WARN", &format!("写默认 Boot.ini 失败: {}", e));
        } else {
            sys::log("INFO", &format!("已写出默认 Boot.ini: {}", path.display()));
        }
    }
    let txt = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    parse_boot_steps(&txt)
}

/// Boot.ini 文本 → 步骤列表。
/// 每节内的动作**严格按文件里的先后顺序**保存，执行时也严格按这个顺序一条条来：
/// CopyALLTools 复制完 → 7zextract 解压完 → 才会执行下一条 Run=。
fn parse_boot_steps(txt: &str) -> Vec<BootStepDef> {
    // 1) 先读 [Steps] 得到顺序 + 节名
    let mut order: Vec<String> = Vec::new();
    let mut in_steps = false;
    for line in txt.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_steps = line.eq_ignore_ascii_case("[Steps]");
            continue;
        }
        if !in_steps {
            continue;
        }
        if let Some((_, v)) = line.split_once('=') {
            let name = v.trim().to_string();
            if !name.is_empty() {
                order.push(name);
            }
        }
    }

    // 2) 逐节按书写顺序读 Run= / LoadWifiDrivers| / CopyALLTools| / 7zextract= / RunALLini=
    let mut steps: Vec<BootStepDef> = Vec::new();
    for name in order {
        let mut actions: Vec<StepAction> = Vec::new();
        let sec = format!("[{}]", name);
        let mut in_sec = false;
        for line in txt.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                in_sec = line.eq_ignore_ascii_case(&sec);
                continue;
            }
            if !in_sec {
                continue;
            }
            // 外部调用接口行：LoadWifiDrivers|... / CopyALLTools|... / 7zextract=包|目录
            if is_ext_cmd(line) {
                actions.push(StepAction::Ext(line.to_string()));
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                let k = k.trim().to_ascii_lowercase();
                let v = v.trim();
                if k == "run" && !v.is_empty() {
                    // Run= 后面挂外部接口（Run=CopyALLTools|... / Run=7zextract=...）也归一化成 Ext
                    if is_ext_cmd(v) {
                        actions.push(StepAction::Ext(v.to_string()));
                    } else {
                        actions.push(StepAction::Run(v.to_string()));
                    }
                } else if (k == "runallini" || k == "loadtools") && !v.is_empty() {
                    // RunALLini=1 是标准写法；LoadTools=1 是旧写法，仍然认识
                    if v == "1" {
                        actions.push(StepAction::RunAllIni);
                    }
                }
            }
        }
        steps.push(BootStepDef { name, actions });
    }
    steps
}

/// 单个加载步骤的状态（加载界面按此渲染「正在执行 / 等待执行」两个命令框）
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StepState {
    Pending, // 未开始
    Running, // 正在执行
    Done,    // 完成
    Failed,  // 失败（跳过，不阻断后续）
}

/// 加载界面的一行步骤：显示名 + 状态 + 本步全部命令（**显示文本，来自 Boot.ini**）
/// + 已执行条数。两个命令框显示的就是这里的真实命令行，不再有占位文案。
#[derive(Clone)]
pub struct BootStepUi {
    pub name: String,
    pub state: StepState,
    pub cmds: Vec<String>,
    pub done: usize, // 本步已执行完的命令条数（= 当前正在执行那条的下标）
}

/// 把一步的动作展开成「命令框」要显示的真实命令行。
/// 顺序与 exec_step 的执行顺序**严格一致**（= Boot.ini 里的书写顺序）。
pub fn step_display_cmds(step: &BootStepDef) -> Vec<String> {
    step.actions
        .iter()
        .map(|a| match a {
            StepAction::Run(s) => s.clone(),
            StepAction::Ext(s) => s.clone(),
            StepAction::RunAllIni => "扫描全盘根目录 *.ini 并按 Run= 启动".to_string(),
        })
        .collect()
}

pub enum BootMsg {
    Progress(f32, String),
    /// 更新某个步骤的状态（idx 从 0 开始，对应 Boot.ini 的 [Steps] 顺序）
    Step(usize, StepState),
    /// 更新某个步骤「已执行完的命令条数」（命令框按此显示当前 / 下一条命令）
    Cmd(usize, usize),
    Fail(String),
    Finished,
}

/* ============================ 按 Boot.ini 执行步骤 ============================ */
pub fn run_boot_steps(tx: Sender<BootMsg>) {
    sys::log("INFO", "==== 竹影清风PE 启动核心 开始加载（Boot.ini 驱动）====");
    let steps = load_boot_steps();
    if steps.is_empty() {
        sys::log("WARN", "未找到可用步骤，直接进桌面");
        let _ = tx.send(BootMsg::Progress(1.0, "加载完成".into()));
        let _ = tx.send(BootMsg::Finished);
        return;
    }
    let wait = boot_config().wait_ms;
    let total = steps.len();
    for (i, step) in steps.iter().enumerate() {
        let idx = i + 1;
        let _ = tx.send(BootMsg::Step(i, StepState::Running));
        let _ = tx.send(BootMsg::Cmd(i, 0));
        sys::log("INFO", &format!("[STEP {}/{}] {} 开始", idx, total, step.name));

        let ok = exec_step(step, &tx, i);

        if ok {
            let _ = tx.send(BootMsg::Step(i, StepState::Done));
            sys::log("INFO", &format!("[STEP {}/{}] {} 完成", idx, total, step.name));
        } else {
            let _ = tx.send(BootMsg::Step(i, StepState::Failed));
            sys::log("WARN", &format!("[STEP {}/{}] {} 失败/跳过", idx, total, step.name));
        }
        let _ = tx.send(BootMsg::Progress(idx as f32 / total as f32, step.name.clone()));
        std::thread::sleep(Duration::from_millis(wait as u64));
    }

    let _ = tx.send(BootMsg::Progress(1.0, "加载完成".into()));
    std::thread::sleep(Duration::from_millis(200));
    let _ = tx.send(BootMsg::Finished);
    sys::log("INFO", "==== 加载完成 ====");
}

/* ============================ 步骤执行（Run= / 外部接口 / RunALLini=） ============================ */
/// 执行一个步骤：严格按 Boot.ini 书写顺序逐个执行动作，返回是否全部成功。
/// **每一步同一时刻只做一件事**，并随时上报「已完成条数」，加载界面按此
/// 在步骤标题正下方竖排逐条打勾。每条命令执行完延时 1 秒再下一条
///（用户要求：必须让用户看清每条命令逐条加载、逐条打勾的过程）。
///
/// 阻塞保证：
///   · CopyALLTools（ext_copy_all）与 7zextract（exec_7z_extract）都是进程内
///     同步调用，函数返回 = 全部文件复制/解压完毕，之后才会进入下一条动作；
///   · Run= 普通命令为启动即返回，因此不会阻塞本身就在运行的 GUI（PENetwork 等），
///     但它一定是在它上面的复制/解压彻底完成后才被启动。
const CMD_DELAY_MS: u64 = 1000;

fn exec_step(step: &BootStepDef, tx: &Sender<BootMsg>, si: usize) -> bool {
    let mut ok = true;
    let mut n = 0usize; // 已执行完的命令条数
    let mut failed_at: Option<usize> = None;

    for action in &step.actions {
        let _ = tx.send(BootMsg::Cmd(si, n));
        let pass = match action {
            StepAction::Run(raw) => {
                let line = resolve_pe_cmd(raw);
                line.is_empty() || sys::run(&line)
            }
            StepAction::Ext(raw) => exec_ext_cmd(raw, tx),
            StepAction::RunAllIni => load_external_tools(tx),
        };
        if !pass {
            let what = match action {
                StepAction::Run(s) | StepAction::Ext(s) => s.clone(),
                StepAction::RunAllIni => "RunALLini".to_string(),
            };
            let _ = tx.send(BootMsg::Fail(format!("步骤[{}] 命令失败: {}", step.name, what)));
            ok = false;
            if failed_at.is_none() {
                failed_at = Some(n);
            }
        }
        n += 1;
        let _ = tx.send(BootMsg::Cmd(si, n));
        std::thread::sleep(Duration::from_millis(CMD_DELAY_MS));
    }

    // 有失败时把显示位置钉在**失败的那条**命令上（而不是最后一条）
    let _ = tx.send(BootMsg::Cmd(si, failed_at.unwrap_or(n)));
    ok
}

/// 把 Boot.ini 里的一条命令解析成可执行的命令行：
/// - 相对 PE 根的路径（如 Auto\X.exe）自动拼成 X:\Auto\X.exe 并加引号；
/// - 参数里的相对路径（如 "Auto\Drive\SRS.7z"）同样解析为绝对路径；
/// - 裸命令（cmd / assoc 等）保持原样；cmd 展开为 %SystemRoot%\System32\cmd.exe。
fn resolve_pe_cmd(line: &str) -> String {
    let line = line.trim();
    if line.is_empty() {
        return String::new();
    }
    let (first, rest) = split_first_token(line);
    let resolved = if first.eq_ignore_ascii_case("cmd") {
        format!("\"{}\\cmd.exe\"", sys::sys_dir())
    } else if first.eq_ignore_ascii_case("wpeutil") {
        // WinPE 网络栈初始化（wpeutil InitializeNetwork）依赖 System32 里的 wpeutil.exe，
        // 显式给出绝对路径，避免 CreateProcessW 的搜索路径在精简 PE 里找不到它。
        format!("\"{}\\wpeutil.exe\"", sys::sys_dir())
    } else if is_relative_path(&first) {
        format!("\"{}\"", sys::pe_path(&first).display())
    } else {
        first
    };
    let mut parts: Vec<String> = vec![resolved];
    for tok in tokenize_args(&rest) {
        let inner = tok.trim_matches('"').to_string();
        if inner.starts_with('-') {
            parts.push(tok);
        } else if is_relative_path(&inner) {
            parts.push(format!("\"{}\"", sys::pe_path(&inner).display()));
        } else {
            parts.push(tok);
        }
    }
    parts.join(" ")
}

/// 取命令行首个 token（处理引号包裹的可执行路径）
fn split_first_token(line: &str) -> (String, String) {
    if let Some(rest) = line.strip_prefix('"') {
        if let Some(i) = rest.find('"') {
            return (rest[..i].to_string(), rest[i + 1..].trim().to_string());
        }
        return (rest.to_string(), String::new());
    }
    match line.split_once(char::is_whitespace) {
        Some((a, b)) => (a.to_string(), b.trim().to_string()),
        None => (line.to_string(), String::new()),
    }
}

/// 把命令行参数拆成 token（保留引号内的整体，不被空格切断）
fn tokenize_args(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut q = false;
    for c in s.chars() {
        if c == '"' {
            cur.push(c);
            q = !q;
        } else if c.is_whitespace() && !q {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(c);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

/// 是否为「相对 PE 根的路径」：含路径分隔符且非绝对（无盘符冒号）
///
/// ⚠️ **只允许用于命令行的第 1 个 token（可执行文件）**。
/// 参数上**绝不能**用这个判断 —— 曾经的 bug：
///   `Auto\PENetwork.exe /autostart`
/// 的 `/autostart` 因为含 `/` 被判成相对路径，命令变成
///   `"X:\Auto\PENetwork.exe" "D:/autostart"`
/// 于是 PENetwork 启动失败 → 整个 PE 没网络（已由运行日志证实）。
/// 凡是**以 `/` 或 `-` 开头**的 token 一律是程序自己的开关参数，原样透传。
fn is_relative_path(s: &str) -> bool {
    if s.starts_with('/') || s.starts_with('-') || s.starts_with('\\') {
        return false;
    }
    (s.contains('\\') || s.contains('/')) && !s.chars().nth(1).map(|c| c == ':').unwrap_or(false)
}

/// 全盘根目录深度1扫描 .ini，按其中 Run= 命令行启动（外置工具加载）。
/// 没有发现任何 ini 不算失败（很多 PE 没有外置工具）。
fn load_external_tools(_tx: &Sender<BootMsg>) -> bool {
    let mut count = 0usize;
    for letter in sys::drive_letters() {
        if sys::drive_kind(&letter) == "网络盘" {
            continue;
        }
        let root = PathBuf::from(format!("{}\\", letter));
        let rd = match std::fs::read_dir(&root) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            let p = e.path();
            if !p.is_file() {
                continue;
            }
            let low = p.to_string_lossy().to_ascii_lowercase();
            if !low.ends_with(".ini") {
                continue;
            }
            for line in parse_ini_runs(&p) {
                count += 1;
                sys::run(&line);
            }
        }
    }
    sys::log("INFO", &format!("外置工具加载：共执行 {} 条命令", count));
    true
}

/// 解析一个 ini，返回所有 [任意节] 里的 Run= 命令行（兼容经典 PE 外置程序 ini）
fn parse_ini_runs(path: &Path) -> Vec<String> {
    let txt = match std::fs::read_to_string(path) {
        Ok(t) => t,
        Err(_) => return Vec::new(),
    };
    let mut out = Vec::new();
    for line in txt.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with(';') || line.starts_with('#') || line.starts_with('[') {
            continue;
        }
        if let Some((k, v)) = line.split_once('=') {
            if k.trim().eq_ignore_ascii_case("Run") {
                let v = v.trim();
                if !v.is_empty() {
                    out.push(v.to_string());
                }
            }
        }
    }
    out
}

/* ============================ 外部调用接口（两个动词） ============================
 * Boot.ini 里的一行（两种写法都支持：直接裸行，或挂在 Run= 后面）：
 *
 *   LoadWifiDrivers|%search%="\BOOT\DRIVERS"|LoadAll
 *     → 遍历各盘根 \BOOT\DRIVERS，把所有 .7z 驱动包逐个 DrvIndex.exe -b 加载（外置网卡驱动）。
 *
 *   CopyALLTools|%search%="\BOOT\"|CopyAll
 *     → 遍历各盘根 \BOOT\，把目录下每一项（文件/子目录整棵树）复制到 X:\Tools\（外置工具加载）。
 *
 * · %search%="目录"：要遍历搜索的目标目录名称，相对各盘根（含 PE 根），
 *   如 \BOOT\DRIVERS 会依次搜 X:\BOOT\DRIVERS、C:\BOOT\DRIVERS、D:\BOOT\DRIVERS…
 * · 模式由动词决定：LoadWifiDrivers→LoadAll，CopyALLTools→CopyAll；
 *   行尾再写 LoadAll/CopyAll 可以显式覆盖（旧写法 LoadWifiDrivers|...|CopyAll 也继续认）。
 */

fn is_ext_cmd(line: &str) -> bool {
    let up = line.trim().to_ascii_uppercase();
    up.starts_with("LOADWIFIDRIVERS|") || up.starts_with("COPYALLTOOLS|") || is_7z_extract_cmd(line)
}

/// 是否为内置 7z 解压指令：`7zextract=压缩包|目标目录`（`=` 两侧可有空格，不区分大小写）
fn is_7z_extract_cmd(line: &str) -> bool {
    let t = line.trim();
    let head = "7zextract";
    t.get(..head.len())
        .map_or(false, |p| p.eq_ignore_ascii_case(head))
        && t[head.len()..].trim_start().starts_with('=')
}

/// 解析 `7zextract=压缩包|目标目录` → (压缩包, 目标目录)；格式不对返回 None
fn parse_7z_extract(line: &str) -> Option<(String, String)> {
    let t = line.trim();
    if !is_7z_extract_cmd(t) {
        return None;
    }
    let val = t[t.find('=')? + 1..].trim();
    let (a, b) = val.split_once('|')?;
    let a = a.trim().trim_matches('"').trim();
    let b = b.trim().trim_matches('"').trim();
    if a.is_empty() || b.is_empty() {
        return None;
    }
    Some((a.to_string(), b.to_string()))
}

/// 解析外部调用接口行 → (搜索目录, 模式 "LoadAll"/"CopyAll")。
/// 模式优先取行尾显式参数，缺省由动词决定（LoadWifiDrivers=LoadAll / CopyALLTools=CopyAll）。
fn parse_ext_cmd(line: &str) -> Option<(String, &'static str)> {
    let up = line.trim().to_ascii_uppercase();
    let mut search: Option<String> = None;
    let mut mode: Option<&'static str> = None;
    for p in line.split('|').skip(1) {
        let p = p.trim();
        if let Some(v) = p
            .strip_prefix("%search%=")
            .or_else(|| p.strip_prefix("%SEARCH%="))
        {
            search = Some(v.trim().trim_matches('"').trim().to_string());
        } else if p.eq_ignore_ascii_case("LoadAll") {
            mode = Some("LoadAll");
        } else if p.eq_ignore_ascii_case("CopyAll") {
            mode = Some("CopyAll");
        }
    }
    let mode = mode.or_else(|| {
        if up.starts_with("LOADWIFIDRIVERS|") {
            Some("LoadAll")
        } else if up.starts_with("COPYALLTOOLS|") {
            Some("CopyAll")
        } else {
            None
        }
    })?;
    match search {
        Some(d) if !d.is_empty() => Some((d, mode)),
        _ => None,
    }
}

/// 执行一条外部调用接口命令
fn exec_ext_cmd(line: &str, tx: &Sender<BootMsg>) -> bool {
    if is_7z_extract_cmd(line) {
        return exec_7z_extract(line, tx);
    }
    let (dir, mode) = match parse_ext_cmd(line) {
        Some(x) => x,
        None => {
            let _ = tx.send(BootMsg::Fail(format!(
                "外部接口参数不对（要 %search%=\"目录\" 和 LoadAll/CopyAll）: {}",
                line
            )));
            return false;
        }
    };
    // 目录相对各盘根（含 PE 根）遍历搜索；\BOOT\X → X:\BOOT\X、D:\BOOT\X…
    let rel = dir.trim_start_matches(['\\', '/']).to_string();
    let mut dirs: Vec<PathBuf> = Vec::new();
    let pe = sys::pe_path(&rel);
    if pe.is_dir() {
        dirs.push(pe);
    }
    for letter in sys::drive_letters() {
        if sys::drive_kind(&letter) == "网络盘" {
            continue;
        }
        let cand = PathBuf::from(format!("{}\\{}", letter, rel));
        if cand.is_dir() && !dirs.contains(&cand) {
            dirs.push(cand);
        }
    }
    sys::log(
        "INFO",
        &format!(
            "外部接口 {} 目录={}，命中 {} 个位置",
            mode,
            dir,
            dirs.len()
        ),
    );
    match mode {
        "LoadAll" => ext_load_all(&dirs, &dir, tx),
        _ => ext_copy_all(&dirs, &dir, tx),
    }
}

/// 内置 7z 解压：`7zextract=压缩包|目标目录`
/// 路径相对 PE 根（X:\...），也支持带盘符的绝对路径。
fn exec_7z_extract(line: &str, tx: &Sender<BootMsg>) -> bool {
    let (arc, dst) = match parse_7z_extract(line) {
        Some(x) => x,
        None => {
            let _ = tx.send(BootMsg::Fail(format!(
                "7zextract 参数不对（要 压缩包|目标目录）: {}",
                line
            )));
            return false;
        }
    };
    let resolve = |p: &str| -> PathBuf {
        let abs = p.chars().nth(1).map(|c| c == ':').unwrap_or(false) || p.starts_with("\\\\");
        if abs {
            PathBuf::from(p)
        } else {
            sys::pe_path(p.trim_start_matches(['\\', '/']))
        }
    };
    let src = resolve(&arc);
    let dest = resolve(&dst);
    if !src.is_file() {
        let _ = tx.send(BootMsg::Fail(format!(
            "7z 解压失败：压缩包不存在 {}",
            src.display()
        )));
        sys::log("WARN", &format!("7z 解压失败：压缩包不存在 {}", src.display()));
        return false;
    }
    sys::log(
        "INFO",
        &format!("7z 解压开始: {} -> {}", src.display(), dest.display()),
    );
    let t0 = std::time::Instant::now();
    match sevenz_rust::decompress_file(&src, &dest) {
        Ok(()) => {
            sys::log(
                "INFO",
                &format!(
                    "7z 解压完成: {}（耗时 {}ms）",
                    dest.display(),
                    t0.elapsed().as_millis()
                ),
            );
            true
        }
        Err(e) => {
            let _ = tx.send(BootMsg::Fail(format!(
                "7z 解压失败 {}: {}",
                src.display(),
                e
            )));
            sys::log(
                "WARN",
                &format!("7z 解压失败 {}: {}", src.display(), e),
            );
            false
        }
    }
}

/// LoadAll：搜到的所有 .7z 驱动包逐个 DrvIndex.exe -b 加载
fn ext_load_all(dirs: &[PathBuf], label: &str, tx: &Sender<BootMsg>) -> bool {
    let drv = match drvindex_exe() {
        Some(d) => d,
        None => {
            let _ = tx.send(BootMsg::Fail(
                "驱动总裁 DrvIndex.exe 未找到，无法加载外置网卡驱动".into(),
            ));
            return false;
        }
    };
    let mut pkgs: Vec<PathBuf> = Vec::new();
    for d in dirs {
        pkgs.extend(sys::collect_files(d, ".7z", 3, 300));
    }
    if pkgs.is_empty() {
        sys::log("INFO", &format!("外部接口: {} 无 7z 驱动包（或目录不存在）", label));
        return true; // 没有驱动包不算失败
    }
    for p in &pkgs {
        sys::log("INFO", &format!("外置网卡驱动包: {}", p.display()));
    }
    let mut ok = true;
    for pkg in pkgs {
        if !sys::run(&sys::cmdline(&drv, &format!("-b \"{}\"", pkg.display()))) {
            let _ = tx.send(BootMsg::Fail(format!("外置网卡驱动加载失败: {}", pkg.display())));
            ok = false;
        }
    }
    sys::log("INFO", "LoadWifiDrivers LoadAll：外置网卡驱动加载结束");
    ok
}

/// CopyAll：把目录下每一项（文件/子目录整棵树）复制到 X:\Tools\ 下
fn ext_copy_all(dirs: &[PathBuf], label: &str, tx: &Sender<BootMsg>) -> bool {
    let tools = sys::pe_path("Tools");
    if let Err(e) = std::fs::create_dir_all(&tools) {
        let _ = tx.send(BootMsg::Fail(format!("创建 {} 失败: {}", tools.display(), e)));
        return false;
    }
    let mut count = 0usize;
    let mut ok = true;
    for d in dirs {
        let rd = match std::fs::read_dir(d) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            let src = e.path();
            let name = match src.file_name() {
                Some(n) => n.to_os_string(),
                None => continue,
            };
            let dst = tools.join(name);
            let r = if src.is_dir() {
                copy_dir_recursive(&src, &dst)
            } else {
                std::fs::copy(&src, &dst).map(|_| ())
            };
            match r {
                Ok(()) => {
                    count += 1;
                    sys::log("INFO", &format!("外置工具已复制: {} -> {}", src.display(), dst.display()));
                }
                Err(err) => {
                    let _ = tx.send(BootMsg::Fail(format!("复制失败 {}: {}", src.display(), err)));
                    ok = false;
                }
            }
        }
    }
    sys::log(
        "INFO",
        &format!("CopyALLTools CopyAll：共复制 {} 项到 {}（来源 {}）", count, tools.display(), label),
    );
    ok
}

/// 递归复制整个目录树（同名文件覆盖）
fn copy_dir_recursive(src: &Path, dst: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)? {
        let e = e?;
        let sp = e.path();
        let dp = dst.join(e.file_name());
        if sp.is_dir() {
            copy_dir_recursive(&sp, &dp)?;
        } else {
            std::fs::copy(&sp, &dp)?;
        }
    }
    Ok(())
}

/* ============================ 自检测试 ============================
 * cargo test 会跑。核心是锁死「斜杠参数不能被当路径」这个 bug：
 *   曾经 `Auto\PENetwork.exe /autostart` 里的 /autostart 被判成相对 PE 根路径，
 *   拼成 "D:/autostart"，PENetwork 启动失败 → 整个 PE 没网络。
 */
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slash_switch_is_not_a_relative_path() {
        // 回归测试：这些都必须是「开关参数」，不能解析成路径
        assert!(!is_relative_path("/autostart"));
        assert!(!is_relative_path("-h"));
        assert!(!is_relative_path("/s"));
        assert!(!is_relative_path("-b"));
        assert!(!is_relative_path(r"\\"));
        // 真正的相对路径仍然要能识别
        assert!(is_relative_path(r"Auto\PENetwork.exe"));
        assert!(is_relative_path("Auto/Drive/drive.cmd"));
        // 绝对路径不解析
        assert!(!is_relative_path(r"C:\Windows\notepad.exe"));
    }

    #[test]
    fn tokenize_keeps_quoted_args_whole() {
        let t = tokenize_args(r#"-b "Auto\Drive\SRS.7z" /autostart"#);
        assert_eq!(t, vec![r#"-b"#, r#""Auto\Drive\SRS.7z""#, "/autostart"]);
    }

    #[test]
    fn builtin_desktop_table_is_consistent() {
        // 内置桌面图标表：9 个、名字非空（网络管理/Breeze10 已移出桌面）
        assert_eq!(BUILTIN_DESKTOP.len(), 9);
        for (name, _, _) in BUILTIN_DESKTOP {
            assert!(!name.is_empty());
        }
    }

    #[test]
    fn default_desktop_ini_matches_builtin_count() {
        // 数字序号行必须给每个内置序号一条关联且不越界；命名 key 行（Breeze10）合法
        let mut n = 0;
        for line in DEFAULT_DESKTOP_INI.lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with(';') || line.starts_with('#') {
                continue;
            }
            let (a, b) = line.split_once('|').expect("模板行必须含 |");
            assert!(!b.trim().is_empty());
            match a.trim().parse::<usize>() {
                Ok(idx) => assert!((1..=BUILTIN_DESKTOP.len()).contains(&idx), "序号越界: {}", idx),
                Err(_) => {
                    let key = a.trim().to_ascii_lowercase();
                    assert_eq!(key, "breeze10", "未知的命名 key: {}", key);
                }
            }
            n += 1;
        }
        // 9 条序号行 + 1 条 Breeze10 命名行
        assert_eq!(n, BUILTIN_DESKTOP.len() + 1);
    }

    #[test]
    fn ext_cmd_recognition_and_parse() {
        // 两个动词、两种 ini 写法都要能识别
        assert!(is_ext_cmd(r#"LoadWifiDrivers|%search%="\BOOT\DRIVERS"|LoadAll"#));
        assert!(is_ext_cmd(r#"CopyALLTools|%search%="\BOOT\"|CopyAll"#));
        // 挂在 Run= 后面时，解析器存的是 Run= 的值（不含 Run= 前缀），值本身能识别
        assert!(!is_ext_cmd(r#"Run=LoadWifiDrivers|%search%="\BOOT\TOOLS"|CopyAll"#));
        assert!(is_ext_cmd("  copyalltools|%search%=\"X\"|CopyAll "));
        assert!(!is_ext_cmd("Run=Auto\\DrvIndex.exe -h"));

        // LoadWifiDrivers → 加载模式（行尾显式 LoadAll 也一致）
        let (d, m) = parse_ext_cmd(r#"LoadWifiDrivers|%search%="\BOOT\DRIVERS"|LoadAll"#).unwrap();
        assert_eq!(d, r"\BOOT\DRIVERS");
        assert_eq!(m, "LoadAll");
        // 动词隐含模式：行尾不写模式也行
        let (d, m) = parse_ext_cmd(r#"LoadWifiDrivers|%search%="\BOOT\DRIVERS""#).unwrap();
        assert_eq!(d, r"\BOOT\DRIVERS");
        assert_eq!(m, "LoadAll");
        // CopyALLTools → 复制模式（\BOOT\ 的尾反斜杠按用户写法原样保留，取目录时才归一）
        let (d, m) = parse_ext_cmd(r#"CopyALLTools|%search%="\BOOT\"|CopyAll"#).unwrap();
        assert_eq!(d, r"\BOOT\");
        assert_eq!(m, "CopyAll");
        let (d, m) = parse_ext_cmd(r#"CopyALLTools|%search%="\BOOT\TOOLS""#).unwrap();
        assert_eq!(d, r"\BOOT\TOOLS");
        assert_eq!(m, "CopyAll");
        // 旧写法 LoadWifiDrivers|...|CopyAll 仍然认识（行尾显式模式优先于动词）
        let (_, m) = parse_ext_cmd(r#"LoadWifiDrivers|%search%="\BOOT\TOOLS"|CopyAll"#).unwrap();
        assert_eq!(m, "CopyAll");
        // 缺 %search% 或空目录 → 参数不对
        assert!(parse_ext_cmd("LoadWifiDrivers|LoadAll").is_none());
        assert!(parse_ext_cmd(r#"CopyALLTools|%search%=""|CopyAll"#).is_none());
    }

    #[test]
    fn sevenz_extract_cmd_recognition_and_parse() {
        // Boot.ini 里的写法：7zextract=压缩包|目标目录
        let l = r"7zextract=Tools\W11Drv\Drives.7z|Tools\W11Drv\WinDrv";
        assert!(is_ext_cmd(l));
        assert!(is_7z_extract_cmd("  7ZEXTRACT = a.7z | b "));
        let (a, b) = parse_7z_extract(l).unwrap();
        assert_eq!(a, r"Tools\W11Drv\Drives.7z");
        assert_eq!(b, r"Tools\W11Drv\WinDrv");
        // 带引号/空格的路径
        let (a, b) = parse_7z_extract(r#"7zextract="Tools\a b\x.7z"|"D:\out dir""#).unwrap();
        assert_eq!(a, r"Tools\a b\x.7z");
        assert_eq!(b, r"D:\out dir");
        // 非 7zextract 指令不误判
        assert!(!is_ext_cmd("7zip=1"));
        assert!(!is_7z_extract_cmd("Run=7zextract=a.7z|b"));
        // 缺少 | 或空路径 → 参数不对
        assert!(parse_7z_extract("7zextract=only.7z").is_none());
        assert!(parse_7z_extract("7zextract=|out").is_none());
        assert!(parse_7z_extract(r"7zextract=a.7z|  ").is_none());
    }

    #[test]
    fn step_actions_keep_boot_ini_order() {
        // 发布版 Boot.ini「加载外置驱动」节：复制 → 解压 → 运行安装程序，必须严格按书写顺序
        let txt = r#"[Steps]
1=加载外置驱动

[加载外置驱动]
CopyALLTools|%search%="\BOOT\Tools"|CopyAll
7zextract=Tools\W11Drv\Drives.7z|Tools\WinDrv
Run=Tools\WinDrv\DrvInstaller.exe /S
"#;
        let steps = parse_boot_steps(txt);
        assert_eq!(steps.len(), 1);
        let cmds = step_display_cmds(&steps[0]);
        assert_eq!(
            cmds,
            vec![
                r#"CopyALLTools|%search%="\BOOT\Tools"|CopyAll"#.to_string(),
                r"7zextract=Tools\W11Drv\Drives.7z|Tools\WinDrv".to_string(),
                r"Tools\WinDrv\DrvInstaller.exe /S".to_string(),
            ]
        );
        assert!(matches!(steps[0].actions[0], StepAction::Ext(_)));
        assert!(matches!(steps[0].actions[1], StepAction::Ext(_)));
        assert!(matches!(steps[0].actions[2], StepAction::Run(_)));
        // Run= 挂外部接口也按书写位置排，不挪到前面
        let txt2 = "[Steps]\n1=A\n\n[A]\nRun=7zextract=a.7z|out\nRun=foo.exe\nRunALLini=1\n";
        let s2 = parse_boot_steps(txt2);
        assert!(matches!(s2[0].actions[0], StepAction::Ext(_)));
        assert!(matches!(s2[0].actions[1], StepAction::Run(_)));
        assert!(matches!(s2[0].actions[2], StepAction::RunAllIni));
    }

    #[test]
    fn sevenz_extract_roundtrip() {
        let base = std::env::temp_dir().join(format!("zyw_7z_test_{}", std::process::id()));
        let src = base.join("src");
        let arc = base.join("pack.7z");
        let out = base.join("out");
        let _ = std::fs::remove_dir_all(&base);
        std::fs::create_dir_all(src.join("子目录")).unwrap();
        std::fs::write(src.join("a.txt"), b"hello 7z").unwrap();
        std::fs::write(src.join("子目录").join("b.bin"), [1u8, 2, 3, 4]).unwrap();
        sevenz_rust::compress_to_path(&src, &arc).unwrap();
        sevenz_rust::decompress_file(&arc, &out).unwrap();
        // 归档内是相对路径（含中文子目录），解压后目录树与内容完整
        assert_eq!(std::fs::read(out.join("a.txt")).unwrap(), b"hello 7z");
        assert_eq!(std::fs::read(out.join("子目录").join("b.bin")).unwrap(), vec![1u8, 2, 3, 4]);
        let _ = std::fs::remove_dir_all(&base);
    }
}
