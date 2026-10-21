// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  wifi.rs - 无线网络扫描 / 连接（自研，直接绑 wlanapi.dll）
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  为什么自己写：PE 里的 PENetwork 没法选择 WiFi 并连接。这里用系统自带的
 *  wlanapi.dll（Native WiFi API）实现完整流程：
 *      扫描列表 → 选择网络 → 输入密码 → 连接 → 结果判定
 *
 *  结果四态（用户要求）：
 *      Connected      已连接
 *      NoInternet     已连接但无法访问因特网
 *      BadPassword    密码错误（身份验证失败）
 *      ConnectFailed  连接失败（找不到网络 / 信号太弱 / 其它原因）
 *
 *  密码错误 vs 连接失败的判定（无通知回调下的实用启发式）：
 *      连接过程中轮询接口状态 —— 若曾经进入「正在验证身份」(authenticating)
 *      最终却回到 disconnected，基本就是密码/身份验证错误；
 *      若一直停留在 disconnected（连关联都没开始），则是找不到网络/信号问题。
 *  无法访问因特网：连接成功后再做一次 TCP 探测（223.5.5.5:53，2.5 秒超时）。
 *
 *  wlanapi.dll 用 LoadLibrary + GetProcAddress 动态加载（与本工程 sys.rs 的
 *  wininet/winmm 同一套做法）：非 WiFi 环境下优雅报错，不崩。
 ******************************************************************************/
use std::ptr::{null, null_mut};
use std::sync::mpsc::Sender;
use windows_sys::core::GUID;
use windows_sys::Win32::Foundation::GetLastError;
use windows_sys::Win32::System::LibraryLoader::{GetModuleFileNameW, GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, RegSetValueExW, HKEY, HKEY_LOCAL_MACHINE,
    KEY_READ, KEY_SET_VALUE, KEY_WOW64_64KEY, REG_DWORD, REG_SZ,
};

/* ============================ 数据结构 ============================ */

/// 扫描到的一个 WiFi 网络
#[derive(Debug, Clone)]
pub struct WifiNet {
    pub ssid: String,
    pub signal: u32,  // 0~100 信号质量
    pub secure: bool, // 是否加密
    pub auth: u32,    // DOT11_AUTH_ALGORITHM（用于生成正确的 Profile XML）
}

/// 连接/扫描结果（经 mpsc 回 UI 线程）
pub enum WifiMsg {
    ScanDone(Vec<WifiNet>),
    ScanFail(String),
    /// 扫描被系统拦下（位置权限）时，退回「已保存的网络」列表 ——
    /// `WlanGetProfileList` 这条 API **不需要位置权限**，至少让用户能连上
    /// 以前连过的网络，而不是对着一个空列表干瞪眼。
    SavedProfiles(Vec<String>),
    ConnectDone(WifiStatus),
}

pub enum WifiStatus {
    Connected,           // 已连接
    NoInternet,          // 已连接但无法访问因特网
    BadPassword,         // 密码错误
    ConnectFailed(String), // 连接失败（附原因）
}

/* ============================ wlanapi 动态绑定 ============================ */

#[repr(C)]
#[derive(Clone, Copy)]
struct Dot11Ssid {
    len: u32,
    ssid: [u8; 32],
}

/// WLAN_AVAILABLE_NETWORK —— **必须逐字段照 wlanapi.h 的原始布局声明**。
///
/// ★★ 曾经这里漏了 `dot11PhyTypes[WLAN_MAX_PHY_TYPE_NUMBER]`（8 × u32 = 32 字节），
///    导致后面**所有字段整体错位 32 字节**：
///      · `signal_quality` 实际读到的是 dot11PhyTypes[0..4] → 信号全是错的
///      · `security_enabled` 读到 bMorePhyTypes → 加密/开放判断错乱
///      · `default_auth` 读到 wlanSignalQuality → 生成错误的 Profile XML，连接必失败
///      · 数组步长常量也从 628 写成了 600 → 从第 2 个网络起读到的全是垃圾
///    这是「扫不出网络 / 扫出来全是怪名字」的根因之一。
#[repr(C)]
struct WlanAvailNet {
    profile_name: [u16; 256],   // WCHAR[256]       512
    ssid: Dot11Ssid,            // DOT11_SSID        36
    bss_type: u32,              // DOT11_BSS_TYPE     4
    num_bssids: u32,            // ULONG              4
    connectable: u32,           // BOOL               4
    not_connectable_reason: u32,// WLAN_REASON_CODE   4
    num_phy_types: u32,         // ULONG              4
    phy_types: [u32; 8],        // DOT11_PHY_TYPE[8] 32  ← 之前漏掉的就是这个
    more_phy_types: u32,        // BOOL               4
    signal_quality: u32,        // WLAN_SIGNAL_QUALITY 4
    security_enabled: u32,      // BOOL               4
    default_auth: u32,          // DOT11_AUTH_ALGORITHM 4
    default_cipher: u32,        // DOT11_CIPHER_ALGORITHM 4
    flags: u32,                 // DWORD              4
    reserved: u32,              // DWORD              4
}

/// WLAN_INTERFACE_INFO
#[repr(C)]
struct WlanIfInfo {
    guid: GUID,
    desc: [u16; 256],
    state: u32,
}

#[cfg_attr(not(test), allow(dead_code))]
const IF_INFO_SIZE: usize = 16 + 256 * 2 + 4; // = 532
/// WLAN_AVAILABLE_NETWORK 的真实大小 = 628。
/// 512(名) + 36(SSID) + 12×4(标量) + 8×4(phyTypes) + 32 = 628
/// （原来写 600，导致第 2 个网络起全部错位）
const AVAIL_NET_SIZE: usize = 256 * 2 + 36 + 12 * 4 + 8 * 4; // = 628
/// WLAN_PROFILE_INFO：WCHAR strProfileName[256] + DWORD dwFlags
const PROFILE_INFO_SIZE: usize = 256 * 2 + 4; // = 516

/// 无线接口数量上限。正常机器最多几个；钳住是为了在 dll 版本不匹配 / 内存
/// 被破坏时报错，而不是拿一个天文数字去分配 Vec 或越界遍历。
const MAX_IFACES: usize = 32;

/// 安全读取 `WlanEnumInterfaces` 的返回缓冲区。
///
/// ★★ 崩溃隐患（真实存在，不是理论问题）：
///    `WlanEnumInterfaces` 成功但**没有任何无线网卡**时，缓冲区里只有 8 字节
///    （dwNumberOfItems + dwIndex），后面没有数组。而 connect() / connect_saved()
///    原来直接 `if_list.offset(8) as *const WlanIfInfo` 并解引用一个 532 字节的
///    结构 —— 读到的是未分配内存，**访问冲突 → 整个进程直接消失**。
///    用户场景：机器没 WiFi 硬件，点一个「已保存的网络」→ 桌面直接崩掉。
unsafe fn iface_slice<'a>(list: *const u8) -> &'a [WlanIfInfo] {
    if list.is_null() {
        return &[];
    }
    let n = (*(list as *const u32) as usize).min(MAX_IFACES);
    if n == 0 {
        return &[];
    }
    std::slice::from_raw_parts(list.add(8) as *const WlanIfInfo, n)
}

