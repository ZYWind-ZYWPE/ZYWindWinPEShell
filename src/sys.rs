// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  sys.rs - 路径 / 进程 / 系统信息
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  · PE 根目录推导：PE 内 = 本程序所在盘的根（X:\），开发机 = 自动回退到
 *    仓库里的「资源」目录，可用环境变量 ZYW_PE_ROOT 强制指定。全相对推导，
 *    不写死任何盘符。
 *  · 启动外部程序：CreateProcessW + CREATE_NO_WINDOW（不闪黑框）；
 *    .bat/.cmd 自动用 cmd /c 包一层。
 *  · 系统信息：本地时间 / 电池 / 音量 / 网络 / 输入法，全部走 Win32，
 *    拿不到就返回 None，界面自动降级，绝不 panic。
 ******************************************************************************/

use std::ffi::{c_void, OsStr};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{CoCreateInstance, CoInitializeEx, CLSCTX_ALL};
use windows_sys::Win32::Foundation::{
    CloseHandle, HWND, INVALID_HANDLE_VALUE, LPARAM, RECT, SYSTEMTIME,
};
use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows_sys::Win32::System::SystemInformation::GetLocalTime;
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ,
    KEY_WOW64_64KEY,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessW, GetCurrentProcessId, PROCESS_INFORMATION, STARTUPINFOW, CREATE_NO_WINDOW,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    ActivateKeyboardLayout, GetKeyboardLayout, GetKeyboardLayoutList, HKL, KLF_ACTIVATE,
    KLF_SETFORPROCESS, LoadKeyboardLayoutW,
};
use windows_sys::Win32::Graphics::Gdi::{GetDC, GetDeviceCaps, ReleaseDC, LOGPIXELSX};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextLengthW, GetWindowTextW, GetWindowThreadProcessId, IsIconic,
    IsWindow, IsWindowVisible, SetForegroundWindow, ShowWindow, GetSystemMetrics, PostMessageW,
    WM_CLOSE, SetProcessDPIAware, SM_CXSCREEN, SM_CYSCREEN, SW_SHOWNORMAL, SW_RESTORE, SW_MINIMIZE,
    GetWindowLongPtrW, GetWindow, GetWindowRect, GetClassNameW, GWL_EXSTYLE, GW_OWNER, WS_EX_TOOLWINDOW,
    GetForegroundWindow, SendMessageTimeoutW, SMTO_ABORTIFHUNG, GetCursorPos,
    SetWindowPos, HWND_TOP, SWP_NOMOVE, SWP_NOSIZE, SWP_NOACTIVATE, WS_EX_TOPMOST,
};

/* Win32 盘符类型常量（windows-sys 0.61 把它放在 Win32::System::WindowsProgramming，
 * 这里直接按官方数值定义，省一个 feature） */
const DRIVE_UNKNOWN: u32 = 0;
const DRIVE_NO_ROOT_DIR: u32 = 1;
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;
const DRIVE_REMOTE: u32 = 4;
const DRIVE_CDROM: u32 = 5;
const DRIVE_RAMDISK: u32 = 6;

/* ============================ 锁工具 ============================ */
/// 取锁时**容忍中毒**。
///
/// ★ 崩溃隐患：所有 `Mutex::lock().unwrap()` 都有同一个问题 —— 只要有一个后台
///   线程在持锁期间 panic（WiFi/音频探测全在后台线程跑），锁就被标记为中毒，
///   之后 UI 线程再 `unwrap()` 会**二次 panic**，整个桌面直接退出。
///   这里统一改成拿回内部数据继续用：缓存的都是函数指针/COM 指针，即使某个线程
///   中途 panic，值本身仍然有效，继续用比让程序退出安全得多。
fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/* ============================ 字符串工具 ============================ */
pub fn wide(s: &str) -> Vec<u16> {
    OsStr::new(s).encode_wide().chain(std::iter::once(0)).collect()
}

/* ============================ 日志 ============================ */
static LOG_PATH: Mutex<Option<PathBuf>> = Mutex::new(None);

fn log_path() -> PathBuf {
    let mut g = LOG_PATH.lock().unwrap();
    if let Some(p) = g.as_ref() {
        return p.clone();
    }
    let mut p = std::env::temp_dir();
    p.push("ZYWBoot.log");
    *g = Some(p.clone());
    p
}

pub fn log(level: &str, msg: &str) {
    let t = now();
    let line = format!(
        "[{:04}-{:02}-{:02} {:02}:{:02}:{:02}] [{}] {}\n",
        t.0, t.1, t.2, t.3, t.4, t.5, level, msg
    );
    append_log(&log_path(), &line);
    // 启动日志：PE 下写到 X:\ZYWCore_StartLog.txt，开发机回退到 exe 同级 / temp
    if let Some(sp) = start_log_path() {
        append_log(&sp, &line);
    }
}

/// 追加一行（仅新文件写 UTF-8 BOM，记事本不乱码），失败静默忽略
fn append_log(path: &Path, line: &str) {
    use std::io::Write;
    let new = !path.exists();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        if new {
            let _ = f.write_all(&[0xEF, 0xBB, 0xBF]);
        }
        let _ = f.write_all(line.as_bytes());
    }
}

pub fn log_path_str() -> String {
    log_path().to_string_lossy().to_string()
}

/* ============================ 启动日志：PE 下写到 X:\ZYWCore_StartLog.txt ============================ */
static START_LOG: Mutex<Option<PathBuf>> = Mutex::new(None);

/// 启动日志路径：优先 `X:\ZYWCore_StartLog.txt`（PE 启动盘根），
/// 不存在 / 不可写则回退到 exe 同级目录，再回退到 %TEMP%。
/// 首次调用确定并缓存，之后直接复用。
fn start_log_path() -> Option<PathBuf> {
    let mut g = START_LOG.lock().unwrap();
    if let Some(p) = g.as_ref() {
        return Some(p.clone());
    }
    let candidates: Vec<PathBuf> = vec![
        PathBuf::from("X:\\ZYWCore_StartLog.txt"),
        exe_dir().join("ZYWCore_StartLog.txt"),
        std::env::temp_dir().join("ZYWCore_StartLog.txt"),
    ];
    let mut chosen: Option<PathBuf> = None;
    for c in &candidates {
        if let Some(parent) = c.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        if std::fs::OpenOptions::new().create(true).append(true).open(c).is_ok() {
            chosen = Some(c.clone());
            break;
        }
    }
    *g = chosen.clone();
    chosen
}

/* ============================ 自身路径 ============================ */
pub fn exe_path() -> PathBuf {
    let mut buf = vec![0u16; 1024];
    let n = unsafe { GetModuleFileNameW(std::ptr::null_mut(), buf.as_mut_ptr(), buf.len() as u32) };
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    PathBuf::from(s)
}

pub fn exe_dir() -> PathBuf {
    exe_path()
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_default()
}

pub fn sys_dir() -> String {
    let mut p = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    p.push_str("\\System32");
    p
}

pub fn win_dir() -> String {
    std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into())
}

/* ============================ 是否在 WinPE 里 ============================ */
pub fn in_pe() -> bool {
    static ONCE: Mutex<Option<bool>> = Mutex::new(None);
    let mut g = ONCE.lock().unwrap();
    if let Some(v) = *g {
        return v;
    }
    // 1) 显式环境变量（实机调试用）
    if std::env::var("ZYW_FORCE_PE").map(|v| v == "1").unwrap_or(false) {
        *g = Some(true);
        return true;
    }
    // 2) wpeutil.exe 存在即视为 WinPE
    let mut v = false;
    let wpeutil = Path::new(&sys_dir()).join("wpeutil.exe");
    if wpeutil.exists() {
        v = true;
    }
    // 3) 没有资源管理器（explorer.exe 不在 Windows 目录）也是 PE 的强特征
    if !v {
        let exp = Path::new(&win_dir()).join("explorer.exe");
        if !exp.exists() {
            v = true;
        }
    }
    *g = Some(v);
    v
}

/* ============================ PE 根目录 ============================ */
/// PE 根：PE 内是 X:\；开发机自动回退到仓库的「资源」目录。
/// 判定顺序（全相对推导，不写死盘符）：
///   1. 环境变量 ZYW_PE_ROOT
///   2. 本程序所在目录 / 上一级 / 所在盘根 —— 谁含 Auto 或 Tools 就是谁
///   3. 从本程序目录逐级向上找含「资源\Auto」或「Auto」的目录（开发机）
pub fn pe_root() -> PathBuf {
    static ONCE: Mutex<Option<PathBuf>> = Mutex::new(None);
    let mut g = ONCE.lock().unwrap();
    if let Some(p) = g.as_ref() {
        return p.clone();
    }

    let hit = |d: &Path| -> bool {
        d.join("Auto").is_dir() || d.join("Tools").is_dir()
    };

    let mut found: Option<PathBuf> = None;

    if let Ok(env) = std::env::var("ZYW_PE_ROOT") {
        let p = PathBuf::from(env);
        if p.is_dir() {
            found = Some(p);
        }
    }

    if found.is_none() {
        let exe = exe_dir();
        if hit(&exe) {
            found = Some(exe.clone());
        } else if let Some(up) = exe.parent() {
            if hit(up) {
                found = Some(up.to_path_buf());
            }
        }
    }

    if found.is_none() {
        if let Some(letter) = exe_dir().components().next() {
            let root = PathBuf::from(format!("{}\\", letter.as_os_str().to_string_lossy()));
            if hit(&root) {
                found = Some(root);
            }
        }
    }

    // 开发机回退：逐级向上找 资源 / Auto
    if found.is_none() {
        let mut cur = exe_dir();
        for _ in 0..6 {
            let cand = cur.join("资源");
            if hit(&cand) {
                found = Some(cand);
                break;
            }
            if hit(&cur) {
                found = Some(cur.clone());
                break;
            }
            match cur.parent() {
                Some(p) => cur = p.to_path_buf(),
                None => break,
            }
        }
    }

    let v = found.unwrap_or_default();
    *g = Some(v.clone());
    v
}

/// 取 PE 内的某个路径，例如 pe_path("Auto\\HPM")
pub fn pe_path(rel: &str) -> PathBuf {
    pe_root().join(rel)
}

/* ============================ 启动进程 ============================ */
fn first_token(line: &str) -> String {
    let s = line.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some(i) = rest.find('"') {
            return rest[..i].to_string();
        }
    }
    s.split_whitespace().next().unwrap_or("").to_string()
}