/// WLAN_CONNECTION_PARAMETERS
#[repr(C)]
struct WlanConnParams {
    mode: u32,
    profile: *const u16,
    ssid: *const Dot11Ssid,
    desired_bssid_list: *const u8,
    bss_type: u32,
    flags: u32,
}

/* 函数指针类型 */
type OpenHandle = unsafe extern "system" fn(u32, *const u32, *mut u32, *mut isize) -> u32;
type CloseHandleF = unsafe extern "system" fn(isize, *const u32) -> u32;
type FreeMemory = unsafe extern "system" fn(*const u8);
type EnumInterfaces = unsafe extern "system" fn(isize, *const u32, *mut *const u8) -> u32;
type GetAvailableNetworkList =
    unsafe extern "system" fn(isize, *const GUID, u32, *const u32, *mut *const u8) -> u32;
/// WlanScan(HANDLE, const GUID*, const DOT11_SSID*, const WLAN_RAW_DATA*, PVOID)
type ScanFn =
    unsafe extern "system" fn(isize, *const GUID, *const u8, *const u8, *const u32) -> u32;
type GetProfileList =
    unsafe extern "system" fn(isize, *const GUID, *const u32, *mut *const u8) -> u32;
type Connect = unsafe extern "system" fn(isize, *const GUID, *const WlanConnParams, *const u32) -> u32;
type Disconnect = unsafe extern "system" fn(isize, *const GUID, *const u32) -> u32;
type SetProfile = unsafe extern "system" fn(
    isize,
    *const GUID,
    u32,
    *const u16,
    *const u8,
    u32,
    *const u32,
    *mut u32,
) -> u32;
type QueryInterface =
    unsafe extern "system" fn(isize, *const GUID, u32, *const u32, *mut u32, *mut *mut u8, *mut u32) -> u32;

/// 动态绑定的 wlanapi 函数表。
///
/// ★ 分两档（用户实测「网络列表刷新失败，提示缺 dll」的根因）：
///   · **扫描必需**：`open/close/free/enum_if/get_nets` —— 缺任何一个才算真不可用；
///   · **连接可选**：`get_profiles/connect/disconnect/set_profile/query` ——
///     精简版 PE 的 wlanapi.dll 常常少其中某个。以前只要缺一个就整体加载失败，
///     连**看 WiFi 列表**都做不到，还只报一句笼统的「缺少必需的导出函数」。
///     现在缺连接函数只影响「发起连接」，扫描/列表照常可用，并**点名**缺了哪个。
struct WlanLib {
    // ---- 扫描必需 ----
    open: OpenHandle,
    close: CloseHandleF,
    free: FreeMemory,
    enum_if: EnumInterfaces,
    get_nets: GetAvailableNetworkList,
    /// 主动触发一次无线扫描。**没有它就只能读到上一次的缓存**——
    /// PE 刚开机时缓存是空的，于是「扫描」永远返回 0 个网络且错误码为 0，
    /// 界面只能显示「未扫描到 WiFi 网络」。这是扫不出列表的头号原因。
    scan: Option<ScanFn>,
    // ---- 连接可选 ----
    get_profiles: Option<GetProfileList>,
    connect: Option<Connect>,
    disconnect: Option<Disconnect>,
    set_profile: Option<SetProfile>,
    query: Option<QueryInterface>,
}

/* wlan_intf_opcode_interface_state（wlanapi.h：autoconf_start = 0x300000 起第 7 个） */
const OPCODE_INTERFACE_STATE: u32 = 0x300006;

impl WlanLib {
    /// 加载 wlanapi.dll 并取齐所有函数指针。
    /// **先确保 WlanSvc 服务在跑**（PE 里默认不启动，不启动则后面必然失败）。
    fn load() -> Result<WlanLib, String> {
        ensure_wlansvc()?;
        let h = load_wlanapi();
        if h.is_null() {
            return Err(format!(
                "未找到 wlanapi.dll（错误 {}）—— 本 PE 可能没有无线支持",
                unsafe { GetLastError() }
            ));
        }
        unsafe {
            // ★★ 这里必须用 **ANSI 字节串**（PCSTR），不是 UTF-16！
            //   `GetProcAddress` 的第二个参数是 `LPCSTR`（没有 W 版本）。
            //   之前写成 `Vec<u16>` 再把指针当 `*const u8` 传 —— UTF-16LE 里
            //   "WlanOpenHandle" 的字节是 `57 00 6C 00 ...`，按 ANSI 读就是
            //   "W" 后跟 NUL，等于去查一个叫 "W" 的函数 → 必然返回 NULL。
            //   结果**十个函数全部「缺失」**，界面就报「wlanapi.dll 里缺少
            //   必需的导出函数」—— 这就是「网络列表刷新失败」的真正原因，
            //   wlanapi.dll 本身一点问题都没有。
            let get = |name: &str| -> Option<unsafe extern "system" fn() -> isize> {
                let mut n: Vec<u8> = name.bytes().chain(std::iter::once(0)).collect();
                GetProcAddress(h, n.as_mut_ptr())
            };
            let p_open = get("WlanOpenHandle");
            let p_close = get("WlanCloseHandle");
            let p_free = get("WlanFreeMemory");
            let p_enum = get("WlanEnumInterfaces");
            let p_nets = get("WlanGetAvailableNetworkList");
            let p_scan = get("WlanScan");
            let p_plist = get("WlanGetProfileList");
            let p_conn = get("WlanConnect");
            let p_disc = get("WlanDisconnect");
            let p_prof = get("WlanSetProfile");
            let p_query = get("WlanQueryInterface");
            // ★ 只对「扫描必需」的 5 个函数做硬校验 —— 缺了它们才叫真的不可用。
            //   连接类函数改为可选，缺了只是不能发起连接，不影响看列表。
            //   报错时**点名**到底缺哪个，不再笼统说「缺少必需的导出函数」。
            let mut missing: Vec<&str> = Vec::new();
            for (n, p) in [
                ("WlanOpenHandle", p_open),
                ("WlanCloseHandle", p_close),
                ("WlanFreeMemory", p_free),
                ("WlanEnumInterfaces", p_enum),
                ("WlanGetAvailableNetworkList", p_nets),
            ] {
                if p.is_none() {
                    missing.push(n);
                }
            }
            if !missing.is_empty() {
                return Err(format!(
                    "本机的 wlanapi.dll 版本较旧，缺少这些必需函数：{}。（可从完整版 Windows 的 System32 复制 wlanapi.dll 放到本程序目录后重试）",
                    missing.join("、")
                ));
            }
            Ok(WlanLib {
                open: std::mem::transmute::<_, OpenHandle>(p_open.unwrap()),
                close: std::mem::transmute::<_, CloseHandleF>(p_close.unwrap()),
                free: std::mem::transmute::<_, FreeMemory>(p_free.unwrap()),
                enum_if: std::mem::transmute::<_, EnumInterfaces>(p_enum.unwrap()),
                get_nets: std::mem::transmute::<_, GetAvailableNetworkList>(p_nets.unwrap()),
                scan: p_scan.map(|f| std::mem::transmute::<_, ScanFn>(f)),
                // 以下全是**可选**：取不到就是 None，各自在使用处降级
                get_profiles: p_plist.map(|f| std::mem::transmute::<_, GetProfileList>(f)),
                connect: p_conn.map(|f| std::mem::transmute::<_, Connect>(f)),
                disconnect: p_disc.map(|f| std::mem::transmute::<_, Disconnect>(f)),
                set_profile: p_prof.map(|f| std::mem::transmute::<_, SetProfile>(f)),
                query: p_query.map(|f| std::mem::transmute::<_, QueryInterface>(f)),
            })
        }
    }