fn create_process(cmdline: &str) -> bool {
    let mut line = wide(cmdline);
    unsafe {
        let mut si: STARTUPINFOW = std::mem::zeroed();
        si.cb = std::mem::size_of::<STARTUPINFOW>() as u32;
        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessW(
            std::ptr::null(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            0,
            CREATE_NO_WINDOW,
            std::ptr::null(),
            std::ptr::null(),
            &si,
            &mut pi,
        );
        if ok != 0 {
            CloseHandle(pi.hThread);
            CloseHandle(pi.hProcess);
            true
        } else {
            false
        }
    }
}

/// 启动一条命令行（路径请自己加引号）。.bat/.cmd 自动用 cmd /c 包一层。
pub fn run(line: &str) -> bool {
    let t = first_token(line);
    let low = t.to_ascii_lowercase();
    let full = if low.ends_with(".bat") || low.ends_with(".cmd") {
        format!("\"{}\\cmd.exe\" /c {}", sys_dir(), line)
    } else {
        line.to_string()
    };
    let ok = create_process(&full);
    if !ok {
        log("WARN", &format!("启动失败: {}", full));
    } else {
        log("RUN ", &full);
    }
    ok
}

/* ============================ 关机 / 重启 ============================
 * WinPE 里 **不能** 用 ExitWindowsEx / InitiateSystemShutdown：
 *   · PE 的 winlogon 没有登录会话，ExitWindowsEx 直接失败（ERROR_ACCESS_DENIED）；
 *   · 微软给 PE 的正规接口就是 wpeutil.exe shutdown / reboot，它自己处理
 *     「卸载注册表 hive、落盘、调 NtShutdownSystem」这一串收尾。
 * 非 PE（开发机上试功能）退回 shutdown.exe。两条都失败才返回 false 让界面弹窗，
 * 绝不静默什么都不发生 —— 否则用户会以为按钮没做。 */
pub fn power_off() -> bool {
    if in_pe() {
        let wpe = Path::new(&sys_dir()).join("wpeutil.exe");
        if wpe.exists() && run_exe(&wpe, "shutdown") {
            log("RUN ", "wpeutil shutdown");
            return true;
        }
    }
    let win = Path::new(&sys_dir()).join("shutdown.exe");
    if win.exists() && run_exe(&win, "/s /f /t 0") {
        log("RUN ", "shutdown.exe /s /f /t 0");
        return true;
    }
    false
}

pub fn reboot() -> bool {
    if in_pe() {
        let wpe = Path::new(&sys_dir()).join("wpeutil.exe");
        if wpe.exists() && run_exe(&wpe, "reboot") {
            log("RUN ", "wpeutil reboot");
            return true;
        }
    }
    let win = Path::new(&sys_dir()).join("shutdown.exe");
    if win.exists() && run_exe(&win, "/r /f /t 0") {
        log("RUN ", "shutdown.exe /r /f /t 0");
        return true;
    }
    false
}

/// 启动一个可执行文件 + 参数
pub fn run_exe(exe: &Path, args: &str) -> bool {    if !exe.exists() {
        log("WARN", &format!("程序不存在: {}", exe.display()));
        return false;
    }
    let line = if args.is_empty() {
        format!("\"{}\"", exe.display())
    } else {
        format!("\"{}\" {}", exe.display(), args)
    };
    run(&line)
}

/// 用 Shell 打开（文件夹 / 文档 / 控制面板项）
pub fn shell_open(target: &str, args: &str) -> bool {
    let op = wide("open");
    let file = wide(target);
    let params = wide(args);
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            if args.is_empty() {
                std::ptr::null()
            } else {
                params.as_ptr()
            },
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let ok = r as isize > 32;
    if !ok {
        log("WARN", &format!("ShellExecute 失败: {} {}", target, args));
    }
    ok
}

/// 以管理员身份启动程序（ShellExecuteW "runas"）。
/// WinPE 里外壳本身就是 SYSTEM，不会弹 UAC；普通系统上则会正常提权。
/// ShellExecute 失败（返回 ≤32）时退回 CreateProcess，至少还能启动未提权实例。
pub fn shell_run_as(target: &str, args: &str) -> bool {
    if shell_exec("runas", target, args) {
        return true;
    }
    log("WARN", &format!("runas 启动失败，改为直接启动：{}", target));
    let line = if args.is_empty() {
        format!("\"{}\"", target)
    } else {
        format!("\"{}\" {}", target, args)
    };
    create_process(&line)
}

/// ShellExecuteW 通用入口：verb 可为 "open" / "runas" / "explore" 等。
pub fn shell_exec(verb: &str, target: &str, args: &str) -> bool {
    let op = wide(verb);
    let file = wide(target);
    let params = wide(args);
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            op.as_ptr(),
            file.as_ptr(),
            if args.is_empty() {
                std::ptr::null()
            } else {
                params.as_ptr()
            },
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    let ok = r as isize > 32;
    if !ok {
        log("WARN", &format!("ShellExecute({}) 失败: {} {}", verb, target, args));
    }
    ok
}

/// 当前鼠标位置，换算成窗口逻辑坐标（本外壳铺满桌面，屏幕坐标即窗口坐标）。
/// 用于右键菜单贴着鼠标弹出；取不到时返回 None，由调用方用默认位置。
pub fn cursor_logical() -> Option<(f32, f32)> {
    let mut p = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    let ok = unsafe { GetCursorPos(&mut p) };
    if ok == 0 {
        return None;
    }
    let scale = dpi() as f32 / 96.0;
    let s = if scale > 0.0 { scale } else { 1.0 };
    Some((p.x as f32 / s, p.y as f32 / s))
}

/// 重启本外壳（「刷新系统」）
#[allow(dead_code)] // 现在没有界面入口调它（「刷新」改成了刷文件资源管理器），保留作重启外壳的兜底手段
pub fn relaunch_self() {
    let exe = exe_path();
    log("INFO", "刷新系统：重启外壳");
    let _ = std::process::Command::new(&exe).spawn();
}

/* ============================ 磁盘 ============================ */
/// 返回可用盘符，例如 ["C:", "D:", "X:"]
pub fn drive_letters() -> Vec<String> {
    let mut out = Vec::new();
    let mask = unsafe { GetLogicalDrives() };
    for i in 0..26u32 {
        if mask & (1 << i) == 0 {
            continue;
        }
        let letter = (b'A' + i as u8) as char;
        let root = format!("{}:\\", letter);
        let w = wide(&root);
        let t = unsafe { GetDriveTypeW(w.as_ptr()) };
        match t {
            DRIVE_NO_ROOT_DIR | DRIVE_UNKNOWN => continue,
            _ => {}
        }
        out.push(format!("{}:", letter));
    }
    out
}

pub fn drive_kind(letter: &str) -> &'static str {
    let root = format!("{}\\", letter);
    let w = wide(&root);
    match unsafe { GetDriveTypeW(w.as_ptr()) } {
        DRIVE_FIXED => "本地磁盘",
        DRIVE_REMOVABLE => "可移动磁盘",
        DRIVE_CDROM => "光盘",
        DRIVE_REMOTE => "网络盘",
        DRIVE_RAMDISK => "内存盘",
        _ => "磁盘",
    }
}

/* ============================ 全盘深度 1 扫描 ============================ */
/// 在所有盘符根目录的第一层里找名称含 keyword 的文件夹（不区分大小写）
pub fn scan_root_dirs(keyword: &str) -> Vec<PathBuf> {
    let kw = keyword.to_ascii_lowercase();
    let mut out = Vec::new();
    for letter in drive_letters() {
        let root = PathBuf::from(format!("{}\\", letter));
        // 网络盘可能长时间阻塞，跳过
        if drive_kind(&letter) == "网络盘" {
            continue;
        }
        let rd = match std::fs::read_dir(&root) {
            Ok(r) => r,
            Err(_) => continue,
        };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.starts_with('.') {
                continue;
            }
            if !name.to_ascii_lowercase().contains(&kw) {
                continue;
            }
            let p = e.path();
            if p.is_dir() {
                out.push(p);
            }
        }
    }
    out
}

/// 在目录里按扩展名收集文件（depth = 剩余递归层数）
pub fn collect_files(dir: &Path, ext: &str, depth: usize, limit: usize) -> Vec<PathBuf> {
    let mut out = Vec::new();
    collect_inner(dir, &ext.to_ascii_lowercase(), depth, limit, &mut out);
    out
}

fn collect_inner(dir: &Path, ext: &str, depth: usize, limit: usize, out: &mut Vec<PathBuf>) {
    if out.len() >= limit {
        return;
    }
    let rd = match std::fs::read_dir(dir) {
        Ok(r) => r,
        Err(_) => return,
    };
    let mut dirs = Vec::new();
    for e in rd.flatten() {
        let p = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        if p.is_dir() {
            dirs.push(p);
            continue;
        }
        let low = name.to_ascii_lowercase();
        if low.ends_with(ext) {
            out.push(p);
            if out.len() >= limit {
                return;
            }
        }
    }
    if depth == 0 {
        return;
    }
    for d in dirs {
        collect_inner(&d, ext, depth - 1, limit, out);
    }
}

/* ============================ 时间 ============================ */
/// (年, 月, 日, 时, 分, 秒, 星期[0=周日])
pub fn now() -> (u16, u16, u16, u16, u16, u16, u16) {
    unsafe {
        let mut st: SYSTEMTIME = std::mem::zeroed();
        GetLocalTime(&mut st);
        (
            st.wYear,
            st.wMonth,
            st.wDay,
            st.wHour,
            st.wMinute,
            st.wSecond,
            st.wDayOfWeek,
        )
    }
}

pub const WEEK: [&str; 7] = ["日", "一", "二", "三", "四", "五", "六"];

/// "HH:MM" 形式（日志等纯时间场合用；任务栏时钟走 clock_parts）
pub fn clock_string() -> String {
    let (_, _, _, h, mi, _, _) = now();
    format!("{:02}:{:02}", h, mi)
}

/// 任务栏时钟的两行文本：("下午 10:16", "2026/12/7")
/// 和 Win10 一致：12 小时制 + 上午/下午，日期**不补零**。
pub fn clock_parts() -> (String, String) {
    let (y, mo, d, h, mi, _, _) = now();
    let ampm = if h < 12 { "上午" } else { "下午" };
    let h12 = match h % 12 {
        0 => 12,
        v => v,
    };
    (format!("{} {}:{:02}", ampm, h12, mi), format!("{}/{}/{}", y, mo, d))
}

/// "MM-DD HH:MM" 形式（桌面/日志用）
pub fn datetime_string() -> String {
    let (_, mo, d, h, mi, _, _) = now();
    format!("{:02}-{:02} {:02}:{:02}", mo, d, h, mi)
}

/* ============================ 电池 ============================ */
/* GetSystemPowerStatus 一次给全部字段，所以「点击电池看详情」不需要额外 API：
 *   ACLineStatus      0 = 电池供电，1 = 交流电，255 = 未知
 *   BatteryFlag       1 充电中 / 2 电量低 / 4 电量严重不足 / 8 正在充电 / 128 无电池 / 255 未知
 *   BatteryLifePercent 0..100，255 = 未知
 *   BatteryLifeTime   剩余秒数，0xFFFFFFFF = 未知
 *   BatteryFullLifeTime 充满还需秒数，0xFFFFFFFF = 未知 */
#[derive(Debug, Clone, Copy)]
pub struct Battery {
    pub present: bool,
    pub percent: u8,
    /// 电量百分比是系统给的真值吗（false = 未知，界面别硬写 100%）
    pub percent_known: bool,
    /// 正在充电（BatteryFlag & 8）
    pub charging: bool,
    /// 已接通交流电
    pub ac: bool,
    /// 剩余可用秒数（未知 = None）
    pub life_time: Option<u32>,
    /// 充满还需秒数（未知 = None）
    pub full_time: Option<u32>,
    /// 电量低 / 严重不足（BatteryFlag & 2 / & 4）
    pub low: bool,
    pub critical: bool,
    /// 原始 BatteryFlag（255 = 未知，详情面板里要如实说明）
    pub flag: u8,
}

impl Default for Battery {
    fn default() -> Self {
        Battery {
            present: false,
            percent: 100,
            percent_known: false,
            charging: false,
            ac: false,
            life_time: None,
            full_time: None,
            low: false,
            critical: false,
            flag: 255,
        }
    }
}

fn secs(v: u32) -> Option<u32> {
    // 0xFFFFFFFF = 未知；0 也当作未知（Windows 在刚插拔电源时会给 0）
    if v == 0 || v == u32::MAX {
        None
    } else {
        Some(v)
    }
}

pub fn battery() -> Battery {
    unsafe {
        let mut s: SYSTEM_POWER_STATUS = std::mem::zeroed();
        if GetSystemPowerStatus(&mut s) == 0 {
            return Battery::default();
        }
        // BatteryFlag: 128 = 无电池；255 = 未知
        let present = s.BatteryFlag != 128 && s.BatteryFlag != 255;
        Battery {
            present,
            percent: if s.BatteryLifePercent == 255 { 100 } else { s.BatteryLifePercent },
            percent_known: s.BatteryLifePercent != 255,
            charging: s.BatteryFlag & 8 != 0,
            ac: s.ACLineStatus == 1,
            life_time: secs(s.BatteryLifeTime),
            full_time: secs(s.BatteryFullLifeTime),
            low: s.BatteryFlag & 2 != 0,
            critical: s.BatteryFlag & 4 != 0,
            flag: s.BatteryFlag,
        }
    }
}

/* ============================ 音量（Core Audio 优先） ============================ */
/* ★★ 为什么必须从 waveOut 换成 Core Audio —— 这就是「一调音量就没声音」的根因：
 *
 *   waveOutGetVolume / waveOutSetVolume 是 Win9x 时代的 MME 接口，操作的是
 *   **「波形输出(WaveOut)」通道**，跟系统音量条根本不是同一个东西。Win7 之后
 *   的音频栈是 WASAPI / Core Audio，系统音量键、任务栏音量条、静音开关控制的
 *   都是 **IAudioEndpointVolume**。用旧接口的具体后果：
 *     · `waveOutGetVolume(NULL, …)` 在没打开 waveOut 流时经常返回 0
 *       → 界面一打开就显示 0%（或被误判成已静音），跟实际音量毫无关系；
 *     · `waveOutSetVolume(NULL, v)` 的行为完全看驱动：不少驱动把它当作
 *       「设置所有波形通道音量」，写进去后设备主音量没变、波形通道却被压到
 *       接近 0 → 用户拖一下滑块，**整机就没声了**，再把滑块拖回来也救不回。
 *
 *   正解：MMDeviceEnumerator → GetDefaultAudioEndpoint(eRender, eConsole)
 *         → Activate(IID_IAudioEndpointVolume) → 直接读写主音量与静音状态。
 *   windows-sys 不含 Core Audio 的 COM 接口声明，这里按 vtable 顺序手写调用
 *   （不引入 windows crate，避免体积和编译时间暴涨）。
 *
 *   Core Audio 不可用（极简 PE / audiosrv 没跑）时仍回退 waveOut，但回退路径
 *   也**不再写死 70**，而是记住静音前的真实音量再原样恢复。
 */