    /// 取「连接」需要的四个函数。缺任何一个就返回明确原因 ——
    /// 只影响发起连接，扫描/看列表照常。
    fn connect_fns(&self) -> Result<(Connect, Disconnect, SetProfile, QueryInterface), String> {
        match (self.connect, self.disconnect, self.set_profile, self.query) {
            (Some(c), Some(d), Some(p), Some(q)) => Ok((c, d, p, q)),
            _ => {
                let mut miss: Vec<&str> = Vec::new();
                if self.connect.is_none() {
                    miss.push("WlanConnect");
                }
                if self.disconnect.is_none() {
                    miss.push("WlanDisconnect");
                }
                if self.set_profile.is_none() {
                    miss.push("WlanSetProfile");
                }
                if self.query.is_none() {
                    miss.push("WlanQueryInterface");
                }
                Err(format!(
                    "本机 wlanapi.dll 缺少连接相关函数（{}），只能查看网络列表、无法发起连接。可从完整版 Windows 的 System32 复制 wlanapi.dll 到本程序目录后重试。",
                    miss.join("、")
                ))
            }
        }
    }
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/* ==================== 让 WLAN 服务真正跑起来（PE 关键） ==================== */
/*  实测：PE 里 wlanapi.dll / wlansvc.dll / netsh.exe **都在**，
 *  所以「PE 下没法用那个 dll 操作网络」不是缺 dll，而是
 *  **WLAN AutoConfig 服务（WlanSvc）在 PE 里默认不启动** ——
 *  服务不跑，WlanOpenHandle 直接返回 ERROR_SERVICE_NOT_ACTIVE(1062)。
 *  这里在加载 dll 之前先把服务拉起来（含依赖 Ndisuio），
 *  服务被禁用时顺手把注册表 Start 改成手动。 */

fn exe_dir() -> Option<std::path::PathBuf> {
    let mut buf = [0u16; 512];
    let n = unsafe { GetModuleFileNameW(null_mut(), buf.as_mut_ptr(), buf.len() as u32) };
    if n == 0 {
        return None;
    }
    let p = String::from_utf16_lossy(&buf[..n as usize]);
    std::path::Path::new(&p).parent().map(|d| d.to_path_buf())
}

/// 加载 wlanapi.dll：先按名字（LoadLibrary 会先在 exe 目录找，PE 里就是 System32），
/// 失败再退到 exe 同目录的内置副本（极简 PE 把 dll 删掉时的兜底）。
fn load_wlanapi() -> *mut std::ffi::c_void {
    let h = unsafe { LoadLibraryW(wide("wlanapi.dll").as_ptr()) };
    if !h.is_null() {
        return h;
    }
    if let Some(dir) = exe_dir() {
        let p = dir.join("wlanapi.dll");
        if p.exists() {
            let s = p.to_string_lossy().to_string();
            return unsafe { LoadLibraryW(wide(&s).as_ptr()) };
        }
    }
    h
}

unsafe fn start_one_service(sc: *mut std::ffi::c_void, name: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Services::{
        CloseServiceHandle, OpenServiceW, QueryServiceStatus, StartServiceW, SERVICE_QUERY_STATUS,
        SERVICE_RUNNING, SERVICE_START, SERVICE_STATUS,
    };
    let n = wide(name);
    let svc = OpenServiceW(sc, n.as_ptr(), SERVICE_QUERY_STATUS | SERVICE_START);
    if svc.is_null() {
        return Err(format!("找不到服务 {}（错误 {}）", name, GetLastError()));
    }
    let mut st: SERVICE_STATUS = std::mem::zeroed();
    if QueryServiceStatus(svc, &mut st) != 0 && st.dwCurrentState == SERVICE_RUNNING {
        CloseServiceHandle(svc);
        return Ok(());
    }
    let mut ok = StartServiceW(svc, 0, null()) != 0;
    if !ok {
        let e = GetLastError();
        if e == 1056 {
            // ERROR_SERVICE_ALREADY_RUNNING
            ok = true;
        } else if e == 1058 {
            // ERROR_SERVICE_DISABLED：把启动类型改回「手动」再试一次
            set_service_start(name, 3);
            ok = StartServiceW(svc, 0, null()) != 0;
        }
    }
    // 服务启动是异步的：等它真正进入 RUNNING，最多约 4 秒
    if ok {
        for _ in 0..20 {
            let mut st2: SERVICE_STATUS = std::mem::zeroed();
            if QueryServiceStatus(svc, &mut st2) != 0 && st2.dwCurrentState == SERVICE_RUNNING {
                CloseServiceHandle(svc);
                return Ok(());
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
    }
    let e = GetLastError();
    CloseServiceHandle(svc);
    Err(format!("服务 {} 启动失败（错误 {}）", name, e))
}

/// 改服务启动类型（Start: 2=自动 3=手动 4=禁用）
fn set_service_start(name: &str, val: u32) {
    unsafe {
        let mut hk: HKEY = null_mut();
        let sub = wide(&format!("SYSTEM\\CurrentControlSet\\Services\\{}", name));
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            sub.as_ptr(),
            0,
            KEY_SET_VALUE | KEY_WOW64_64KEY,
            &mut hk,
        ) != 0
            || hk.is_null()
        {
            return;
        }
        let v = wide("Start");
        let d = val.to_le_bytes();
        RegSetValueExW(hk, v.as_ptr(), 0, REG_DWORD, d.as_ptr(), 4);
        RegCloseKey(hk);
    }
}

/// 确保 WLAN 服务在跑（PE 里 WiFi 用不了的头号原因）
///
/// ★ 只在**第一次成功**后记住结果：`WlanLib::load()` 每次扫描 / 连接都会调
///   这里，而 start_one_service 对每个服务最多等 4 秒（nsi/Ndisuio/Dhcp/WlanSvc
///   四个加起来能到十几秒）。不缓存的话，用户点一次「重新扫描」就要再等一遍，
///   看起来像卡死。启动失败（比如服务被禁用）不缓存 —— 用户去服务面板
///   改成手动后，再扫描就应该能立刻生效。
fn ensure_wlansvc() -> Result<(), String> {
    use std::sync::atomic::{AtomicBool, Ordering};
    static STARTED: AtomicBool = AtomicBool::new(false);
    if STARTED.load(Ordering::Relaxed) {
        return Ok(());
    }
    let r = ensure_wlansvc_once();
    if r.is_ok() {
        STARTED.store(true, Ordering::Relaxed);
    }
    r
}

fn ensure_wlansvc_once() -> Result<(), String> {
    use windows_sys::Win32::System::Services::{CloseServiceHandle, OpenSCManagerW, SC_MANAGER_CONNECT};
    unsafe {
        let sc = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if sc.is_null() {
            return Err(format!("打不开服务管理器（错误 {}）", GetLastError()));
        }
        // 依赖链：nsi（网络存储接口）→ Ndisuio → WlanSvc。
        // · 缺 nsi：WLAN 接口状态查询会失败（WlanQueryInterface 报 1722/1062）
        // · 缺 Dhcp：WiFi 关联上了却拿不到 IP，表现为「已连接但网络不可用」
        // 三个依赖都尽力拉起，失败不致命（继续试 WlanSvc 本身）。
        for dep in ["nsi", "Ndisuio", "Dhcp"] {
            let _ = start_one_service(sc, dep);
        }
        let r = start_one_service(sc, "WlanSvc");
        CloseServiceHandle(sc);
        r
    }
}

/// WlanOpenHandle 的错误码 → 人话
fn wlan_open_err(code: u32) -> String {
    match code {
        1062 => "WLAN 服务(WlanSvc)未启动，且自动启动失败".to_string(),
        1063 => "WLAN 服务被系统禁用（精简 PE 常见）".to_string(),
        1068 => "WLAN 服务依赖项启动失败（可能缺 Ndisuio）".to_string(),
        1168 => "系统里没有 WLAN 服务（本 PE 可能已移除无线支持）".to_string(),
        _ => format!("WlanOpenHandle 失败（错误 {}）", code),
    }
}

fn ssid_string(ssid: &Dot11Ssid) -> String {
    let n = (ssid.len as usize).min(32);
    String::from_utf8_lossy(&ssid.ssid[..n]).trim_end_matches('\0').to_string()
}

/* ============================ 扫描 ============================ */

/// WlanGetAvailableNetworkList / WlanScan 的错误码 → 人话
///
/// **★ 用户反馈「网络列表刷新失败，提示没有什么 dll」的真相**：
/// 根本不是缺 dll。Windows 10 1903 之后，**枚举周围的 WiFi 列表需要「位置权限」**
/// （位置服务被关掉时 `WlanGetAvailableNetworkList` 直接返回 5 = ERROR_ACCESS_DENIED，
/// `netsh wlan show networks` 也会明说「网络 shell 命令需要位置权限才能访问 WLAN 信息」）。
/// 这里把错误讲清楚，并给出可操作的建议，而不是误导成「缺 dll」。
fn scan_err(code: u32) -> String {
    match code {
        5 => "系统「位置服务」已关闭，无法扫描周围的 WiFi 网络。\
              （Windows 10 1903 起，枚举 WiFi 列表需要位置权限）\
              请到 设置 → 隐私和安全性 → 位置 打开「定位服务」，然后重新登录一次；\
              在此之前可以先连下面「已保存的网络」。"
            .to_string(),
        1062 => "WLAN 服务(WlanSvc)未启动，且自动启动失败".to_string(),
        _ => format!("扫描 WiFi 失败（WlanGetAvailableNetworkList 返回 {}）", code),
    }
}

/// 同步扫描。返回按信号强度降序、按 SSID 去重（取最强信号）的列表。
///
/// ★ 流程必须是「**先 WlanScan 触发，再轮询取列表**」：
///   `WlanGetAvailableNetworkList` 返回的是**上一次扫描的缓存**，不是实时结果。
///   原来的实现只调它一次 → PE 刚开机缓存为空 → 返回 0 条且错误码 0 →
///   界面永远显示「未扫描到 WiFi 网络」。这就是「根本扫不出来」的根因。
pub fn scan() -> Result<Vec<WifiNet>, String> {
    let f = WlanLib::load()?;
    unsafe {
        let mut h: isize = 0;
        let mut ver: u32 = 0;
        let rc = (f.open)(2, null(), &mut ver, &mut h);
        if rc != 0 {
            return Err(wlan_open_err(rc));
        }
        let mut if_list: *const u8 = null();
        if (f.enum_if)(h, null(), &mut if_list) != 0 || if_list.is_null() {
            if !if_list.is_null() {
                (f.free)(if_list);
            }
            (f.close)(h, null());
            return Err("枚举无线网卡失败".to_string());
        }
        // 先把接口 GUID 全部拷出来再释放列表，后面轮询要反复用
        let guids: Vec<GUID> = iface_slice(if_list).iter().map(|i| i.guid).collect();
        (f.free)(if_list);
        if guids.is_empty() {
            (f.close)(h, null());
            return Err("没有检测到无线网卡（本机可能没有 WiFi 硬件，或驱动没装）".to_string());
        }

        /* ---- ① 主动触发扫描（关键，缺了就只能读缓存） ---- */
        let mut scan_rc: u32 = 0;
        if let Some(sc) = f.scan {
            for g in &guids {
                // pDot11Ssid = NULL → 扫描全部信道、全部 SSID
                let r = (sc)(h, g as *const GUID, null(), null(), null());
                if r != 0 && scan_rc == 0 {
                    scan_rc = r;
                }
            }
            // 这几类错误等再久也不会出结果，直接报明原因
            if matches!(scan_rc, 5 | 1062 | 1063 | 1168) {
                (f.close)(h, null());
                return Err(scan_err(scan_rc));
            }
        }

        /* ---- ② 轮询收集：扫描是异步的，通常 1~4 秒出结果 ---- */
        let rounds = if f.scan.is_some() { 7 } else { 1 };
        let mut out: Vec<WifiNet> = Vec::new();
        let mut first_err: Option<u32> = None;
        for round in 0..rounds {
            if round > 0 {
                std::thread::sleep(std::time::Duration::from_millis(700));
            }
            for g in &guids {
                let mut net_list: *const u8 = null();
                // 3 = INCLUDE_ALL_ADHOC_PROFILES | INCLUDE_ALL_MANUAL_ALIGNED_PROFILES
                let rc2 = (f.get_nets)(h, g as *const GUID, 3, null(), &mut net_list);
                if rc2 != 0 || net_list.is_null() {
                    // 只有真正的错误码才记录；rc2==0 但返回空指针是「没扫到」，
                    // 拿 0 去拼错误文案只会显示「返回 0」，等于没说。
                    if rc2 != 0 && first_err.is_none() {
                        first_err = Some(rc2);
                    }
                    continue;
                }
                // 数量钳一下：缓冲区被破坏时不至于遍历到天荒地老
                let cnt = (*(net_list as *const u32) as usize).min(256);
                for j in 0..cnt {
                    let an = &*((net_list.offset((8 + (j as usize) * AVAIL_NET_SIZE) as isize) as *const WlanAvailNet));
                    let ssid = ssid_string(&an.ssid);
                    if ssid.is_empty() {
                        continue;
                    }
                    let secure = an.security_enabled != 0;
                    let sig = an.signal_quality.min(100);
                    // 同 SSID 取最强信号；任一实例加密即视为加密网
                    match out.iter_mut().find(|w| w.ssid == ssid) {
                        Some(w) => {
                            if sig > w.signal {
                                w.signal = sig;
                            }
                            if secure {
                                w.secure = true;
                            }
                        }
                        None => out.push(WifiNet {
                            ssid,
                            signal: sig,
                            secure,
                            auth: an.default_auth,
                        }),
                    }
                }
                (f.free)(net_list);
            }
            // 已经扫到东西就不用继续等了
            if !out.is_empty() {
                break;
            }
        }
        (f.close)(h, null());

        if out.is_empty() {
            if let Some(e) = first_err {
                return Err(scan_err(e));
            }
            if scan_rc != 0 {
                return Err(scan_err(scan_rc));
            }
            // 扫描真的成功了、但周围一个 AP 都没有
            return Err("扫描完成，但周围没有发现 WiFi 网络。\
                 请确认无线网卡已启用（不是飞行模式/被禁用），或靠近路由器后重试。"
                .to_string());
        }
        out.sort_by(|a, b| b.signal.cmp(&a.signal));
        Ok(out)
    }
}

/// 列出**已保存的** WiFi 配置（SSID）。
/// ★ 这条 API **不需要位置权限**（实测：位置服务 Deny 时
///   `WlanGetAvailableNetworkList` 返回 5，而 `WlanGetProfileList` 照样返回 0），
///   所以扫描被拦时用它兜底，至少让用户能连回以前连过的网络。
pub fn list_profiles() -> Result<Vec<String>, String> {
    let f = WlanLib::load()?;
    // ★ 本机 wlanapi.dll 没导出 WlanGetProfileList 时，安静地返回空列表
    //   （不再让整个 WiFi 功能因为这个可选项缺失而报错）
    let Some(get_profiles) = f.get_profiles else {
        return Ok(Vec::new());
    };
    unsafe {
        let mut h: isize = 0;
        let mut ver: u32 = 0;
        let rc = (f.open)(2, null(), &mut ver, &mut h);
        if rc != 0 {
            return Err(wlan_open_err(rc));
        }
        let mut out: Vec<String> = Vec::new();
        let mut if_list: *const u8 = null();
        if (f.enum_if)(h, null(), &mut if_list) == 0 && !if_list.is_null() {
            // ★ 同样不能假设「枚举成功就一定有网卡」：数量为 0 时后面没有数组。
            for info in iface_slice(if_list) {
                let mut pl: *const u8 = null();
                if get_profiles(h, &info.guid, null(), &mut pl) != 0 || pl.is_null() {
                    continue;
                }
                let cnt = (*(pl as *const u32) as usize).min(256);
                for j in 0..cnt {
                    let p = pl.offset((8 + (j as usize) * PROFILE_INFO_SIZE) as isize) as *const u16;
                    let mut len = 0usize;
                    while len < 256 && *p.add(len) != 0 {
                        len += 1;
                    }
                    let name = String::from_utf16_lossy(std::slice::from_raw_parts(p, len));
                    if !name.is_empty() && !out.contains(&name) {
                        out.push(name);
                    }
                }
                (f.free)(pl);
            }
            (f.free)(if_list);
        }
        (f.close)(h, null());
        Ok(out)
    }
}

/* ==================== 位置权限：检测 / 自愈 / 打开设置 ==================== */
/*  路径：HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\
 *            CapabilityAccessManager\ConsentStore\location  →  Value (REG_SZ)
 *        "Deny" = 关， "Allow" = 开， "Prompt" = 询问。
 *  PE 里没有这一套（键不存在）→ 视为不拦。 */

const CONSENT_LOCATION: &str =
    "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\location";

/// 位置服务是否被显式关掉
pub fn location_denied() -> bool {
    unsafe {
        let mut hk: HKEY = null_mut();
        let sub = wide(CONSENT_LOCATION);
        if RegOpenKeyExW(HKEY_LOCAL_MACHINE, sub.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut hk)
            != 0
            || hk.is_null()
        {
            return false; // 键不存在（PE）→ 不拦
        }
        let name = wide("Value");
        let mut ty: u32 = 0;
        let mut buf = [0u8; 64];
        let mut cb = buf.len() as u32;
        let rc = RegQueryValueExW(hk, name.as_ptr(), null(), &mut ty, buf.as_mut_ptr(), &mut cb);
        RegCloseKey(hk);
        if rc != 0 {
            return false;
        }
        let v: Vec<u16> = buf[..cb as usize]
            .chunks_exact(2)
            .map(|c| u16::from_ne_bytes([c[0], c[1]]))
            .collect();
        let s = String::from_utf16_lossy(&v).trim_end_matches('\0').trim().to_string();
        s.eq_ignore_ascii_case("deny")
    }
}

/// 尝试把位置服务打开（改 ConsentStore\location\Value = "Allow"）。
/// 返回是否真的写成功。**注意**：实测在部分 Windows 11 机器上，
/// 改完注册表当场也不会生效（权限由会话级的 CapabilityAccessManager 下发，
/// 需要**重新登录**），所以界面仍然要给出「打开设置」的引导，不能只靠自愈。
pub fn try_fix_location() -> bool {
    unsafe {
        let mut hk: HKEY = null_mut();
        let sub = wide(CONSENT_LOCATION);
        if RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            sub.as_ptr(),
            0,
            KEY_SET_VALUE | KEY_WOW64_64KEY,
            &mut hk,
        ) != 0
            || hk.is_null()
        {
            return false;
        }
        let name = wide("Value");
        let val: Vec<u16> = "Allow".encode_utf16().chain(std::iter::once(0)).collect();
        let bytes: Vec<u8> = val.iter().flat_map(|c| c.to_ne_bytes()).collect();
        let rc = RegSetValueExW(hk, name.as_ptr(), 0, REG_SZ, bytes.as_ptr(), bytes.len() as u32);
        RegCloseKey(hk);
        rc == 0
    }
}

/// 打开「设置 → 隐私和安全性 → 位置」
pub fn open_location_settings() {
    crate::sys::shell_open("ms-settings:privacy-location", "");
}

/// 后台线程扫描；扫描失败（典型：位置权限）时自动退回「已保存的网络」。
pub fn scan_async(tx: Sender<WifiMsg>) {
    match scan() {
        Ok(list) => {
            let _ = tx.send(WifiMsg::ScanDone(list));
        }
        Err(e) => {
            // 先试一次自愈（改注册表），再退回已保存的网络
            if location_denied() {
                let _ = try_fix_location();
            }
            let saved = list_profiles().unwrap_or_default();
            let _ = tx.send(WifiMsg::ScanFail(e));
            if !saved.is_empty() {
                let _ = tx.send(WifiMsg::SavedProfiles(saved));
            }
        }
    }
}

/* ============================ 连接 ============================ */

/// WPA2/WPA 共用 Profile XML（passPhrase 明文交给系统加密存储）
fn profile_xml(ssid: &str, pass: &str, auth: u32) -> String {
    // DOT11_AUTH_ALG: 3=WPA, 4=WPA_PSK, 6=RSNA(WPA2), 7=RSNA_PSK(WPA2PSK)
    let (auth_str, enc) = match auth {
        3 | 4 => ("WPAPSK", "TKIP"),
        _ => ("WPA2PSK", "AES"),
    };
    format!(
        "<?xml version=\"1.0\"?>\
<WLANProfile xmlns=\"http://www.microsoft.com/networking/WLAN/profile/v1\">\
<name>{ssid}</name>\
<SSIDConfig><SSID><name>{ssid}</name></SSID></SSIDConfig>\
<connectionType>ESS</connectionType>\
<connectionMode>manual</connectionMode>\
<MSM><security>\
<authEncryption><authentication>{auth}</authentication><encryption>{enc}</encryption><useOneX>false</useOneX></authEncryption>\
<sharedKey><keyType>passPhrase</keyType><protected>false</protected><keyMaterial>{pass}</keyMaterial></sharedKey>\
</security></MSM>\
</WLANProfile>",
        ssid = xml_escape(ssid),
        auth = auth_str,
        enc = enc,
        pass = xml_escape(pass),
    )
}

fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('\"', "&quot;")
}

/// 接口当前状态（wlanapi.h WLAN_INTERFACE_STATE）
/// 1=connected 4=disconnected 5=associating 6=discovering 7=authenticating
/// 拿不到 query 函数时返回 0xFFFFFFFF（未知），调用方按「没连上」处理。
unsafe fn iface_state(f: &WlanLib, q: QueryInterface, h: isize, guid: &GUID) -> u32 {
    let mut size: u32 = 0;
    let mut data: *mut u8 = null_mut();
    let mut rt: u32 = 0;
    if q(h, guid, OPCODE_INTERFACE_STATE, null(), &mut size, &mut data, &mut rt) != 0 {
        return 0xFFFFFFFF;
    }
    if data.is_null() {
        // 不要把空指针交给 WlanFreeMemory：虽然内部多半是 free(NULL) 无害，
        // 但这是未文档化行为，极简 PE 的私有实现不一定容忍。
        return 0xFFFFFFFF;
    }
    if size < 4 {
        (f.free)(data);
        return 0xFFFFFFFF;
    }
    let v = *(data as *const u32);
    (f.free)(data);
    v
}

/// 同步连接：密码错误 / 找不到网络 / 成功（再探因特网）都会在这里判定完。
pub fn connect(ssid: &str, pass: &str) -> WifiStatus {
    let f = match WlanLib::load() {
        Ok(f) => f,
        Err(e) => return WifiStatus::ConnectFailed(e),
    };
    // 连接相关函数缺失时，明确告诉用户「只能看列表、不能连」
    let (conn, disc, setp, qry) = match f.connect_fns() {
        Ok(v) => v,
        Err(e) => return WifiStatus::ConnectFailed(e),
    };
    unsafe {
        let mut h: isize = 0;
        let mut ver: u32 = 0;
        let rc0 = (f.open)(2, null(), &mut ver, &mut h);
        if rc0 != 0 {
            return WifiStatus::ConnectFailed(wlan_open_err(rc0));
        }
        // 先扫描：拿到该网络的加密/认证信息（顺带确认网络存在）
        let nets = match scan() {
            Ok(n) => n,
            Err(e) => {
                (f.close)(h, null());
                return WifiStatus::ConnectFailed(e);
            }
        };
        let net = match nets.iter().find(|w| w.ssid == ssid) {
            Some(n) => n.clone(),
            None => {
                (f.close)(h, null());
                return WifiStatus::ConnectFailed(format!("找不到网络「{}」（可能已隐藏或已关闭）", ssid));
            }
        };

        let mut if_list: *const u8 = null();
        if (f.enum_if)(h, null(), &mut if_list) != 0 || if_list.is_null() {
            if !if_list.is_null() {
                (f.free)(if_list);
            }
            (f.close)(h, null());
            return WifiStatus::ConnectFailed("枚举无线网卡失败".into());
        }
        // ★ 必须走 iface_slice：接口数为 0 时缓冲区里没有数组，直接 offset(8)
        //   解引用就是越界读（会崩）。同时这里**补上 free** —— 原来连接成功/失败
        //   都不释放，每连一次泄漏一块 wlanapi 分配的内存。
        let guid = match iface_slice(if_list).first() {
            Some(info) => info.guid,
            None => {
                (f.free)(if_list);
                (f.close)(h, null());
                return WifiStatus::ConnectFailed("没有可用的无线网卡".into());
            }
        };
        (f.free)(if_list);

        // 已在网的先断开，避免「已在其它网络」直接失败
        disc(h, &guid, null());

        if net.secure {
            let xml = profile_xml(ssid, pass, net.auth);
            let xml_w = wide(&xml);
            let mut reason: u32 = 0;
            let rc = setp(h, &guid, 0, xml_w.as_ptr(), null(), 1, null(), &mut reason);
            if rc != 0 {
                // 1062? 常见：密码长度不合法（<8 位）等 → 归为密码问题
                (f.close)(h, null());
                return WifiStatus::BadPassword;
            }
        }

        // 连接：加密网用刚设置的 Profile；开放网用 discovery_unsecure
        let ssid_u = ssid.as_bytes();
        let mut dot11 = Dot11Ssid { len: ssid_u.len().min(32) as u32, ssid: [0u8; 32] };
        dot11.ssid[..dot11.len as usize].copy_from_slice(&ssid_u[..dot11.len as usize]);
        let profile_w = wide(ssid);
        let params = if net.secure {
            WlanConnParams {
                mode: 0, // wlan_connection_mode_profile
                profile: profile_w.as_ptr(),
                ssid: &mut dot11,
                desired_bssid_list: null(),
                bss_type: 1, // infrastructure
                flags: 0,
            }
        } else {
            WlanConnParams {
                mode: 3, // wlan_connection_mode_discovery_unsecure
                profile: null(),
                ssid: &mut dot11,
                desired_bssid_list: null(),
                bss_type: 1,
                flags: 0,
            }
        };
        if conn(h, &guid, &params, null()) != 0 {
            (f.close)(h, null());
            return WifiStatus::ConnectFailed("WlanConnect 调用失败".into());
        }

        // 轮询接口状态：最多 22 秒，300ms 一次
        let mut saw_auth = false;
        let mut connected = false;
        for _ in 0..74 {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let st = iface_state(&f, qry, h, &guid);
            if st == 1 {
                connected = true;
                break;
            }
            if st == 7 {
                saw_auth = true;
            }
        }

        (f.close)(h, null());

        if connected {
            if internet_ok() {
                WifiStatus::Connected
            } else {
                WifiStatus::NoInternet
            }
        } else if saw_auth {
            WifiStatus::BadPassword
        } else {
            WifiStatus::ConnectFailed("无法关联到该网络（信号太弱或路由器拒绝）".into())
        }
    }
}