// CLSID_MMDeviceEnumerator {BCDE0395-E52F-467C-8E3D-C4579291692E}
const CLSID_MMDEVICE_ENUMERATOR: GUID =
    GUID::from_u128(0xBCDE0395_E52F_467C_8E3D_C4579291692E);// IID_IMMDeviceEnumerator {A95664D2-9614-4F35-A746-DE8DB63617E6}
const IID_IMMDEVICE_ENUMERATOR: GUID =
    GUID::from_u128(0xA95664D2_9614_4F35_A746_DE8DB63617E6);
// IID_IAudioEndpointVolume {5CDF2C82-841E-4546-9722-0CF74078229A}
const IID_IAUDIO_ENDPOINT_VOLUME: GUID =
    GUID::from_u128(0x5CDF2C82_841E_4546_9722_0CF74078229A);

/* IAudioEndpointVolume vtable 下标（IUnknown 占 0..=2）：
 *   3 RegisterControlChangeNotify   4 UnregisterControlChangeNotify
 *   5 GetChannelCount               6 SetMasterVolumeLevel
 *   7 SetMasterVolumeLevelScalar    8 GetMasterVolumeLevel
 *   9 GetMasterVolumeLevelScalar   10 SetChannelVolumeLevel
 *  11 SetChannelVolumeLevelScalar  12 GetChannelVolumeLevel
 *  13 GetChannelVolumeLevelScalar  14 SetMute    15 GetMute */
const EP_SET_SCALAR: usize = 7;
const EP_GET_SCALAR: usize = 9;
const EP_SET_MUTE: usize = 14;
const EP_GET_MUTE: usize = 15;

/* ---- 为什么**删掉了** waveOut 回退 ----
 *
 * 旧实现里 Core Audio 失败时会退回 `waveOutSetVolume`。但这条路径本身是
 * 「一调音量就没声音」的元凶：waveOut 设的是「波形输出通道」，不是系统主音量，
 * 很多驱动会把它当成「所有波形通道」写下去 —— 主音量没变、通道被压到接近 0，
 * 用户拖完滑块整机没声，拖回来也救不回。
 *
 * 所以现在：
 *   · 读音量：只认 Core Audio；拿不到就返回 None（界面保留上次显示值），
 *     不再用 waveOut 读一个常年是 0 的假值（会误导成「已静音」）；
 *   · 写音量 / 静音：**只走 Core Audio**；用不了就明确失败并写一次日志，
 *     绝不再动 waveOut —— 宁可功能不可用，也不能把用户的声音搞没。
 */

/// 从 COM 对象的 vtable 里取第 idx 个函数指针
unsafe fn vt<T>(obj: *mut c_void, idx: usize) -> T {
    let vtbl = *(obj as *mut *const *const c_void);
    std::mem::transmute_copy(&*vtbl.add(idx))
}

type ComRelease = unsafe extern "system" fn(*mut c_void) -> u32;
/// IMMDeviceEnumerator::GetDefaultAudioEndpoint(EDataFlow, ERole, IMMDevice**)
type GetDefaultEndpoint = unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32;
/// IMMDeviceEnumerator::EnumAudioEndpoints(EDataFlow, DWORD dwStateMask, IMMDeviceCollection**)
type EnumEndpoints = unsafe extern "system" fn(*mut c_void, u32, u32, *mut *mut c_void) -> i32;
/// IMMDeviceCollection::GetCount(UINT*)
type CollectionCount = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
/// IMMDeviceCollection::Item(UINT, IMMDevice**)
type CollectionItem = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
/// IMMDevice::Activate(REFIID, DWORD, PROPVARIANT*, void**)
type DeviceActivate =
    unsafe extern "system" fn(*mut c_void, *const GUID, u32, *const c_void, *mut *mut c_void) -> i32;
type SetVolScalar = unsafe extern "system" fn(*mut c_void, f32, *const GUID) -> i32;
type GetVolScalar = unsafe extern "system" fn(*mut c_void, *mut f32) -> i32;
type SetMuteFn = unsafe extern "system" fn(*mut c_void, i32, *const GUID) -> i32;
type GetMuteFn = unsafe extern "system" fn(*mut c_void, *mut i32) -> i32;

/* ---- 端点缓存 ----
 * 以前是 `Option<usize>`：0 = 失败且**永不重试**（USB 声卡后插上就再也识别不到），
 * 而失败那次要 sleep 600ms + 连开两个服务，全在 UI 线程上做 —— 首帧卡顿；
 * 更糟的是创建期间一直持锁，其它线程调 volume() 会被一起堵住。
 * 现在：失败带冷却时间（1.5s 后重试），创建过程不持锁，不在 UI 线程 sleep。 */
struct EpCache {
    /// 0 = 没有可用端点
    ptr: usize,
    /// 上次失败时间（None = 从未尝试）
    failed_at: Option<std::time::Instant>,
}

static EP_CACHE: Mutex<EpCache> = Mutex::new(EpCache { ptr: 0, failed_at: None });

/// 失败后多久再试一次。太短会让 Tick 反复开服务，太长则插上声卡后要等很久
const EP_RETRY_COOLDOWN: std::time::Duration = std::time::Duration::from_millis(1500);

/// 取默认播放端点的音量接口（进程内缓存）
fn endpoint() -> Option<*mut c_void> {
    // 快路径：已就绪 / 冷却中
    {
        let c = lock(&EP_CACHE);
        if c.ptr != 0 {
            return Some(c.ptr as *mut c_void);
        }
        if let Some(t) = c.failed_at {
            if t.elapsed() < EP_RETRY_COOLDOWN {
                return None;
            }
        }
    }
    // ★ 创建过程**不持锁**：里面要拉服务 + CoCreateInstance，可能几十~几百 ms。
    //   持锁会让 UI 线程和 Tick 互相等；并发创建最多多一个对象，下面会释放掉。
    let p = unsafe { create_endpoint() };
    let mut c = lock(&EP_CACHE);
    if p.is_null() {
        c.failed_at = Some(std::time::Instant::now());
        return None;
    }
    if c.ptr != 0 {
        // 另一个线程抢先建好了：释放这一个，用缓存里的
        let existing = c.ptr as *mut c_void;
        drop(c);
        unsafe {
            let rel: ComRelease = vt(p, 2);
            rel(p);
        }
        return Some(existing);
    }
    c.ptr = p as usize;
    c.failed_at = None;
    Some(p)
}

/// 丢掉缓存端点（设备被拔掉 / 音频服务重启 → 原对象失效）。
/// 下次调用会在冷却后重建，而不是一直对着一个死对象调方法。
fn invalidate_endpoint() {
    let old = {
        let mut c = lock(&EP_CACHE);
        let old = c.ptr;
        c.ptr = 0;
        c.failed_at = Some(std::time::Instant::now());
        old
    };
    if old != 0 {
        unsafe {
            let rel: ComRelease = vt(old as *mut c_void, 2);
            rel(old as *mut c_void);
        }
    }
}

/// 只记一次日志：音量不可用不能每 200ms 刷一条，把日志文件撑爆
fn warn_audio_unavailable() {
    use std::sync::atomic::{AtomicBool, Ordering};
    static WARNED: AtomicBool = AtomicBool::new(false);
    if !WARNED.swap(true, Ordering::Relaxed) {
        log(
            "WARN",
            "Core Audio 不可用（音频服务未运行 / 没有播放设备），音量与静音功能暂不可用；已禁用 waveOut 回退，避免把系统声音写没",
        );
    }
}

/// 确保 Core Audio 的两个服务在跑。
///
/// 精简 PE 里 `AudioSrv`（Windows Audio）和 `AudioEndpointBuilder` 常常是
/// 「手动」启动甚至默认没起。服务不跑 → MMDeviceEnumerator 拿不到端点 →
/// 音量只能退回 waveOut（正是「一调就没声」的老路）。所以取端点前先拉起来。
fn ensure_audio_services() {
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, OpenSCManagerW, OpenServiceW, StartServiceW, SC_MANAGER_CONNECT,
        SERVICE_START,
    };
    unsafe {
        let sc = OpenSCManagerW(std::ptr::null(), std::ptr::null(), SC_MANAGER_CONNECT);
        if sc.is_null() {
            return;
        }
        // 顺序有讲究：AudioEndpointBuilder 是 AudioSrv 的前置
        for name in ["AudioEndpointBuilder", "AudioSrv"] {
            let n = wide(name);
            let svc = OpenServiceW(sc, n.as_ptr(), SERVICE_START);
            if !svc.is_null() {
                // 已在运行返回 ERROR_SERVICE_ALREADY_RUNNING(1056)；被禁用返回 1058。
                // 都无所谓，后面能不能拿到端点才是判据。
                StartServiceW(svc, 0, std::ptr::null());
                CloseServiceHandle(svc);
            }
        }
        CloseServiceHandle(sc);
    }
}

unsafe fn create_endpoint() -> *mut c_void {
    use windows_sys::Win32::System::Com::COINIT_APARTMENTTHREADED;
    // ★ 必须用 STA（Apartment），不能用 MTA！
    // 本函数会在主线程被调到（App::default → volume()），而 winit 建窗口前
    // 要在主线程 OleInitialize（要求 STA）。如果这里先初始化成 MTA，
    // winit 直接 panic: "OleInitialize failed! RPC_E_CHANGED_MODE"
    // → 表现是双击 exe 一闪就没、无窗口无日志。
    // 已是别的模式时（RPC_E_CHANGED_MODE = 0x80010106）复用即可，COM 可用。
    let hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
    let _ = hr; // S_OK / S_FALSE / RPC_E_CHANGED_MODE 都继续，其余失败也交给下面探测

    // 先把音频服务拉起来（已在跑时只是几次很快的 API 调用）
    ensure_audio_services();
    // ★ 这里**不再 sleep 600ms 重试**：本函数会在 UI 线程被调用（App::default /
    //   音量浮层），睡一下就是整个桌面白屏卡住。服务刚启动、端点还没就绪时
    //   直接返回空，由 endpoint() 的冷却机制在 1.5 秒后重试，界面完全不阻塞。
    try_create_endpoint().unwrap_or(std::ptr::null_mut())
}

unsafe fn try_create_endpoint() -> Option<*mut c_void> {
    let mut enumerator: *mut c_void = std::ptr::null_mut();
    let hr = CoCreateInstance(
        &CLSID_MMDEVICE_ENUMERATOR,
        std::ptr::null_mut(),
        CLSCTX_ALL,
        &IID_IMMDEVICE_ENUMERATOR,
        &mut enumerator,
    );
    if hr < 0 || enumerator.is_null() {
        return None;
    }

    // 4 = IMMDeviceEnumerator::GetDefaultAudioEndpoint
    let get_endpoint: GetDefaultEndpoint = vt(enumerator, 4);
    let mut device: *mut c_void = std::ptr::null_mut();
    // eRender = 0（播放设备）、eConsole = 0（主输出）
    let hr = get_endpoint(enumerator, 0, 0, &mut device);

    // ★ PE 兜底：精简 PE 里经常**没有设置默认播放设备**，
    //   GetDefaultAudioEndpoint 返回 ERROR_NOT_FOUND。此时枚举所有「活动」
    //   播放设备取第一个 —— 只要声卡驱动起来了就还能调音量，不至于直接失效。
    if hr < 0 || device.is_null() {
        // 3 = IMMDeviceEnumerator::EnumAudioEndpoints
        let enum_eps: EnumEndpoints = vt(enumerator, 3);
        let mut coll: *mut c_void = std::ptr::null_mut();
        // eRender = 0, DEVICE_STATE_ACTIVE = 1
        if enum_eps(enumerator, 0, 1, &mut coll) >= 0 && !coll.is_null() {
            // 3 = IMMDeviceCollection::GetCount, 4 = Item
            let get_count: CollectionCount = vt(coll, 3);
            let get_item: CollectionItem = vt(coll, 4);
            let mut n: u32 = 0;
            if get_count(coll, &mut n) >= 0 && n > 0 {
                get_item(coll, 0, &mut device);
            }
            let release_c: ComRelease = vt(coll, 2);
            release_c(coll);
        }
    }

    let release: ComRelease = vt(enumerator, 2);
    release(enumerator);
    if device.is_null() {
        return None;
    }

    // 3 = IMMDevice::Activate
    let activate: DeviceActivate = vt(device, 3);
    let mut ep: *mut c_void = std::ptr::null_mut();
    let hr = activate(
        device,
        &IID_IAUDIO_ENDPOINT_VOLUME,
        CLSCTX_ALL,
        std::ptr::null(),
        &mut ep,
    );
    let release_d: ComRelease = vt(device, 2);
    release_d(device);
    if hr < 0 || ep.is_null() {
        return None;
    }
    Some(ep)
}