/// 后台线程连接
pub fn connect_async(ssid: String, pass: String, tx: Sender<WifiMsg>) {
    let st = connect(&ssid, &pass);
    let _ = tx.send(WifiMsg::ConnectDone(st));
}

/// 连接一个**已保存**的 WiFi（profile 已在系统里，不需要输密码）。
/// 扫描被位置权限拦下时的降级路径 —— 至少让用户能连回以前连过的网络。
pub fn connect_saved(ssid: &str) -> WifiStatus {
    let f = match WlanLib::load() {
        Ok(f) => f,
        Err(e) => return WifiStatus::ConnectFailed(e),
    };
    let (conn, disc, _setp, qry) = match f.connect_fns() {
        Ok(v) => v,
        Err(e) => return WifiStatus::ConnectFailed(e),
    };
    unsafe {
        let mut h: isize = 0;
        let mut ver: u32 = 0;
        let rc0 = (f.open)(2, null(), &mut ver, &mut h);
        if rc0 != 0 {
            return WifiStatus::ConnectFailed(wlan_open_err(rc0));
        }
        let mut if_list: *const u8 = null();
        if (f.enum_if)(h, null(), &mut if_list) != 0 || if_list.is_null() {
            if !if_list.is_null() {
                (f.free)(if_list);
            }
            (f.close)(h, null());
            return WifiStatus::ConnectFailed("枚举无线网卡失败".into());
        }
        // ★ 同上：接口数为 0 时不能按 WLAN_INTERFACE_INFO 解引用（越界读 → 崩）
        let guid = match iface_slice(if_list).first() {
            Some(info) => info.guid,
            None => {
                (f.free)(if_list);
                (f.close)(h, null());
                return WifiStatus::ConnectFailed("没有可用的无线网卡".into());
            }
        };
        (f.free)(if_list);

        // 已在别的网络上就先断开，避免「已在其它网络」直接失败
        disc(h, &guid, null());

        let ssid_u = ssid.as_bytes();
        let mut dot11 = Dot11Ssid { len: ssid_u.len().min(32) as u32, ssid: [0u8; 32] };
        dot11.ssid[..dot11.len as usize].copy_from_slice(&ssid_u[..dot11.len as usize]);
        let profile_w = wide(ssid);
        let params = WlanConnParams {
            mode: 0, // wlan_connection_mode_profile：用系统里已存的 profile
            profile: profile_w.as_ptr(),
            ssid: &mut dot11,
            desired_bssid_list: null(),
            bss_type: 1, // infrastructure
            flags: 0,
        };
        if conn(h, &guid, &params, null()) != 0 {
            (f.close)(h, null());
            return WifiStatus::ConnectFailed("WlanConnect 调用失败（该网络可能不在范围内）".into());
        }

        let mut saw_auth = false;
        let mut connected = false;
        for _ in 0..74 {
            std::thread::sleep(std::time::Duration::from_millis(300));
            let st = iface_state(&f, qry, h, &guid);
            if st == 1 {
                connected = true;
                break;
            }
            if st == 7 {
                saw_auth = true;
            }
        }
        (f.close)(h, null());
        if connected {
            if internet_ok() {
                WifiStatus::Connected
            } else {
                WifiStatus::NoInternet
            }
        } else if saw_auth {
            WifiStatus::BadPassword
        } else {
            WifiStatus::ConnectFailed("无法关联到该网络（可能不在范围内）".into())
        }
    }
}

/// 后台线程连接已保存的网络
pub fn connect_saved_async(ssid: String, tx: Sender<WifiMsg>) {
    let st = connect_saved(&ssid);
    let _ = tx.send(WifiMsg::ConnectDone(st));
}

/* ============================ 因特网探测 ============================ */

/* ws2_32 函数指针类型（模块级，供 OnceLock 缓存） */
type WsaStartupF = unsafe extern "system" fn(u16, *mut u8) -> i32;
type WsaCleanupF = unsafe extern "system" fn() -> i32;
type WsaSocketF = unsafe extern "system" fn(i32, i32, i32) -> usize;
type WsaConnectF = unsafe extern "system" fn(usize, *const u8, i32) -> i32;
type WsaSelectF = unsafe extern "system" fn(i32, *mut u8, *mut u8, *mut u8, *const u8) -> i32;
type WsaCloseSocketF = unsafe extern "system" fn(usize) -> i32;
type WsaIoctlF = unsafe extern "system" fn(usize, i32, *mut u32) -> i32;
/// int getsockopt(SOCKET, int level, int optname, char *optval, int *optlen)
type WsaGetSockOptF = unsafe extern "system" fn(usize, i32, i32, *mut u8, *mut i32) -> i32;

#[derive(Clone, Copy)]
struct WsaFns {
    startup: WsaStartupF,
    cleanup: WsaCleanupF,
    sock: WsaSocketF,
    conn: WsaConnectF,
    sel: WsaSelectF,
    close: WsaCloseSocketF,
    ioctl: WsaIoctlF,
    getopt: WsaGetSockOptF,
}