pub fn volume() -> Option<(u8, bool)> {
    // ★ 只认 Core Audio。拿不到就返回 None，由 UI 保留上次显示值。
    //   绝不再用 waveOut 读 —— `waveOutGetVolume(NULL, …)` 在没打开流时常年
    //   返回 0，会被当成「用户把音量拉到 0 / 已静音」，比不显示更误导。
    let ep = endpoint()?;
    unsafe {
        let get_vol: GetVolScalar = vt(ep, EP_GET_SCALAR);
        let get_mute: GetMuteFn = vt(ep, EP_GET_MUTE);
        let mut v: f32 = 0.0;
        let mut m: i32 = 0;
        let hr_v = get_vol(ep, &mut v);
        let hr_m = get_mute(ep, &mut m);
        if hr_v >= 0 && hr_m >= 0 {
            let pct = (v.clamp(0.0, 1.0) * 100.0).round() as u8;
            return Some((pct, m != 0));
        }
        // AUDCLNT_E_DEVICE_INVALIDATED / RPC_E_* —— 播放设备被拔掉、切换或
        // 音频服务重启了，这个接口已经失效。丢掉缓存，冷却后重建，
        // 否则会一直对着死对象调方法（轻则每帧失败，重则访问冲突）。
        invalidate_endpoint();
        None
    }
}

pub fn set_volume(pct: u8) -> bool {
    let p = pct.min(100);
    let Some(ep) = endpoint() else {
        warn_audio_unavailable();
        return false;
    };
    unsafe {
        let set_vol: SetVolScalar = vt(ep, EP_SET_SCALAR);
        if set_vol(ep, p as f32 / 100.0, std::ptr::null()) >= 0 {
            // 与系统音量条一致：调到非 0 就顺手取消静音
            if p > 0 {
                let get_mute: GetMuteFn = vt(ep, EP_GET_MUTE);
                let set_mute: SetMuteFn = vt(ep, EP_SET_MUTE);
                let mut m: i32 = 0;
                if get_mute(ep, &mut m) >= 0 && m != 0 {
                    set_mute(ep, 0, std::ptr::null());
                }
            }
            return true;
        }
        invalidate_endpoint();
        false
    }
}

pub fn set_mute(mute: bool) -> bool {
    let Some(ep) = endpoint() else {
        warn_audio_unavailable();
        return false;
    };
    unsafe {
        let set_mute_f: SetMuteFn = vt(ep, EP_SET_MUTE);
        if set_mute_f(ep, if mute { 1 } else { 0 }, std::ptr::null()) >= 0 {
            return true;
        }
        // 同 set_volume：端点失效就丢掉缓存，别继续用
        invalidate_endpoint();
        false
    }
}

/* ============================ 网络 ============================ */
/* wininet.dll 同样可能在精简 PE 里被裁掉。改成运行时动态加载：拿不到就当作
 * 「未联网」（托盘显示离线图标），主程序照常启动。 */
type InternetGetConnectedState = unsafe extern "system" fn(*mut u32, u32) -> i32;

fn load_wininet() -> Option<InternetGetConnectedState> {
    static CACHE: Mutex<Option<Option<InternetGetConnectedState>>> = Mutex::new(None);
    if let Some(c) = *lock(&CACHE) {
        return c;
    }
    let loaded = unsafe {
        let h = LoadLibraryW(wide("wininet.dll").as_ptr());
        if h.is_null() {
            None
        } else {
            let f = GetProcAddress(h, b"InternetGetConnectedState\0".as_ptr() as *const u8);
            f.map(|fp| std::mem::transmute::<_, InternetGetConnectedState>(fp))
        }
    };
    *lock(&CACHE) = Some(loaded);
    loaded
}

pub fn net_connected() -> bool {
    match load_wininet() {
        Some(f) => unsafe {
            let mut flags: u32 = 0;
            f(&mut flags, 0) != 0
        },
        None => false,
    }
}

/* ============================ 输入法 ============================ */

/// 语言 ID → 中文名。**只作最后兜底**：搜狗/QQ/百度这类第三方 IME 的
/// HKL 低位同样是 0x0804，只按语言 ID 会全被压成「中文(简体)」。
fn lang_name(hkl: HKL) -> String {
    let lang = (hkl as usize as u32) & 0xFFFF;
    let primary = lang & 0x3FF;
    let sub = (lang >> 10) & 0x3F;
    match primary {
        0x04 => {
            if sub == 0x02 {
                "中文(简体)".into()
            } else {
                "中文".into()
            }
        }
        0x09 => "英语(美国)".into(),
        0x11 => "日文".into(),
        0x12 => "韩文".into(),
        _ => format!("键盘 {:04X}", lang),
    }
}

/* imm32.dll 的 ImmGetDescriptionW：拿 IME 自己的名字（"搜狗拼音输入法"）。
 * imm32 虽已被 iced 静态链进来，这里仍走动态加载 —— 与本文件 winmm/wininet
 * 同一套做法，拿不到就降级，绝不 panic。 */
type ImmGetDescriptionW = unsafe extern "system" fn(HKL, *mut u16, u32) -> u32;

fn load_imm32() -> Option<ImmGetDescriptionW> {
    static CACHE: Mutex<Option<Option<ImmGetDescriptionW>>> = Mutex::new(None);
    if let Some(c) = *CACHE.lock().unwrap() {
        return c;
    }
    let loaded = unsafe {
        let h = LoadLibraryW(wide("imm32.dll").as_ptr());
        if h.is_null() {
            None
        } else {
            GetProcAddress(h, b"ImmGetDescriptionW\0".as_ptr() as *const u8)
                .map(|fp| std::mem::transmute::<_, ImmGetDescriptionW>(fp))
        }
    };
    *CACHE.lock().unwrap() = Some(loaded);
    loaded
}

/// IME 描述；纯键盘布局（美式键盘等）返回 None
fn imm_description(hkl: HKL) -> Option<String> {
    let f = load_imm32()?;
    let mut buf = [0u16; 128];
    let n = unsafe { f(hkl, buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 {
        return None;
    }
    let s = String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())])
        .trim_end_matches('\0')
        .trim()
        .to_string();
    if s.is_empty() {
        None
    } else {
        Some(s)
    }
}

/// 注册表 HKLM\SYSTEM\CurrentControlSet\Control\Keyboard Layouts\{布局ID}
/// 的 Layout Text —— 搜狗/QQ 等第三方 IME 把中文名写在这里，
/// 即使 ImmGetDescriptionW 返回空也能拿到。布局 ID = HKL 高 16 位。
fn layout_text(hkl: HKL) -> Option<String> {
    let raw = hkl as usize as u32;
    let sub = format!(
        "SYSTEM\\CurrentControlSet\\Control\\Keyboard Layouts\\{:04X}{:04X}",
        raw >> 16,
        raw & 0xFFFF
    );
    unsafe {
        let mut hk: HKEY = std::ptr::null_mut();
        let sk = wide(&sub);
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, sk.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut hk) != 0
            || hk.is_null()
        {
            return None;
        }
        let name = wide("Layout Text");
        let mut ty: u32 = 0;
        let mut buf = vec![0u8; 512];
        let mut cb = buf.len() as u32;
        let rc = RegQueryValueExW(
            hk,
            name.as_ptr(),
            std::ptr::null(),
            &mut ty,
            buf.as_mut_ptr(),
            &mut cb,
        );
        RegCloseKey(hk);
        if rc != 0 || cb < 2 {
            return None;
        }
        let w: Vec<u16> = buf[..cb as usize]
            .chunks_exact(2)
            .map(|c| u16::from_ne_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&w)
            .trim_end_matches('\0')
            .trim()
            .to_string();
        // 间接字符串（@%SystemRoot%\system32\input.dll,-5000）没法直接显示，交兜底
        if s.is_empty() || s.starts_with('@') {
            None
        } else {
            Some(s)
        }
    }
}

/// 输入法真实显示名：IME 描述 → 注册表 Layout Text → 语言名兜底。
/// 返回 (名字, 是否只是语言名兜底)。
fn ime_display_name_full(hkl: HKL) -> (String, bool) {
    if let Some(s) = imm_description(hkl) {
        return (s, false);
    }
    if let Some(s) = layout_text(hkl) {
        return (s, false);
    }
    (lang_name(hkl), true)
}

pub fn ime_display_name(hkl: HKL) -> String {
    ime_display_name_full(hkl).0
}

/* ---- TSF 文本服务（搜狗 / 微软拼音 / QQ 拼音…现代输入法全走这条） ----
 * 这类输入法**不在 GetKeyboardLayoutList 的 HKL 列表里**（实测：装了搜狗
 * 五笔的机器上 HKL 只有「中文(简体)」「英文」两项），只能读注册表：
 *   HKLM\SOFTWARE\Microsoft\CTF\TIP\{CLSID}\LanguageProfile\0x{langid}\{ProfileGUID}
 *   → Description = "搜狗五笔&拼音"
 * 激活走 COM：ITfInputProcessorProfileMgr::ActivateProfile。 */

/// 一个可切换的输入法（老式 HKL 或 TSF 文本服务）
#[derive(Clone, Copy)]
pub enum ImeKind {
    Hkl(HKL),
    Tsf {
        langid: u16,
        clsid: GUID,
        profile: GUID,
    },
}

// HKL 是裸指针（*mut c_void），本身不实现 Send。这里只把它当句柄缓存，
// 缓存仅在进程内跨线程共享、不解引用，故手动标记 Send。
unsafe impl Send for ImeKind {}

#[derive(Clone)]
pub struct ImeItem {
    pub name: String,
    pub kind: ImeKind,
}

/* CLSID_TF_InputProcessorProfiles / IID_ITfInputProcessorProfileMgr */
const CLSID_TF_INPUT_PROCESSOR_PROFILES: GUID = GUID {
    data1: 0x33c53a50,
    data2: 0xf456,
    data3: 0x4884,
    data4: [0xb0, 0x49, 0x85, 0xfd, 0x64, 0x3e, 0xcf, 0xed],
};
const IID_ITF_INPUT_PROCESSOR_PROFILE_MGR: GUID = GUID {
    data1: 0x71c6e74c,
    data2: 0x0f28,
    data3: 0x11d8,
    data4: [0xa8, 0x2a, 0x00, 0x06, 0x5b, 0x84, 0x43, 0x5c],
};

/// TSF 列表缓存：读注册表要遍历几十个键，不能每帧做（浮层每帧重绘）。
/// 打开输入法菜单时调 ime_refresh() 失效一次即可。
static TSF_CACHE: Mutex<Option<Vec<ImeItem>>> = Mutex::new(None);

pub fn ime_refresh() {
    *TSF_CACHE.lock().unwrap() = None;
}

/// 解析 "{E7EA138F-69F8-11D7-A6EA-00065B844310}"
fn parse_guid(s: &str) -> Option<GUID> {
    let t = s.trim().trim_start_matches('{').trim_end_matches('}');
    let p: Vec<&str> = t.split('-').collect();
    if p.len() != 5 || p[0].len() != 8 || p[1].len() != 4 || p[2].len() != 4 {
        return None;
    }
    let tail: String = p[3..].concat();
    if tail.len() != 16 {
        return None;
    }
    let mut d4 = [0u8; 8];
    for i in 0..8 {
        d4[i] = u8::from_str_radix(&tail[i * 2..i * 2 + 2], 16).ok()?;
    }
    Some(GUID {
        data1: u32::from_str_radix(p[0], 16).ok()?,
        data2: u16::from_str_radix(p[1], 16).ok()?,
        data3: u16::from_str_radix(p[2], 16).ok()?,
        data4: d4,
    })
}

/// "0x00000804" → 0x0804
fn parse_langid(s: &str) -> Option<u16> {
    let t = s.trim().trim_start_matches("0x").trim_start_matches("0X");
    u16::from_str_radix(t, 16).ok()
}

fn reg_subkeys(hk: HKEY) -> Vec<String> {
    let mut out = Vec::new();
    let mut i = 0u32;
    loop {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        let rc = unsafe {
            windows_sys::Win32::System::Registry::RegEnumKeyExW(
                hk,
                i,
                buf.as_mut_ptr(),
                &mut len,
                std::ptr::null(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        if rc != 0 {
            break;
        }
        out.push(String::from_utf16_lossy(&buf[..len as usize]));
        i += 1;
    }
    out
}

fn reg_open(parent: HKEY, sub: &str) -> Option<HKEY> {
    unsafe {
        let mut hk: HKEY = std::ptr::null_mut();
        let s = wide(sub);
        if RegOpenKeyExW(parent, s.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut hk) != 0
            || hk.is_null()
        {
            return None;
        }
        Some(hk)
    }
}

fn reg_str(hk: HKEY, value: &str) -> Option<String> {
    unsafe {
        let name = wide(value);
        let mut ty: u32 = 0;
        let mut buf = vec![0u8; 1024];
        let mut cb = buf.len() as u32;
        if RegQueryValueExW(
            hk,
            name.as_ptr(),
            std::ptr::null(),
            &mut ty,
            buf.as_mut_ptr(),
            &mut cb,
        ) != 0
            || cb < 2
        {
            return None;
        }
        let w: Vec<u16> = buf[..cb as usize]
            .chunks_exact(2)
            .map(|c| u16::from_ne_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&w)
            .trim_end_matches('\0')
            .trim()
            .to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

/// 读注册表枚举 TSF 输入法（不走 COM，稳；描述就是 Windows 语言栏显示的名字）
fn tsf_list_uncached() -> Vec<ImeItem> {
    let mut out: Vec<ImeItem> = Vec::new();
    let Some(tip) = reg_open(HKEY_LOCAL_MACHINE, "SOFTWARE\\Microsoft\\CTF\\TIP") else {
        return out;
    };
    for clsid_s in reg_subkeys(tip) {
        let Some(clsid) = parse_guid(&clsid_s) else {
            continue;
        };
        let Some(lp) = reg_open(tip, &format!("{}\\LanguageProfile", clsid_s)) else {
            continue;
        };
        for lang_s in reg_subkeys(lp) {
            let Some(langid) = parse_langid(&lang_s) else {
                continue;
            };
            let Some(lk) = reg_open(lp, &lang_s) else {
                continue;
            };
            for prof_s in reg_subkeys(lk) {
                let Some(profile) = parse_guid(&prof_s) else {
                    continue;
                };
                let Some(pk) = reg_open(lk, &prof_s) else {
                    continue;
                };
                let name = reg_str(pk, "Description").unwrap_or_default();
                unsafe { RegCloseKey(pk) };
                // 有 Description 的才是真输入法；空壳子键（组件/校正器）跳过
                if name.is_empty() {
                    continue;
                }
                out.push(ImeItem {
                    name,
                    kind: ImeKind::Tsf {
                        langid,
                        clsid,
                        profile,
                    },
                });
            }
            unsafe { RegCloseKey(lk) };
        }
        unsafe { RegCloseKey(lp) };
    }
    unsafe { RegCloseKey(tip) };
    out
}

fn tsf_items() -> Vec<ImeItem> {
    let mut c = TSF_CACHE.lock().unwrap();
    if let Some(v) = c.as_ref() {
        return v.clone();
    }
    let v = tsf_list_uncached();
    *c = Some(v.clone());
    v
}

/// 用户最后一次主动选择的输入法名。
///
/// **为什么需要它**：用户反馈「桌面环境下搜狗输入法不显示，只要我打开一个
/// 应用程序搜狗输入法就会出现」。原因是 `ime_current()` 读的是**前台窗口所在
/// 线程**的 HKL —— 桌面状态下前台窗口是 Progman/WorkerW，它那条线程的键盘
/// 布局永远只是基础布局（0804 中文 / 0409 英文），而搜狗这类 TSF 输入法
/// **根本不在 HKL 列表里**；只有真正打开一个应用、那条线程 Activate 了 TSF
/// profile 之后，全局输入法状态才会变成搜狗。桌面时没有这个信号，于是只能
/// 显示「中文(简体)」。这里把用户点过的选择记住，桌面时用它兜底。
static LAST_IME: Mutex<Option<String>> = Mutex::new(None);

/// `ime_current()` 的结果缓存。`view()` 每帧都会调它，而 TSF 查询要
/// CoCreateInstance + 读注册表，太频繁不值当；400ms 内直接复用。
static IME_CACHE: Mutex<Option<(std::time::Instant, String)>> = Mutex::new(None);

/// 当前输入法全名。三级来源，越靠前越准：
///   ① TSF 当前活动 profile（`ITfInputProcessorProfileMgr::GetActiveProfile`）
///      —— 最准，能直接读出「搜狗五笔&拼音」；本线程 COM 模式不兼容时跳过。
///   ② 前台窗口所在线程的 HKL —— 用户在记事本里切了输入法也能同步。
///   ③ 用户上次的选择（LAST_IME）—— 桌面状态下兜底。
///
/// ★ 关键修正（用户反馈「桌面默认看不到搜狗」）：
///   `GetActiveProfile` 查的是**本进程会话**的活动 profile。桌面上没有前台
///   应用时，它返回的是 ZYWBoot 自己的默认状态（往往是「英语(美国)」或
///   「中文(简体)」），会**把真实的用户选择盖掉**。所以这里加一条判定：
///   当前台是桌面（Progman/WorkerW）或本程序自己时，**优先信 ③ LAST_IME**。
pub fn ime_current() -> String {
    if let Some((t, s)) = IME_CACHE.lock().unwrap().as_ref() {
        if t.elapsed() < std::time::Duration::from_millis(400) {
            return s.clone();
        }
    }
    let s = ime_current_uncached();
    *IME_CACHE.lock().unwrap() = Some((std::time::Instant::now(), s.clone()));
    s
}

/// 前台窗口是否是「没有输入焦点的容器」（桌面 / 本程序自己 / 任务栏）。
/// 这类窗口的 HKL 永远只是语言默认值，不能反映用户实际选的输入法。
///
/// 判定以**窗口类名**为主（Progman/WorkerW/Shell_TrayWnd），
/// 不要用「标题为空」当条件 —— 很多正常程序在切换标题的瞬间标题就是空的，
/// 那样会把它误判成桌面。
fn foreground_is_ime_less() -> bool {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return true;
        }
        // 本程序自己
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(fg, &mut pid);
        if pid == std::process::id() {
            return true;
        }
        // 窗口类名：桌面容器 / 系统任务栏
        let mut cbuf = [0u16; 128];
        let cn = windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(
            fg,
            cbuf.as_mut_ptr(),
            cbuf.len() as i32,
        );
        if cn > 0 {
            let cls = String::from_utf16_lossy(&cbuf[..cn as usize]);
            if cls == "Progman"
                || cls == "WorkerW"
                || cls == "Shell_TrayWnd"
                || cls == "Shell_SecondaryTrayWnd"
                || cls == "Windows.UI.Core.CoreWindow" // 桌面/开始菜单的 UWP 外壳
            {
                return true;
            }
        }
        false
    }
}

/// ★ 最近一个「不是本程序、也不是桌面」的前台窗口。
///
/// **为什么必须要它**：用户点我们语言栏的那一瞬间，前台窗口已经变成
/// ZYWBoot 自己（我们的窗口是置顶的任务栏）。这时若把
/// `WM_INPUTLANGCHANGEREQUEST` 发给 `GetForegroundWindow()`，等于**发给自己**，
/// 输入法当然纹丝不动 —— 这就是「点了半天选不中」的真正原因。
/// 系统自带的语言栏同样要「记住上一个活动窗口」，切换时把消息投给它。
/// 所以这里在每次 Tick 里持续记录「上一个真正在用的应用窗口」。
static LAST_APP_FG: Mutex<isize> = Mutex::new(0);

/// 每次 Tick 调一次：记住最近一个非本程序、非桌面的前台窗口
pub fn remember_foreground() {
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_null() {
            return;
        }
        if !foreground_is_ime_less() {
            *LAST_APP_FG.lock().unwrap() = fg as isize;
        }
    }
}

/// 取「最近在用的应用窗口」（没有就回落到当前前台窗口）
pub fn last_app_foreground() -> isize {
    let v = *LAST_APP_FG.lock().unwrap();
    if v != 0 {
        return v;
    }
    unsafe { GetForegroundWindow() as isize }
}

fn ime_current_uncached() -> String {
    let ime_less = foreground_is_ime_less();
    // ★ 桌面/自己 → 用户上次的选择最可信（TSF 活动 profile 会是本进程的默认值，
    //   前台 HKL 也只是语言默认，两者都会把用户真实选的搜狗盖掉）
    if ime_less {
        if let Some(c) = LAST_IME.lock().unwrap().clone() {
            return c;
        }
    }
    // ① TSF 当前活动 profile
    if let Some(n) = tsf_active_name() {
        return n;
    }
    // ② 前台窗口线程的键盘布局
    let hkl = unsafe {
        let fg = GetForegroundWindow();
        let tid = if fg.is_null() {
            0
        } else {
            GetWindowThreadProcessId(fg, std::ptr::null_mut())
        };
        GetKeyboardLayout(tid)
    };
    let (name, fallback) = ime_display_name_full(hkl);
    if !fallback {
        // 拿到了输入法自己的名字（搜狗 / 微软拼音 / English…）
        return name;
    }
    // ③ 只是「中文(简体)」这类语言名兜底 → 用用户上次的选择
    if let Some(c) = LAST_IME.lock().unwrap().clone() {
        return c;
    }
    name
}

/// 语言格上的短名（格子只够 2 个汉字）：
/// 「搜狗拼音输入法」→「搜狗」；「中文(简体)」→「中文」；「英语(美国)」→「EN」
pub fn ime_short() -> String {
    let s = ime_current();
    // 英语一律显示 EN（用户明确要求语言栏有「默认英语」的直观表示）
    if s.starts_with("英语") || s.starts_with("英文") || s.eq_ignore_ascii_case("english") {
        return "EN".into();
    }
    let t: String = s.chars().take(2).collect();
    if t.is_ascii() {
        t.to_uppercase()
    } else {
        t
    }
}

/// 已装输入法列表：HKL（老式）+ TSF（搜狗这类现代输入法），按名字去重。
///
/// 两条关键过滤规则：
///  ① TSF 侧：注册表里几十个 TIP 全都挂着 LanguageProfile（实测本机 30 项，
///     含阿姆哈拉语/泰米尔语/越南语/语音识别/平板校正等），但用户实际只装了
///     少数几种语言。**只保留 langid 出现在 HKL 列表里的 TSF 项**，即
///     「用户真的装了这门语言」——本机因此从 30 项缩到中文的 3 项。
///  ② HKL 侧：若某个 HKL 只拿到语言名兜底（「中文(简体)」），而同一语言已有
///     TSF 输入法（微软拼音 / 搜狗…），就跳过它 —— 否则列表里会同时出现
///     「中文(简体)」和「搜狗五笔&拼音」，前者是后者的旧式表示，看着像重复。
pub fn ime_list() -> Vec<ImeItem> {
    let mut out: Vec<ImeItem> = Vec::new();
    let mut hkl_items: Vec<(String, HKL, bool)> = Vec::new();
    let mut lang_ids: Vec<u16> = Vec::new();

    let n = unsafe { GetKeyboardLayoutList(0, std::ptr::null_mut()) };
    if n > 0 {
        let mut v: Vec<HKL> = vec![std::ptr::null_mut(); n as usize];
        let got = unsafe { GetKeyboardLayoutList(n, v.as_mut_ptr()) };
        v.truncate(got.max(0) as usize);
        for h in v {
            let (name, fallback) = ime_display_name_full(h);
            lang_ids.push((h as usize as u16) & 0xFFFF);
            hkl_items.push((name, h, fallback));
        }
    }

    let tsf = tsf_items();
    for (name, h, fallback) in hkl_items {
        if fallback {
            let langid = (h as usize as u16) & 0xFFFF;
            if tsf
                .iter()
                .any(|i| matches!(i.kind, ImeKind::Tsf { langid: l, .. } if l == langid))
            {
                continue;
            }
        }
        if out.iter().any(|i| i.name == name) {
            continue;
        }
        out.push(ImeItem {
            name,
            kind: ImeKind::Hkl(h),
        });
    }
    for it in tsf {
        if let ImeKind::Tsf { langid, .. } = it.kind {
            // 只保留「已安装语言」的输入法（HKL 为空时不过滤，宁可多显示）
            if !lang_ids.is_empty() && !lang_ids.contains(&langid) {
                continue;
            }
        }
        if out.iter().any(|i| i.name == it.name) {
            continue;
        }
        out.push(it);
    }

    /* ★ 保证「英语(美国)」一定在列表里。
     * 用户反馈「语言栏里面没有默认英语」。本机 HKL 列表其实有 04090409，
     * 但换个机器就可能没有（只装了中文），或它的名字被别的项挤掉 ——
     * 一旦列表里没有英语，用户切到中文输入法后就**再也切不回来**。
     * 00000409（美式键盘）是 Windows 内置布局，HKL 直接按
     * 「低 16 位 = 语言 ID，高 16 位 = 布局 ID」构造即可，不需要 LoadKeyboardLayout。 */
    const HKL_EN_US: usize = 0x0409_0409;
    let has_en = out.iter().any(|i| {
        matches!(i.kind, ImeKind::Hkl(h) if ((h as usize as u32) & 0xFFFF) == 0x0409)
    });
    if !has_en {
        out.push(ImeItem {
            name: "英语(美国)".into(),
            kind: ImeKind::Hkl(HKL_EN_US as HKL),
        });
    }
    out
}

/// 把「切换到某个键盘布局」这件事真正落到**用户正在用的那个应用窗口**身上。
///
/// ★ 核心教训（用户实测「点托盘切不了、只有 Ctrl+Shift 能切」）：
///   1. `ActivateKeyboardLayout` **只影响本进程**（ZYWBoot 自己），前台应用不变；
///   2. 把 `WM_INPUTLANGCHANGEREQUEST` 发给 `GetForegroundWindow()` —— **错**！
///      用户点我们语言栏的那一瞬间，前台已经变成 ZYWBoot 自己（置顶任务栏），
///      消息等于发给自己，输入法纹丝不动。实测：发完 HKL 一点没变。
///   3. 正确目标 = **最近一个真正在用的应用窗口**（`LAST_APP_FG`，由
///      `remember_foreground()` 每次 Tick 记录）。系统自带语言栏也是这么做的。
///   4. 目标窗口除了同步 `SendMessageTimeout`，再补一发 `PostMessage` ——
///      有些程序只在消息队列里处理这条消息，同步投递会被直接丢弃。
unsafe fn post_lang_change_to_focus(hkl: HKL) -> bool {
    const WM_INPUTLANGCHANGEREQUEST: u32 = 0x0050;

    // ★ 先确保这个布局在本会话里真的加载过。
    //   构造出来的 HKL（如英语 04090409）若从未 LoadKeyboardLayout，
    //   目标线程不认这个布局，WM_INPUTLANGCHANGEREQUEST 会被**静默丢弃** ——
    //   表现就是「切到中文后再也切不回英语」，而日志还写着切换成功。
    let klid = format!("{:08X}", hkl as usize as u32);
    let wkl = wide(&klid);
    LoadKeyboardLayoutW(wkl.as_ptr(), KLF_ACTIVATE);

    let mut hit = false;
    let me = std::process::id();

    // 目标集合：① 记住的应用窗口（首选） ② 当前前台（若非同一个）
    let remembered = *LAST_APP_FG.lock().unwrap() as HWND;
    let fg = GetForegroundWindow();
    let mut targets: Vec<HWND> = Vec::new();
    for t in [remembered, fg] {
        if t.is_null() || t == 0xFFFFusize as HWND {
            continue;
        }
        if targets.contains(&t) || IsWindow(t) == 0 {
            continue; // 窗口可能已被关闭，HWND 还会被系统复用
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(t, &mut pid);
        if pid == me {
            continue; // 发给自己毫无意义（用户点托盘时前台就是我们自己）
        }
        targets.push(t);
    }
    let had_target = !targets.is_empty();

    for t in targets {
        let mut res: usize = 0;
        let r = SendMessageTimeoutW(
            t,
            WM_INPUTLANGCHANGEREQUEST,
            1, // wParam = BOOL bSysCharSet
            hkl as LPARAM,
            SMTO_ABORTIFHUNG,
            300,
            &mut res,
        );
        if r != 0 {
            hit = true;
        }
        // 补一发异步投递（有些程序只认消息队列）
        PostMessageW(t, WM_INPUTLANGCHANGEREQUEST, 1, hkl as LPARAM);
    }

    // 兜底：没命中才广播。广播会敲一遍所有顶层窗口，卡住的窗口最多拖 120ms，
    // 所以只在真正没送到的时候做，不要每次都跑。
    if !hit {
        SendMessageTimeoutW(
            0xFFFF as usize as HWND, // HWND_BROADCAST
            WM_INPUTLANGCHANGEREQUEST,
            1,
            hkl as LPARAM,
            SMTO_ABORTIFHUNG,
            120,
            std::ptr::null_mut(),
        );
    }

    // 本进程也切一下，语言格立即跟着变
    ActivateKeyboardLayout(hkl, KLF_SETFORPROCESS);

    // 桌面上没有应用窗口可投递时不算失败：这条布局已经在本会话激活，
    // 语言格该跟着变，新开的程序也会继承。只有「明明有目标却一个都没送到」
    // 才算失败，这样语言格才不会显示切过去了、实际没切。
    hit || !had_target
}

/// 老式 HKL 输入法切换：返回是否至少投递成功一个目标窗口
pub fn ime_select(hkl: HKL) -> bool {
    unsafe { post_lang_change_to_focus(hkl) }
}

/// 取「某个语言 ID」当前可用的 HKL（用于 TSF 切换时先把语言切过去）。
/// 搜狗挂在 0804（中文）语言下 → 返回 08040804。
fn hkl_of_langid(langid: u16) -> Option<HKL> {
    let n = unsafe { GetKeyboardLayoutList(0, std::ptr::null_mut()) };
    if n <= 0 {
        return None;
    }
    let mut v: Vec<HKL> = vec![std::ptr::null_mut(); n as usize];
    let got = unsafe { GetKeyboardLayoutList(n, v.as_mut_ptr()) };
    v.truncate(got.max(0) as usize);
    // 先找语言 ID 完全匹配的
    for &h in &v {
        if ((h as usize as u32) & 0xFFFF) as u16 == langid {
            return Some(h);
        }
    }
    // 再按「构造一个该语言的默认 HKL」兜底（低 16 位 = 语言 ID）
    let made = (langid as usize) | ((langid as usize) << 16);
    Some(made as HKL)
}

/* ==================== TSF 输入法：激活 + 读当前活动 profile ====================
 * ITfInputProcessorProfileMgr 的**真实 vtable**（逐行核对 msctf.h 10.0.16299.0，
 * 注意 MSDN 的方法列表是按字母排序的，**不是** vtable 顺序）：
 *     0 QueryInterface      1 AddRef              2 Release
 *     3 ActivateProfile     4 DeactivateProfile   5 GetProfile
 *     6 EnumProfiles        7 ReleaseInputProcessor
 *     8 RegisterProfile     9 UnregisterProfile  10 GetActiveProfile
 *
 * ★ 两个把「点搜狗没反应」做实的前提：
 *   ① vtable 下标按上面这张表。GetActiveProfile 是 **10**（两个参数：
 *      REFGUID catid + TF_INPUTPROCESSORPROFILE*），不是 6。
 *   ② msctf 里这个类的 ThreadingModel = **Apartment**，线程必须先
 *      CoInitializeEx(COINIT_APARTMENTTHREADED)。iced 的主线程若已被 winit
 *      初始化成 MTA，CoCreateInstance 直接返回 0x80040154
 *      (REGDB_E_CLASSNOTREG) —— 表现就是「点了没反应」。
 *      → 本线程不兼容时改开一条独立 STA 线程。ActivateProfile 的作用域是
 *      TF_IPPMF_FORSESSION（当前桌面所有线程），从哪条线程调都一样。 */

const GUID_TFCAT_TIP_KEYBOARD: GUID = GUID {
    data1: 0x34745c63,
    data2: 0xb2f0,
    data3: 0x4784,
    data4: [0x8b, 0x67, 0x5e, 0x12, 0xc8, 0x70, 0x1a, 0x31],
};

const TF_PROFILETYPE_INPUTPROCESSOR: u32 = 1;
const TF_IPPMF_ENABLEPROFILE: u32 = 0x0000_0001;
const TF_IPPMF_FORSESSION: u32 = 0x2000_0000;

/// TF_INPUTPROCESSORPROFILE（msctf.h，x64 下 sizeof = 56）
#[repr(C)]
#[derive(Clone, Copy)]
struct TfIppProfile {
    profile_type: u32,
    langid: u16,
    clsid: GUID,
    guid_profile: GUID,
    hkl: *mut std::ffi::c_void,
    flags: u32,
}

type ActivateProfileF = unsafe extern "system" fn(
    *mut std::ffi::c_void,
    u32,
    u16,
    *const GUID,
    *const GUID,
    *mut std::ffi::c_void,
    u32,
) -> i32;
type GetActiveProfileF =
    unsafe extern "system" fn(*mut std::ffi::c_void, *const GUID, *mut TfIppProfile) -> i32;
type ReleaseF = unsafe extern "system" fn(*mut std::ffi::c_void) -> u32;

/// 在本线程创建 ITfInputProcessorProfileMgr。
/// 返回 `(接口指针, 是否需要在用完后 CoUninitialize)`；
/// `None` = 本线程的 COM 模式装不下这个类（调用方需要换线程）。
fn tsf_mgr() -> Option<(*mut std::ffi::c_void, bool)> {
    use windows_sys::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CoUninitialize, CLSCTX_INPROC_SERVER,
        COINIT_APARTMENTTHREADED,
    };
    unsafe {
        let hr = CoInitializeEx(std::ptr::null(), COINIT_APARTMENTTHREADED as u32);
        // 0x80010106 = RPC_E_CHANGED_MODE：本线程已经是别的套间（MTA）
        if hr == 0x8001_0106u32 as i32 {
            return None;
        }
        let own = hr == 0 || hr == 1; // S_OK / S_FALSE
        let mut p: *mut std::ffi::c_void = std::ptr::null_mut();
        let hr2 = CoCreateInstance(
            &CLSID_TF_INPUT_PROCESSOR_PROFILES,
            std::ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_ITF_INPUT_PROCESSOR_PROFILE_MGR,
            &mut p,
        );
        if hr2 < 0 || p.is_null() {
            if own {
                CoUninitialize();
            }
            return None;
        }
        Some((p, own))
    }
}

fn tsf_release(p: *mut std::ffi::c_void, own: bool) {
    unsafe {
        let vt = *(p as *const *const usize);
        let release: ReleaseF = std::mem::transmute(*vt.add(2));
        release(p);
        if own {
            windows_sys::Win32::System::Com::CoUninitialize();
        }
    }
}

/// 读 TSF 侧「当前活动输入法」的显示名。
/// `GetActiveProfile(GUID_TFCAT_TIP_KEYBOARD)` = vtable 第 10 个方法。
fn tsf_active_name() -> Option<String> {
    let (p, own) = tsf_mgr()?;
    unsafe {
        let vt = *(p as *const *const usize);
        let get: GetActiveProfileF = std::mem::transmute(*vt.add(10));
        let mut pr: TfIppProfile = std::mem::zeroed();
        let hr = get(p, &GUID_TFCAT_TIP_KEYBOARD, &mut pr);
        tsf_release(p, own);
        if hr < 0 || pr.profile_type != TF_PROFILETYPE_INPUTPROCESSOR {
            return None;
        }
        tsf_name_of(&pr.clsid, &pr.guid_profile, pr.langid)
    }
}

/// GUID → "{XXXXXXXX-XXXX-XXXX-XXXX-XXXXXXXXXXXX}"（CTF\TIP 的键名格式）
fn guid_str(g: &GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        g.data1,
        g.data2,
        g.data3,
        g.data4[0],
        g.data4[1],
        g.data4[2],
        g.data4[3],
        g.data4[4],
        g.data4[5],
        g.data4[6],
        g.data4[7]
    )
}

/// 按 (CLSID, langid, ProfileGUID) 精确查一个 TSF 输入法的 Description
fn tsf_name_of(clsid: &GUID, profile: &GUID, langid: u16) -> Option<String> {
    let sub = format!(
        "SOFTWARE\\Microsoft\\CTF\\TIP\\{}\\LanguageProfile\\0x{:04X}\\{}",
        guid_str(clsid),
        langid,
        guid_str(profile)
    );
    let hk = reg_open(HKEY_LOCAL_MACHINE, &sub)?;
    let n = reg_str(hk, "Description");
    unsafe { RegCloseKey(hk) };
    n
}

/// 激活一个 TSF 输入法。本线程 COM 模式不兼容时改开一条独立 STA 线程。
fn tsf_activate(langid: u16, clsid: &GUID, profile: &GUID) -> bool {
    let (c, pf) = (*clsid, *profile);
    if let Some(ok) = tsf_activate_here(langid, &c, &pf) {
        return ok;
    }
    std::thread::spawn(move || tsf_activate_here(langid, &c, &pf).unwrap_or(false))
        .join()
        .unwrap_or(false)
}

/// 在本线程尝试激活；`None` = 本线程 COM 模式不兼容（调用方需换线程）
fn tsf_activate_here(langid: u16, clsid: &GUID, profile: &GUID) -> Option<bool> {
    let (p, own) = tsf_mgr()?;
    unsafe {
        let vt = *(p as *const *const usize);
        // vtable[3] = ActivateProfile
        let activate: ActivateProfileF = std::mem::transmute(*vt.add(3));
        let hr = activate(
            p,
            TF_PROFILETYPE_INPUTPROCESSOR,
            langid,
            clsid,
            profile,
            std::ptr::null_mut(),
            // FORSESSION = 当前桌面所有线程都切（点语言栏就是要系统级切换）
            TF_IPPMF_FORSESSION | TF_IPPMF_ENABLEPROFILE,
        );
        tsf_release(p, own);
        Some(hr >= 0)
    }
}

/// 切换输入法（HKL 或 TSF 都走这里）
///
/// ★ TSF（搜狗这类）的正确切法：
///   光调 `ITfInputProcessorProfileMgr::ActivateProfile` **只是把本进程**
///   （ZYWBoot 自己）的输入法换了，前台应用/桌面完全不受影响 —— 这正是
///   「点半天选不中」的原因。正确顺序是两步：
///     ① 先用 `WM_INPUTLANGCHANGEREQUEST` 把**前台窗口**的语言切到搜狗所属的
///        语言（中文 0804）—— 这一步等同于用户按 Ctrl+Shift；
///     ② 再 `ActivateProfile` 指定「该语言下用搜狗这个 profile」。
///   两步合起来才是完整的「切到搜狗」。桌面（无前台应用）时第 ① 步落不到实处，
///   但 ② 仍会改会话级 profile，配合 LAST_IME 至少语言格显示正确。
pub fn ime_select_item(it: &ImeItem) -> bool {
    let ok = match it.kind {
        ImeKind::Hkl(h) => {
            // ★ 之前这里无条件 true，切换失败也报「成功」，
            //   于是语言格显示切过去了、实际没切 —— 现在把真实结果传上来。
            ime_select(h)
        }
        ImeKind::Tsf {
            langid,
            clsid,
            profile,
        } => {
            // ① 先把前台窗口的语言切过去（搜狗挂在 0804 中文下）
            if let Some(h) = hkl_of_langid(langid) {
                unsafe { post_lang_change_to_focus(h) };
            }
            // ② 再指定该语言下用搜狗这个 profile
            tsf_activate(langid, &clsid, &profile)
        }
    };
    // 记住选择：桌面状态下没有前台应用窗口，HKL 只能读到基础布局，
    // 靠这份缓存才能把「搜狗」显示出来（见 ime_current 的 ③）。
    // ★ 只在真的切成功时记：否则语言格会显示一个「已经切过去」的假象。
    if ok {
        *LAST_IME.lock().unwrap() = Some(it.name.clone());
    }
    *IME_CACHE.lock().unwrap() = None; // 立刻重算，语言格马上变
    ok
}

/* ============================ 小工具 ============================ */
pub fn exe_stem(p: &Path) -> String {
    p.file_stem()
        .map(|s| s.to_string_lossy().to_string())
        .unwrap_or_default()
}

/// 目录里的文件是否有效（排除 INVALID_HANDLE_VALUE 之类的边界）
pub fn exists(p: &Path) -> bool {
    p.exists() && p != Path::new("") && !p.as_os_str().is_empty()
}

/// 组合「路径 + 参数」为一个带引号的命令行
pub fn cmdline(exe: &Path, args: &str) -> String {
    if args.is_empty() {
        format!("\"{}\"", exe.display())
    } else {
        format!("\"{}\" {}", exe.display(), args)
    }
}

#[allow(dead_code)]
pub fn unused_invalid_handle() -> isize {
    INVALID_HANDLE_VALUE as isize
}

/* ============================ 分辨率 / DPI ============================ */
/* 界面要兼容多分辨率，图标坐标必须相对「客户区实际尺寸」算，不能写死 1280x800。
 * 这里用 Win32 直接问窗口要客户区大小，拿不到时回落到默认值。
 * 客户区 = 去掉标题栏和边框后的可绘制区域，也就是 iced 里 content 区域。 */

/// 让进程感知 DPI，避免 Win32 把高 DPI 尺寸虚拟化。与 iced 的缩放互不冲突，
/// 只是保证 GetClientRect / GetDeviceCaps 拿到的是真实物理像素。
pub fn enable_dpi_awareness() {
    // 失败无所谓：新系统默认已 Per-Monitor DPI Aware
    unsafe {
        let _ = SetProcessDPIAware();
    }
}

/// 主屏尺寸（物理像素），用于算初始窗口大小。取不到时返回 None。
pub fn screen_size() -> Option<(u32, u32)> {
    unsafe {
        let x = GetSystemMetrics(SM_CXSCREEN);
        let y = GetSystemMetrics(SM_CYSCREEN);
        if x > 0 && y > 0 {
            Some((x as u32, y as u32))
        } else {
            None
        }
    }
}

/// 系统 DPI（每英寸点数），96 = 100% 缩放。取不到时按 96 处理。
pub fn dpi() -> u32 {
    unsafe {
        let hdc = GetDC(std::ptr::null_mut());
        if !hdc.is_null() {
            let d = GetDeviceCaps(hdc, LOGPIXELSX as i32);
            let _ = ReleaseDC(std::ptr::null_mut(), hdc);
            if d > 0 {
                return d as u32;
            }
        }
    }
    96
}

/* ============================ 窗口枚举（任务栏运行中程序） ============================
 * 用户需求：「任务栏打开新程序后要出现对应的程序图标」。
 * 之前任务栏只有固定的托盘格 + 开始按钮，压根没有「运行中程序」这一段，
 * 所以打开任何程序都不会在任务栏出现条目。这里用 EnumWindows 枚举所有可见、
 * 有标题、且不属于本进程的顶层窗口。
 */

/// 任务栏上的一个「运行中程序」
#[derive(Clone)]
pub struct WindowItem {
    pub hwnd: isize,
    pub title: String,
    /// 最小化了（任务栏上显示为非激活态）
    pub minimized: bool,
    pub pid: u32,
}

/// EnumWindows 回调的上下文（通过 lparam 传入，避免全局可变状态）
struct EnumCtx {
    out: Vec<WindowItem>,
    self_pid: u32,
}

extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
    unsafe {
        let ctx = &mut *(lparam as *mut EnumCtx);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        // 排除本进程自己的窗口（外壳本身），否则任务栏会列出「竹影清风PE启动核心」
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        if pid == ctx.self_pid {
            return 1;
        }
        // 排除无标题窗口（气泡、右键菜单等不是应用）
        let len = GetWindowTextLengthW(hwnd);
        if len <= 0 {
            return 1;
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        let title = String::from_utf16_lossy(&buf[..len as usize]).trim().to_string();
        if title.is_empty() {
            return 1;
        }
        // 排除工具窗口（托盘通知区、浮动小面板、IME 状态条等，PE 里系统会开很多这种）
        let exstyle = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if exstyle & WS_EX_TOOLWINDOW != 0 {
            return 1;
        }
        // 排除有属主（owner）的窗口：对话框、子面板不是独立应用
        if GetWindow(hwnd, GW_OWNER) != 0 as HWND {
            return 1;
        }
        // 排除零尺寸窗口（不可见占位，PE 外壳/驱动常注册这种）
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(hwnd, &mut rc) != 0 {
            if rc.right - rc.left <= 0 || rc.bottom - rc.top <= 0 {
                return 1;
            }
        }
        ctx.out.push(WindowItem {
            hwnd: hwnd as isize,
            title,
            minimized: IsIconic(hwnd) != 0,
            pid,
        });
    }
    1
}

/// 枚举当前所有可见的顶层窗口（任务栏「运行中程序」列表）。
/// 每次 Tick 调一次即可（几十个窗口，开销可忽略）。
pub fn list_windows() -> Vec<WindowItem> {
    let mut ctx = EnumCtx { out: Vec::new(), self_pid: unsafe { GetCurrentProcessId() } };
    unsafe {
        EnumWindows(Some(enum_proc), &mut ctx as *mut EnumCtx as LPARAM);
    }
    ctx.out.sort_by(|a, b| a.hwnd.cmp(&b.hwnd));
    ctx.out
}

/* ============================ 启动核心窗口置底 ============================
 * ZYWBoot 是「桌面外壳」：整窗铺满屏幕，桌面、图标、任务栏都在同一个窗口里。
 * 如果它按普通窗口参与 Z 序，点击任务栏/桌面就会把整窗抬到最前，把刚打开的
 * 应用窗口全部盖住（用户反馈「打开一个新窗口，刚显示的窗口就被掩盖消失」）。
 *
 * 做法：把启动核心插到「最靠下的应用窗口」下面、系统桌面（Progman/WorkerW）上面：
 *   - 有应用窗口时：SetWindowPos(my, 最底层的应用窗口) → 我排在它后面（下面），
 *     所有应用窗口都压在我上面，多窗口可同时显示；
 *   - 没有应用窗口时：HWND_TOP，保证在普通 Windows 测试时也不会被桌面壁纸盖住；
 *   - 不能用 HWND_BOTTOM：那会排到 Progman/WorkerW 下面，正常 Windows 下窗口直接消失。
 * 排除桌面/任务栏/开始菜单等系统窗口以及工具窗口、置顶窗口。 */
struct BottomCtx {
    pid: u32,
    me: isize,
    my_area: i64,
    insert_after: isize,
}

fn win_class_is(hwnd: HWND, name: &str) -> bool {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return false;
    }
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    s == name
}