/// TCP 探测 223.5.5.5:53（阿里 DNS），2.5 秒超时。
/// 比 InternetGetConnectedState 可靠（那个只要「配置过连接」就返回真）。
pub fn internet_ok() -> bool {
    use std::sync::OnceLock;
    static CACHE: OnceLock<Option<WsaFns>> = OnceLock::new();
    let cached = CACHE.get_or_init(|| unsafe {
        let name: Vec<u16> = "ws2_32.dll\0".encode_utf16().collect();
        let h = LoadLibraryW(name.as_ptr());
        if h.is_null() {
            return None;
        }
        // ★ 同 WlanLib::load()：GetProcAddress 要 ANSI 字节串，不能传 UTF-16。
        //   这里之前也写错了 → internet_ok() 永远返回 false，
        //   于是「连上了却报无因特网」。
        let get = |name: &str| -> Option<unsafe extern "system" fn() -> isize> {
            let mut n: Vec<u8> = name.bytes().chain(std::iter::once(0)).collect();
            GetProcAddress(h, n.as_mut_ptr())
        };
        let (
            Some(startup),
            Some(cleanup),
            Some(sock),
            Some(conn),
            Some(sel),
            Some(close),
            Some(ioctl),
            Some(getopt),
        ) = (
            get("WSAStartup"),
            get("WSACleanup"),
            get("socket"),
            get("connect"),
            get("select"),
            get("closesocket"),
            get("ioctlsocket"),
            get("getsockopt"),
        )
        else {
            return None;
        };
        Some(WsaFns {
            startup: std::mem::transmute::<_, WsaStartupF>(startup),
            cleanup: std::mem::transmute::<_, WsaCleanupF>(cleanup),
            sock: std::mem::transmute::<_, WsaSocketF>(sock),
            conn: std::mem::transmute::<_, WsaConnectF>(conn),
            sel: std::mem::transmute::<_, WsaSelectF>(sel),
            close: std::mem::transmute::<_, WsaCloseSocketF>(close),
            ioctl: std::mem::transmute::<_, WsaIoctlF>(ioctl),
            getopt: std::mem::transmute::<_, WsaGetSockOptF>(getopt),
        })
    });
    let fns = match cached {
        Some(f) => *f,
        None => return false,
    };
    unsafe {
        // WSADATA 在 x64 上是 408 字节（wVersion..lpVendorInfo）
        let mut wsa = [0u8; 408];
        if (fns.startup)(0x0202, wsa.as_mut_ptr()) != 0 {
            return false;
        }
        let ok = probe_internet(&fns);
        // ★ 必须成对调用：原来每次只 WSAStartup 不 WSACleanup，
        //   每探测一次引用计数 +1（长时间运行会累积）。
        (fns.cleanup)();
        ok
    }
}