fn is_shell_class(hwnd: HWND) -> bool {
    // 桌面壁纸/图标、任务栏、开始菜单/搜索、输入法候选等都不是「应用窗口」
    const SHELL: &[&str] = &[
        "Progman",
        "WorkerW",
        "Shell_TrayWnd",
        "Shell_SecondaryTrayWnd",
        "Windows.UI.Core.CoreWindow",
        "ApplicationManager_DesktopShellWindow",
        "Shell_InputSwitchTopLevelWindow",
        "IME",
        "MSCTFIME UI",
        "SysShadow",
        "ForegroundStaging",
        "MultitaskingViewFrame",
        "TaskListThumbnailWnd",
    ];
    SHELL.iter().any(|c| win_class_is(hwnd, c))
}

extern "system" fn bottom_enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
    unsafe {
        let ctx = &mut *(lparam as *mut BottomCtx);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let exstyle = GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32;
        if exstyle & WS_EX_TOOLWINDOW != 0 {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        if GetWindowRect(hwnd, &mut rc) == 0 {
            return 1;
        }
        let w = (rc.right - rc.left).max(0) as i64;
        let h = (rc.bottom - rc.top).max(0) as i64;
        let area = w * h;
        if pid == ctx.pid {
            // 自己：取面积最大的可见顶层窗口作为启动核心主窗口
            if area > ctx.my_area {
                ctx.my_area = area;
                ctx.me = hwnd as isize;
            }
            return 1;
        }
        // 其它进程：只把「普通应用窗口」作为候选；EnumWindows 按 Z 序从上到下，
        // 最后覆盖到的就是当前最靠下的应用窗口。
        if area <= 0 || exstyle & WS_EX_TOPMOST != 0 || is_shell_class(hwnd) {
            return 1;
        }
        ctx.insert_after = hwnd as isize;
    }
    1
}

/// 把 ZYWBoot 主窗口压在「所有应用窗口之下、系统桌面之上」。
/// 不抢焦点、不移动、不改尺寸。
pub fn keep_at_bottom() {
    unsafe {
        let mut ctx = BottomCtx {
            pid: GetCurrentProcessId(),
            me: 0,
            my_area: -1,
            insert_after: 0,
        };
        EnumWindows(Some(bottom_enum_proc), &mut ctx as *mut BottomCtx as LPARAM);
        if ctx.me == 0 {
            return;
        }
        let my = ctx.me as HWND;
        if ctx.insert_after != 0 {
            // 插到最底层应用窗口的后面（下面），但仍在系统桌面之上
            SetWindowPos(
                my,
                ctx.insert_after as HWND,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        } else {
            // 没有任何应用窗口：保持在普通窗口最上层（在系统桌面之上，测试时可见）
            SetWindowPos(
                my,
                HWND_TOP,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

/// 点击任务栏上的程序：已在前台则最小化，否则恢复并置前（与 Windows 任务栏一致）
pub fn toggle_window(hwnd: isize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow;
    let h = hwnd as HWND;
    unsafe {
        if IsWindow(h) == 0 {
            return;
        }
        if IsIconic(h) != 0 {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        } else if GetForegroundWindow() == h {
            ShowWindow(h, SW_MINIMIZE);
        } else {
            ShowWindow(h, SW_RESTORE);
            SetForegroundWindow(h);
        }
    }
}

/// 右键托盘程序图标 → 关闭程序。发 WM_CLOSE 走程序自己的正常退出流程
/// （有未保存数据时程序还能自己弹确认框），比 TerminateProcess 温和。
pub fn close_window(hwnd: isize) {
    let h = hwnd as HWND;
    unsafe {
        if IsWindow(h) != 0 {
            PostMessageW(h, WM_CLOSE, 0, 0);
        }
    }
}

/* ==================== 应用程序图标（任务栏「真实程序图标」） ====================
 * 需求：「任务栏里的图标要显示真实程序图标（有自绘图标就用自绘图标，
 *       没有自绘图标就用默认图标）」。
 *
 * 取法：窗口 pid → exe 全路径 → `ExtractIconExW` 直接读 **exe 自己的图标资源**。
 * 为什么不用 `SHGetFileInfoW(SHGFI_ICON)`：那条路走 Shell 的图标缓存，
 * 在 PE 里系统图标资源被裁（imageres.dll 只剩 12KB），拿到的常常是空图标；
 * 而 exe 自带图标资源是**程序自己的**，PE 里不会被裁，最可靠。
 *
 * 提取出来的是 RGBA 像素，交给 iced 的 image 控件显示；
 * 任何一步失败（无权限 / 无图标 / 尺寸异常）都返回 None，界面自动回退到
 * 自绘的 Icon::AppWin。 */

/// 进程 pid → exe 全路径
pub fn exe_path_of_pid(pid: u32) -> Option<String> {
    use windows_sys::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_QUERY_LIMITED_INFORMATION,
    };
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut buf = [0u16; 1024];
        let mut n = buf.len() as u32;
        let ok = QueryFullProcessImageNameW(h, 0, buf.as_mut_ptr(), &mut n);
        CloseHandle(h);
        if ok == 0 || n == 0 {
            return None;
        }
        Some(String::from_utf16_lossy(&buf[..n as usize]))
    }
}

/* ==================== 刷新「文件资源管理器」 ====================
 * 开始菜单那个「刷新」按钮以前是**重启整个外壳**（relaunch_self + exit），
 * 它会闪一下、桌面重建、运行中的程序条目全丢。用户要的是「刷新文件资源管理器」，
 * 也就是让 WinPE 的 Shell 核心（竹影清风PE文件资源管理器）重新枚举当前目录。
 *
 * 协议（对端源码 文件资源管理器\src\files.cpp 实测）：
 *     case WM_KEYDOWN:  case VK_F5: LoadDir(w); InvalidateRect(h, NULL, FALSE); break;
 * 它不检查 GetAsyncKeyState，也没有扫描码校验，所以 PostMessage 一条
 * WM_KEYDOWN(VK_F5) 就能触发重载 —— 这正是用户按 F5 走的那条路。
 *
 * 已知边界：对端在 WM_KEYDOWN 开头有一句
 *     if (GetFocus() == w->hEdit && wp != VK_RETURN && wp != VK_ESCAPE) break;
 * 也就是说**焦点停在地址栏上时 F5 会被它自己吞掉**（对端刻意如此）。
 * 这是对端行为，跨进程没法替它挪焦点，所以这里不硬绕。
 */
struct FmEnumCtx {
    wins: Vec<(isize, u32)>,
}

extern "system" fn fm_enum_proc(hwnd: HWND, lparam: LPARAM) -> i32 {
    unsafe {
        let ctx = &mut *(lparam as *mut FmEnumCtx);
        if IsWindowVisible(hwnd) == 0 {
            return 1;
        }
        let mut pid: u32 = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        ctx.wins.push((hwnd as isize, pid));
    }
    1
}

/// 刷新所有已打开的「竹影清风PE文件资源管理器」窗口（逐个投 F5）。
/// 返回刷新的窗口数；0 = 一个都没开。
pub fn refresh_explorer() -> usize {
    use windows_sys::Win32::Foundation::{LPARAM, WPARAM};
    const WM_KEYDOWN: u32 = 0x0100;
    const WM_KEYUP: u32 = 0x0101;
    const VK_F5: u32 = 0x74; // VK_F5（不引 Input 模块，省得动 feature）

    let mut ctx = FmEnumCtx { wins: Vec::new() };
    unsafe {
        EnumWindows(Some(fm_enum_proc), &mut ctx as *mut FmEnumCtx as LPARAM);
    }
    let me = unsafe { GetCurrentProcessId() };
    let mut n = 0usize;
    for (hwnd, pid) in ctx.wins {
        if pid == me {
            continue;
        }
        let is_fm = exe_path_of_pid(pid)
            .map(|p| {
                let name = p
                    .rsplit(['\\', '/'])
                    .next()
                    .unwrap_or("")
                    .to_ascii_lowercase();
                name.contains("文件资源管理器") || name.contains("zywfilemanager")
            })
            .unwrap_or(false);
        if !is_fm {
            continue;
        }
        unsafe {
            PostMessageW(
                hwnd as HWND,
                WM_KEYDOWN,
                VK_F5 as WPARAM,
                1 as LPARAM,
            );
            // lParam 按真实 WM_KEYUP 填：bit31=1(释放) | bit30=1(上一状态按下) | 重复次数 1
            PostMessageW(
                hwnd as HWND,
                WM_KEYUP,
                VK_F5 as WPARAM,
                0xC000_0001u32 as i32 as isize as LPARAM,
            );
        }
        n += 1;
    }
    log("INFO", &format!("刷新文件资源管理器：命中 {} 个窗口", n));
    n
}

/// exe 全路径 → (宽, 高, RGBA 像素)
pub fn app_icon_rgba(exe: &str) -> Option<(u32, u32, Vec<u8>)> {    use windows_sys::Win32::UI::Shell::ExtractIconExW;
    use windows_sys::Win32::UI::WindowsAndMessaging::DestroyIcon;
    unsafe {
        let w = wide(exe);
        let mut large: *mut std::ffi::c_void = std::ptr::null_mut();
        let mut small: *mut std::ffi::c_void = std::ptr::null_mut();
        let n = ExtractIconExW(w.as_ptr(), 0, &mut large, &mut small, 1);
        if n == 0 || (large.is_null() && small.is_null()) {
            return None;
        }
        // 优先大图标：通常 32x32，缩到任务栏 16~20px 比原生 16x16 更清楚
        let hicon = if !large.is_null() { large } else { small };
        if !large.is_null() && !small.is_null() {
            DestroyIcon(small);
        }
        let out = hicon_to_rgba(hicon);
        DestroyIcon(hicon);
        out
    }
}

/// HICON → RGBA 像素。24bpp 图标没有 alpha 通道，用 mask 位图补出来。
unsafe fn hicon_to_rgba(hicon: *mut std::ffi::c_void) -> Option<(u32, u32, Vec<u8>)> {
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleDC, DeleteDC, DeleteObject, GetDIBits, GetObjectW, BITMAP, BITMAPINFO,
        BITMAPINFOHEADER, DIB_RGB_COLORS, HGDIOBJ,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetIconInfo, ICONINFO};

    let mut ii: ICONINFO = std::mem::zeroed();
    if GetIconInfo(hicon, &mut ii) == 0 {
        return None;
    }
    let hbm_color = ii.hbmColor as HGDIOBJ;
    let hbm_mask = ii.hbmMask as HGDIOBJ;

    let cleanup = |dc: *mut std::ffi::c_void| {
        if !hbm_color.is_null() {
            DeleteObject(hbm_color);
        }
        if !hbm_mask.is_null() {
            DeleteObject(hbm_mask);
        }
        if !dc.is_null() {
            DeleteDC(dc);
        }
    };

    if hbm_color.is_null() {
        cleanup(std::ptr::null_mut());
        return None;
    }

    let mut bm: BITMAP = std::mem::zeroed();
    if GetObjectW(
        hbm_color,
        std::mem::size_of::<BITMAP>() as i32,
        &mut bm as *mut BITMAP as *mut std::ffi::c_void,
    ) == 0
    {
        cleanup(std::ptr::null_mut());
        return None;
    }
    let w = bm.bmWidth;
    let h = bm.bmHeight;
    if w <= 0 || h <= 0 || w > 512 || h > 512 {
        cleanup(std::ptr::null_mut());
        return None;
    }
    let (uw, uh) = (w as u32, h as u32);
    let npx = (uw * uh) as usize;

    let dc = CreateCompatibleDC(std::ptr::null_mut());
    if dc.is_null() {
        cleanup(std::ptr::null_mut());
        return None;
    }

    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
    bi.bmiHeader.biWidth = w;
    bi.bmiHeader.biHeight = -h; // 负 = top-down，省一次翻转
    bi.bmiHeader.biPlanes = 1;
    bi.bmiHeader.biBitCount = 32;
    bi.bmiHeader.biCompression = 0; // BI_RGB

    let mut buf = vec![0u8; npx * 4];
    if GetDIBits(
        dc,
        hbm_color,
        0,
        uh,
        buf.as_mut_ptr() as *mut std::ffi::c_void,
        &mut bi,
        DIB_RGB_COLORS,
    ) == 0
    {
        cleanup(dc);
        return None;
    }

    // 24bpp 图标 GetDIBits 出来的 alpha 全 0 → 用 mask 补：
    // mask 是 1bpp，白(非 0) = 该像素透明。
    if buf.chunks_exact(4).all(|p| p[3] == 0) {
        let mut filled = false;
        if !hbm_mask.is_null() {
            let mut mbuf = vec![0u8; npx * 4];
            let mut bi2 = bi;
            if GetDIBits(
                dc,
                hbm_mask,
                0,
                uh,
                mbuf.as_mut_ptr() as *mut std::ffi::c_void,
                &mut bi2,
                DIB_RGB_COLORS,
            ) != 0
            {
                for i in 0..npx {
                    buf[i * 4 + 3] = if mbuf[i * 4] != 0 { 0 } else { 255 };
                }
                filled = true;
            }
        }
        if !filled {
            // 连 mask 都没有 → 当作完全不透明（总比整块透明好）
            for i in 0..npx {
                buf[i * 4 + 3] = 255;
            }
        }
    }

    cleanup(dc);

    // GetDIBits 给的是 BGRA，iced 要 RGBA
    for p in buf.chunks_exact_mut(4) {
        p.swap(0, 2);
    }
    Some((uw, uh, buf))
}

/* ============================ 输入法轮换 ============================ */
/* 原 ime_cycle()（托盘语言格「再点一下循环下一个」）已删除：
 * 它被挂在托盘第二下的收起动作上，导致「开菜单再看看、关掉」就换了输入法。
 * 切换只走两条路：点托盘 → 选菜单项；或在应用里按 Ctrl+Shift（系统自带）。 */

/* ============================ 音量 ============================ */
/// 取当前音量百分比；Core Audio 不可用（PE 精简 / 无声卡）时返回 None，
/// 由 UI 保留上次显示值，而不是显示一个假的 0%。
pub fn volume_or(default: u8) -> u8 {
    volume().map(|(p, _)| p).unwrap_or(default)
}

/// 设置音量到指定百分比（供滑块用）
pub fn apply_volume(pct: u8) -> bool {
    set_volume(pct)
}

#[cfg(test)]
mod ime_tests {
    use super::*;

    #[test]
    fn tsf_guids_match_windows_ctf() {
        // 曾经把 CLSID 末尾写成 3E-CE-DF，导致 CoCreateInstance 返回
        // REGDB_E_CLASSNOTREG，所有 TSF 输入法切换都报「未生效」。
        assert_eq!(
            guid_str(&CLSID_TF_INPUT_PROCESSOR_PROFILES),
            "{33C53A50-F456-4884-B049-85FD643ECFED}"
        );
        assert_eq!(
            guid_str(&IID_ITF_INPUT_PROCESSOR_PROFILE_MGR),
            "{71C6E74C-0F28-11D8-A82A-00065B84435C}"
        );
    }
}