unsafe fn probe_internet(f: &WsaFns) -> bool {
    let s = (f.sock)(2 /*AF_INET*/, 1 /*SOCK_STREAM*/, 0);
    if s == usize::MAX || s == 0 {
        return false;
    }
    // 非阻塞 connect + select 2.5s
    const FIONBIO: i32 = -2147195266; // 0x8004667E as i32
    const SOL_SOCKET: i32 = 0xFFFF;
    const SO_ERROR: i32 = 0x1007;
    let mut nonblock: u32 = 1;
    (f.ioctl)(s, FIONBIO, &mut nonblock);

    // sockaddr_in { family=AF_INET(2), port=htons(53), addr=223.5.5.5, zero }
    let mut sa = [0u8; 16];
    sa[0] = 2;
    sa[1] = 0;
    sa[2] = 0;
    sa[3] = 53; // 53 大端 = 0x0035
    sa[4] = 223;
    sa[5] = 5;
    sa[6] = 5;
    sa[7] = 5;
    let rc = (f.conn)(s, sa.as_ptr(), 16);
    let ok = if rc == 0 {
        true
    } else {
        // WSAEWOULDBLOCK (10035) 才继续 select
        // x64 的 fd_set：fd_count(u32) 后**对齐到 8** 再排 fd_array[64]
        let mut fds = [0u8; 8 + 64 * 8];
        fds[0..4].copy_from_slice(&1u32.to_ne_bytes());
        fds[8..16].copy_from_slice(&s.to_ne_bytes());
        // timeval { long tv_sec; long tv_usec; } —— 两个都是 32 位！
        // ★★ 原来把 2500 写进 tv_sec，等于 **2500 秒（41 分钟）**超时：
        //     网络丢包/被防火墙静默丢弃时，这个探测会把调用线程挂死 41 分钟
        //     （连接流程等它 → 界面一直「正在连接…」）。这里改成 2 秒 + 500 毫秒。
        let mut timeout = [0u8; 8];
        timeout[0..4].copy_from_slice(&2u32.to_ne_bytes()); // tv_sec  = 2
        timeout[4..8].copy_from_slice(&500_000u32.to_ne_bytes()); // tv_usec = 0.5s
        let w = fds.as_mut_ptr();
        let rc = (f.sel)(0, null_mut(), w, null_mut(), timeout.as_ptr());
        if rc <= 0 {
            false
        } else {
            // select 报「可写」也可能是连接**失败**后才可写，必须查 SO_ERROR，
            // 否则路由器拒绝 / 端口被墙时会误判成「已经能上网」。
            let mut err: i32 = 0;
            let mut elen: i32 = 4;
            let g = (f.getopt)(
                s,
                SOL_SOCKET,
                SO_ERROR,
                &mut err as *mut i32 as *mut u8,
                &mut elen,
            );
            // 查不到就退回宽松判断（select 可写即认为通），避免误报断网
            g != 0 || err == 0
        }
    };
    (f.close)(s);
    ok
}

/* ============================ 布局回归测试 ============================
 * 这些断言锁死 wlanapi.h 的结构体布局。WiFi「扫不出列表 / 扫出来全是乱码」
 * 的两个历史 bug 都出在布局上：
 *   1) WLAN_AVAILABLE_NETWORK 漏了 dot11PhyTypes[8]（32 字节）
 *      → signal_quality / security_enabled / default_auth 全部错位，
 *        信号值、加密状态、认证方式全错，生成的 Profile XML 也错 → 连接必失败；
 *   2) 数组步长常量写成 600（真值 628）→ 从第 2 个网络起读到的是垃圾。
 * 只要有人再改动字段顺序或漏字段，cargo test 会立刻红。
 */
#[cfg(test)]
mod layout_tests {
    use super::*;

    #[test]
    fn avail_net_matches_wlanapi_layout() {
        assert_eq!(std::mem::size_of::<Dot11Ssid>(), 36, "DOT11_SSID 必须是 4+32");
        assert_eq!(
            std::mem::size_of::<WlanAvailNet>(),
            628,
            "WLAN_AVAILABLE_NETWORK 必须是 628 字节（512 名 + 36 SSID + 48 标量 + 32 phyTypes）"
        );
        assert_eq!(AVAIL_NET_SIZE, 628, "数组步长必须等于结构体大小");
        // 关键字段偏移（wlanapi.h 里的实际位置）
        assert_eq!(std::mem::offset_of!(WlanAvailNet, signal_quality), 604);
        assert_eq!(std::mem::offset_of!(WlanAvailNet, security_enabled), 608);
        assert_eq!(std::mem::offset_of!(WlanAvailNet, default_auth), 612);
        assert_eq!(std::mem::offset_of!(WlanAvailNet, default_cipher), 616);
    }

    #[test]
    fn if_info_matches_wlanapi_layout() {
        assert_eq!(std::mem::size_of::<WlanIfInfo>(), IF_INFO_SIZE);
        assert_eq!(IF_INFO_SIZE, 532, "WLAN_INTERFACE_INFO = GUID(16) + 描述(512) + 状态(4)");
        assert_eq!(PROFILE_INFO_SIZE, 516, "WLAN_PROFILE_INFO = 名称(512) + flags(4)");
    }

    /// 崩溃回归：没有无线网卡时，WlanEnumInterfaces 只返回 8 字节计数头，
    /// 里面**没有** WLAN_INTERFACE_INFO 数组。旧代码直接 `offset(8)` 按
    /// 532 字节结构解引用 → 越界读 → 访问冲突，整个桌面直接消失。
    /// （用户场景：机器没 WiFi 硬件，点一个「已保存的网络」就崩。）
    #[test]
    fn iface_slice_survives_zero_interfaces() {
        let mut buf = vec![0u8; 8];
        buf[0..4].copy_from_slice(&0u32.to_ne_bytes());
        let s = unsafe { iface_slice(buf.as_ptr()) };
        assert!(s.is_empty(), "接口数为 0 时必须返回空切片，绝不能解引用");
        // 空指针同样要安全
        assert!(unsafe { iface_slice(std::ptr::null()) }.is_empty());
    }

    /// 正例：两个接口、步长必须是 532（读错步长会拿到隔壁接口的 GUID）
    #[test]
    fn iface_slice_reads_real_list() {
        let mut buf = vec![0u8; 8 + 532 * 2];
        buf[0..4].copy_from_slice(&2u32.to_ne_bytes());
        // 第二个接口 GUID 的 data1 写个标记
        buf[8 + 532..8 + 532 + 4].copy_from_slice(&0xDEAD_BEEFu32.to_ne_bytes());
        let s = unsafe { iface_slice(buf.as_ptr()) };
        assert_eq!(s.len(), 2);
        assert_eq!(s[1].guid.data1, 0xDEAD_BEEF);
    }

    /// WLAN_CONNECTION_PARAMETERS 布局错一个字段，WlanConnect 就会
    /// 从错误偏移读一个「指针」并解引用 → 必然崩。
    #[test]
    fn conn_params_layout() {
        assert_eq!(
            std::mem::size_of::<WlanConnParams>(),
            40,
            "x64：u32 + 4 填充 + 3 个指针 + 2 个 u32 = 40"
        );
        assert_eq!(std::mem::offset_of!(WlanConnParams, profile), 8);
        assert_eq!(std::mem::offset_of!(WlanConnParams, ssid), 16);
        assert_eq!(std::mem::offset_of!(WlanConnParams, desired_bssid_list), 24);
        assert_eq!(std::mem::offset_of!(WlanConnParams, bss_type), 32);
        assert_eq!(std::mem::offset_of!(WlanConnParams, flags), 36);
    }
}
