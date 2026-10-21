// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  main.rs - 程序入口（竹影清风PE启动核心 / ZYWBoot）
 *  竹影清风制作  FirTeam出品
 *
 *  · 启动 → 随机一个主题色 → 跑加载界面（后台线程 + 定时器轮询进度）
 *  · 加载完成 → 切到桌面 / 任务栏外壳
 *  · 特色：切换主题色（开始按钮「田」、托盘图标、任务栏底色均随主题变化）/ 刷新系统
 ******************************************************************************/

#![windows_subsystem = "windows"]

mod fonts;
mod hw;
mod icons;
mod layout;
mod theme;
mod sys;
mod tools;
mod ui;
mod wifi;

use std::sync::mpsc::{Receiver, Sender};
use std::time::Duration;

use iced::{Task, Theme};

use tools::{Action, BootMsg, StepState};

/* ============================ 状态 ============================ */
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Phase {
    #[default]
    Boot,
    Desktop,
}

#[derive(Debug, Clone)]
pub enum Message {
    Tick,            // 时钟 + 加载进度轮询
    StartToggle,     // 开始菜单开/关
    CloseMenus,      // 点空白关闭菜单
    ThemeMenuToggle, // 主题菜单开/关
    ThemePick(usize),
    TrayVolume,      // 托盘音量点击 → 展开音量浮层
    TrayNetwork,     // 托盘网络点击 → 开/关网络浮层（真实状态 + 操作）
    TrayLang,        // 托盘语言点击 → 切换输入法 / 展开输入法列表
    TrayWinClose(usize), // 右键菜单「关闭程序」→ 关闭该程序（发 WM_CLOSE）
    WinMenu(usize),      // 任务栏程序图标右键 → 弹出操作菜单（最小化 / 关闭）
    WinMin(usize),       // 右键菜单「最小化 / 还原」→ toggle_window
    NetOpenManager,  // 网络浮层：打开网络管理（PENetwork）
    NetReinit,       // 网络浮层：重新初始化网络（wpeutil InitializeNetwork）
    /* ---- 自研 WiFi（wlanapi）：扫描 → 选网 → 输密码 → 连接 ---- */
    WifiScan,           // 扫描 WiFi 列表
    WifiPick(String),   // 选中某个 WiFi（进入输密码）
    WifiInput(String),  // 密码输入框内容变化
    WifiConnect,        // 开始连接
    WifiBack,           // 从输密码返回列表
    WifiPickSaved(String), // 选中「已保存的网络」→ 直接连（不用输密码）
    WifiOpenLocation,   // 扫描被位置权限拦 → 打开「设置 → 位置」
    SetVolume(u8),   // 音量浮层：设定到指定百分比
    ToggleMute,      // 音量浮层：静音 / 取消静音
    ImeSelect(usize),// 输入法浮层：选中第 N 个输入法
    TaskbarWin(usize),   // 点击任务栏上的运行中程序（索引 → sys::WindowItem）
    ImeMenuToggle,   // 输入法列表浮层开/关
    PopupClose,
    Launch(Action),  // 启动某个动作（桌面/任务栏/开始菜单共用）
    LaunchLine(String), // 桌面图标（Desktop.ini 外置配置）→ 直接跑一条命令行
    Noop,            // 占位：托盘里只显示不响应的格子
    Resized(u32, u32), // 客户区尺寸变化（物理像素）
}

pub struct App {
    pub phase: Phase,
    pub accent: usize,
    pub boot_progress: f32,
    pub boot_label: String,
    pub boot_title: String,
    pub boot_fail: Vec<String>,
    /// 加载步骤列表（显示名 + 状态 + 本步真实命令行），加载界面按此渲染
    /// 「正在执行 / 等待执行」两个命令框（内容全部来自 Boot.ini，无占位文案）
    pub boot_steps: Vec<tools::BootStepUi>,
    pub start_open: bool,
    pub theme_menu_open: bool,
    /// 输入法列表浮层（托盘语言格点击展开）
    pub ime_open: bool,
    /// ★ 浮层打开时**冻结**的输入法列表。
    /// 以前是「画的时候调一次 ime_list()、点的时候再调一次」——两次结果
    /// 若顺序不同（注册表子键枚举顺序不保证稳定），点第 i 项就会切错，
    /// 表现就是「点了半天选不中」。现在绘制与点击共用这一份快照。
    pub ime_items: Vec<sys::ImeItem>,
    pub popup: Option<String>,
    pub clock: String,
    pub boot_rx: Option<Receiver<BootMsg>>,
    /// 客户区尺寸（iced 上报的逻辑像素，已按 DPI 折算），resize 时更新
    pub view_px: (u32, u32),
    /// UI 自动分辨率缩放系数。1.0 = 用 theme.rs 里的原始尺寸（普通分辨率）；
    /// 低分辨率时由 fit_scale() 自动缩小到 0.6~1.0。只影响元素尺寸，
    /// 不影响 view_size() 的坐标空间。
    pub scale: f32,
    /// 硬件属性探测结果（桌面右上角面板用）。Boot→Desktop 时跑一次 detect()。
    pub hw: crate::hw::HwInfo,
    /// 桌面图标（外置 Desktop.ini 驱动，启动时读一次）
    pub desktop: Vec<tools::DesktopItem>,
    /// 任务栏「运行中程序」列表（每次 Tick 刷新 EnumWindows）
    pub wins: Vec<sys::WindowItem>,
    /// 每个运行中程序的**真实 exe 图标**（None = 该程序没图标 → 界面回退到自绘
    /// Icon::AppWin）。与 wins 一一对应；只在 pid 序列变化时重建。
    pub win_icons: Vec<Option<iced::widget::image::Handle>>,
    /// 与 win_icons 对应的 pid 序列，用来判断要不要重取图标
    pub win_icons_pid: Vec<u32>,
    /// 音量滑块是否展开（托盘音量格左键）
    pub vol_popup: bool,
    pub net_popup: bool,
    /// 运行程序右键菜单（Some(索引) = 菜单开着，指向任务栏程序图标）
    pub win_menu: Option<usize>,
    /* ---- 自研 WiFi 状态 ---- */
    /// WiFi 消息通道（后台扫描/连接线程 → UI）
    pub wifi_tx: Sender<wifi::WifiMsg>,
    pub wifi_rx: Option<Receiver<wifi::WifiMsg>>,
    /// 扫描到的 WiFi 列表
    pub wifi_list: Vec<wifi::WifiNet>,
    /// 正在扫描
    pub wifi_scanning: bool,
    /// 选中的 SSID（Some = 显示密码输入框）
    pub wifi_sel: Option<String>,
    /// 密码输入框内容
    pub wifi_input: String,
    /// 正在连接的 SSID（Some = 显示连接中）
    pub wifi_busy: Option<String>,
    /// 最近一次连接结果提示
    pub wifi_result: Option<(bool, String)>, // (是否成功, 文本)
    /// 最近一次**扫描失败**的原因（位置权限 / 没有无线网卡…）。
    /// 以前这里只有「未扫描到 WiFi 网络」一句，用户完全看不出为什么，
    /// 还会被误导成「缺 dll」。
    pub wifi_err: Option<String>,
    /// 扫描被位置权限拦下时退回的「已保存的网络」列表
    pub wifi_saved: Vec<String>,
    pub muted: bool,
    pub volume_pct: u8,
    /// Tick 计数。音量和联网状态不用每 200ms 都去问系统（COM 调用可能阻塞），
    /// 每 5 次（1 秒）同步一次即可。
    pub tick_seq: u32,
    /// 联网状态缓存（Tick 每秒刷新；UI 直接读，不再每帧调 wininet）
    pub net_ok: bool,
}

impl Default for App {
    fn default() -> Self {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || tools::run_boot_steps(tx));
        let (wtx, wrx) = std::sync::mpsc::channel();
        let cfg = tools::boot_config();
        // 只读一次音量：Core Audio 首次要 CoCreateInstance，没必要跑两遍
        let vol = sys::volume().unwrap_or((70, false));
        App {
            phase: Phase::Boot,
            accent: if cfg.random_color { random_accent() } else { 0 },
            boot_progress: 0.0,
            boot_label: "正在准备…".into(),
            boot_title: cfg.title,
            boot_fail: Vec::new(),
            boot_steps: tools::load_boot_steps()
                .iter()
                .map(|s| tools::BootStepUi {
                    name: s.name.clone(),
                    state: StepState::Pending,
                    cmds: tools::step_display_cmds(s),
                    done: 0,
                })
                .collect(),
            start_open: false,
            theme_menu_open: false,
            ime_open: false,
            ime_items: Vec::new(),
            popup: None,
            clock: sys::clock_string(),
            boot_rx: Some(rx),
            view_px: (theme::FALLBACK_W as u32, theme::FALLBACK_H as u32),
            scale: 1.0,
            hw: crate::hw::HwInfo::default(),
            desktop: tools::load_desktop_items(),
            wins: Vec::new(),
            win_icons: Vec::new(),
            win_icons_pid: Vec::new(),
            vol_popup: false,
            net_popup: false,
            win_menu: None,
            wifi_tx: wtx,
            wifi_rx: Some(wrx),
            wifi_list: Vec::new(),
            wifi_scanning: false,
            wifi_sel: None,
            wifi_input: String::new(),
            wifi_busy: None,
            wifi_result: None,
            wifi_err: None,
            wifi_saved: Vec::new(),
            // 只调一次 volume()：Core Audio 首次调用要 CoCreateInstance，
            // 调两次纯属浪费（而且两次结果理论上可能不同）。
            muted: vol.1,
            volume_pct: vol.0,
            tick_seq: 0,
            net_ok: sys::net_connected(),
        }
    }
}

impl App {
    /// 客户区尺寸（逻辑像素）。iced 上报的就是逻辑像素，不要再除 DPI。
    /// 注意：**这里刻意传 1.0**，让坐标空间永远等于 iced 上报的逻辑像素，
    /// 与 `app.scale`（自动分辨率缩放）无关——否则会把界面整体缩放、图标错位。
    pub fn view_size(&self) -> (f32, f32) {
        layout::logical_size(self.view_px.0, self.view_px.1, 1.0)
    }
    /// 自动分辨率缩放系数。普通分辨率 = 1.0（视图与未缩放完全一致）；
    /// 低分辨率时按比例缩小到 0.6~1.0，让桌面/面板装得下。
    pub fn px(&self, v: f32) -> f32 {
        v * self.scale
    }
    /// 当前任务栏高度（固定，不随分辨率缩放；仅右上角面板按分辨率缩放）
    pub fn bar_h(&self) -> f32 {
        theme::BAR_H
    }

    /// 刷新任务栏程序的真实图标。
    /// **只在 pid 序列变化时重建** —— 提取图标要读 exe 资源、转像素，
    /// 不能每 200ms 的 Tick 都做一遍。
    pub fn refresh_win_icons(&mut self) {
        let same = self.win_icons.len() == self.wins.len()
            && self
                .wins
                .iter()
                .zip(self.win_icons_pid.iter())
                .all(|(w, p)| w.pid == *p);
        if same {
            return;
        }
        self.win_icons.clear();
        self.win_icons_pid.clear();
        for w in &self.wins {
            self.win_icons.push(win_icon(w.pid));
            self.win_icons_pid.push(w.pid);
        }
    }
}

/* ---- 任务栏程序图标缓存：exe 路径 → 图标（None = 没图标，界面用自绘兜底） ----
 * 同一程序开多个窗口时 pid 相同，靠这份缓存避免重复提取。 */
static APP_ICON_CACHE: std::sync::Mutex<
    Option<std::collections::HashMap<String, Option<iced::widget::image::Handle>>>,
> = std::sync::Mutex::new(None);

fn win_icon(pid: u32) -> Option<iced::widget::image::Handle> {
    let exe = sys::exe_path_of_pid(pid)?;
    let mut g = APP_ICON_CACHE.lock().unwrap();
    let map = g.get_or_insert_with(std::collections::HashMap::new);
    if let Some(v) = map.get(&exe) {
        return v.clone();
    }
    let v = sys::app_icon_rgba(&exe).map(|(w, h, px)| iced::widget::image::Handle::from_rgba(w, h, px));
    map.insert(exe, v.clone());
    v
}

fn random_accent() -> usize {
    use std::time::{SystemTime, UNIX_EPOCH};
    let n = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    (n % (theme::ACCENTS.len() as u128)) as usize
}

/// 基准分辨率：布局常量按此设计。
const REF_W: f32 = 1280.0;
const REF_H: f32 = 800.0;

/// 自动适配分辨率：以「可用逻辑尺寸 / 基准」的较小边为缩放系数。
///
/// 上下限都放开：低分辨率（1024x768 / 1366x768）能按比例缩小组件，
/// 高分辨率（2K / 4K）也能等比放大，**界面永远铺满窗口且比例一致**
/// —— 这才是「自适应分辨率」而不是「只在低分辨率下勉强塞得下」。
/// 上下限防止极端比例（如超宽屏 / 竖屏）把 UI 拉变形。
fn fit_scale(vw: f32, vh: f32) -> f32 {
    let s = (vw / REF_W).min(vh / REF_H);
    s.clamp(0.55, 2.2)
}

/* ============================ 更新 ============================ */
fn update(app: &mut App, msg: Message) -> Task<Message> {
    match msg {
        Message::Tick => {
            app.clock = sys::clock_string();
            app.tick_seq = app.tick_seq.wrapping_add(1);
            if let Some(rx) = &app.boot_rx {
                while let Ok(m) = rx.try_recv() {
                    match m {
                        BootMsg::Progress(p, label) => {
                            app.boot_progress = p;
                            app.boot_label = label;
                        }
                        BootMsg::Step(idx, st) => {
                            if let Some(row) = app.boot_steps.get_mut(idx) {
                                row.state = st;
                            }
                        }
                        BootMsg::Cmd(idx, n) => {
                            if let Some(row) = app.boot_steps.get_mut(idx) {
                                row.done = n;
                            }
                        }
                        BootMsg::Fail(s) => {
                            sys::log("FAIL", &s);
                            if !app.boot_fail.contains(&s) {
                                app.boot_fail.push(s);
                            }
                        }
                        BootMsg::Finished => {
                            app.phase = Phase::Desktop;
                            // 进入桌面即探测一次硬件（Win32 直读，不依赖 WMI）。
                            // 探测可能耗时几十~几百 ms，仅在开机切桌面的瞬间跑一次，
                            // 后续面板直接读 app.hw，不再重复探测。
                            app.hw = crate::hw::detect();
                        }
                    }
                }
            }
            // 进桌面后：刷任务栏「运行中程序」列表 + 同步音量状态
            if app.phase == Phase::Desktop {
                // ★ 记住「上一个真正在用的应用窗口」—— 用户点我们语言栏时，
                //   前台会变成 ZYWBoot 自己，切换输入法必须把消息投给这个窗口
                //   （否则等于发给自己，输入法纹丝不动）。
                sys::remember_foreground();
                app.wins = sys::list_windows();
                app.refresh_win_icons();
                // 右键菜单指向的程序如果已经不在列表里（被关掉/列表刷新），收起菜单
                if let Some(i) = app.win_menu {
                    if i >= app.wins.len() {
                        app.win_menu = None;
                    }
                }
                // 音量 / 联网状态每 5 个 Tick（1 秒）同步一次就够。
                // ★ 不能每 200ms 都读：Core Audio 是跨套间 COM 调用，
                //   设备被拔掉/音频服务重启时每次调用都要等超时，会把 UI 拖到卡死。
                if app.tick_seq % 5 == 0 {
                    if let Some((p, m)) = sys::volume() {
                        app.volume_pct = p;
                        app.muted = m;
                    }
                    app.net_ok = sys::net_connected();
                }
            }
            // WiFi 后台扫描/连接线程 → UI
            if let Some(rx) = &app.wifi_rx {
                while let Ok(m) = rx.try_recv() {
                    match m {
                        wifi::WifiMsg::ScanDone(list) => {
                            app.wifi_list = list;
                            app.wifi_scanning = false;
                            app.wifi_err = None;
                            app.wifi_saved.clear();
                        }
                        wifi::WifiMsg::ScanFail(e) => {
                            app.wifi_scanning = false;
                            app.wifi_list.clear();
                            app.wifi_err = Some(e);
                        }
                        wifi::WifiMsg::SavedProfiles(v) => {
                            app.wifi_saved = v;
                        }
                        wifi::WifiMsg::ConnectDone(st) => {
                            app.wifi_busy = None;
                            match st {
                                wifi::WifiStatus::Connected => {
                                    app.wifi_result = Some((true, "WiFi 已连接".into()));
                                    app.wifi_sel = None; // 回列表（下次打开就是已连状态）
                                }
                                wifi::WifiStatus::NoInternet => {
                                    app.wifi_result =
                                        Some((false, "已连上 WiFi，但无法访问因特网".into()));
                                }
                                wifi::WifiStatus::BadPassword => {
                                    app.wifi_result = Some((false, "连接失败：密码错误".into()));
                                }
                                wifi::WifiStatus::ConnectFailed(e) => {
                                    app.wifi_result = Some((false, format!("连接失败：{}", e)));
                                }
                            }
                        }
                    }
                }
            }
            Task::none()
        }
        Message::StartToggle => {
            app.start_open = !app.start_open;
            if app.start_open {
                app.theme_menu_open = false;
                app.ime_open = false;
                app.vol_popup = false;
                app.net_popup = false;
                app.win_menu = None;
            }
            Task::none()
        }
        Message::CloseMenus => {
            app.start_open = false;
            app.theme_menu_open = false;
            app.ime_open = false;
            app.vol_popup = false;
            app.net_popup = false;
            app.win_menu = None;
            Task::none()
        }
        Message::ThemeMenuToggle => {
            app.theme_menu_open = !app.theme_menu_open;
            if app.theme_menu_open {
                app.start_open = false;
                app.ime_open = false;
                app.net_popup = false;
                app.win_menu = None;
            }
            Task::none()
        }
        Message::ThemePick(i) => {
            app.accent = i;
            app.theme_menu_open = false;
            sys::log("INFO", &format!("切换主题：{}", theme::ACCENTS[i % theme::ACCENTS.len()].name));
            Task::none()
        }
        Message::TrayVolume => {
            // 左键：展开音量滑块（真正能调音量，不再是「点了没反应」）
            app.vol_popup = !app.vol_popup;
            if app.vol_popup {
                app.ime_open = false;
                app.net_popup = false;
                app.win_menu = None;
            }
            Task::none()
        }
        Message::TrayNetwork => {
            // 托盘网络格：开/关网络浮层（WiFi 列表 + 打开网络管理 / 重新初始化网络）
            app.net_popup = !app.net_popup;
            if app.net_popup {
                app.vol_popup = false;
                app.ime_open = false;
                app.win_menu = None;
                // 首次打开自动扫描一次 WiFi
                if app.wifi_list.is_empty() && !app.wifi_scanning && app.wifi_busy.is_none() {
                    app.wifi_scanning = true;
                    let tx = app.wifi_tx.clone();
                    std::thread::spawn(move || wifi::scan_async(tx));
                }
            }
            Task::none()
        }
        Message::NetOpenManager => {
            // 网络浮层：打开网络管理（外置 PENetwork），失败则弹窗说明
            app.net_popup = false;
            let l = tools::resolve(Action::Network);
            match l {
                tools::Launch::Run(line) => {
                    sys::run(&line);
                }
                tools::Launch::Shell(t, a) => {
                    sys::shell_open(&t, &a);
                }
                tools::Launch::Missing(m) => {
                    sys::log("WARN", &format!("网络管理启动失败：{}", m));
                    app.popup = Some(m.to_string());
                }
            }
            Task::none()
        }
        Message::NetReinit => {
            // 网络浮层：重新初始化网络（wpeutil InitializeNetwork，浮层保持打开）
            let line = format!("\"{}\\wpeutil.exe\" InitializeNetwork", sys::sys_dir());
            let ok = sys::run(&line);
            sys::log(
                "INFO",
                &format!(
                    "重新初始化网络：{}",
                    if ok { "已发起 wpeutil InitializeNetwork" } else { "wpeutil 启动失败" }
                ),
            );
            Task::none()
        }
        Message::WifiScan => {
            // 扫描 WiFi（后台线程，结果经 wifi_rx 回来）
            app.wifi_scanning = true;
            app.wifi_result = None;
            app.wifi_err = None;
            app.wifi_saved.clear();
            let tx = app.wifi_tx.clone();
            std::thread::spawn(move || wifi::scan_async(tx));
            Task::none()
        }
        Message::WifiPickSaved(ssid) => {
            // 「已保存的网络」：profile 已在系统里 → 直接连，不用输密码
            app.wifi_busy = Some(ssid.clone());
            app.wifi_result = None;
            let tx = app.wifi_tx.clone();
            std::thread::spawn(move || wifi::connect_saved_async(ssid, tx));
            Task::none()
        }
        Message::WifiOpenLocation => {
            // 扫描被位置权限拦下 → 一键打开「设置 → 隐私和安全性 → 位置」
            wifi::open_location_settings();
            sys::log("INFO", "打开位置设置（ms-settings:privacy-location）");
            Task::none()
        }
        Message::WifiPick(ssid) => {
            // 选中 WiFi → 显示密码输入框
            app.wifi_sel = Some(ssid);
            app.wifi_input.clear();
            app.wifi_result = None;
            Task::none()
        }
        Message::WifiInput(s) => {
            app.wifi_input = s;
            Task::none()
        }
        Message::WifiConnect => {
            // 开始连接（后台线程，可能要轮询 20+ 秒）
            if let Some(ssid) = app.wifi_sel.clone() {
                app.wifi_busy = Some(ssid.clone());
                app.wifi_result = None;
                let pass = app.wifi_input.clone();
                let tx = app.wifi_tx.clone();
                std::thread::spawn(move || wifi::connect_async(ssid, pass, tx));
            }
            Task::none()
        }
        Message::WifiBack => {
            app.wifi_sel = None;
            app.wifi_input.clear();
            Task::none()
        }
        Message::TrayWinClose(i) => {
            // 右键菜单「关闭程序」：温和关闭该程序（WM_CLOSE，走程序自己的退出流程）
            app.win_menu = None;            if let Some(w) = app.wins.get(i).cloned() {
                sys::close_window(w.hwnd);
                sys::log("INFO", &format!("关闭程序：{}", w.title));
            }
            Task::none()
        }
        Message::WinMenu(i) => {
            // 任务栏程序图标右键：开/关该程序的操作菜单（互斥其它浮层）
            app.win_menu = if app.win_menu == Some(i) { None } else { Some(i) };
            if app.win_menu.is_some() {
                app.start_open = false;
                app.theme_menu_open = false;
                app.ime_open = false;
                app.vol_popup = false;
                app.net_popup = false;
            }
            Task::none()
        }
        Message::WinMin(i) => {
            // 右键菜单「最小化 / 还原」：复用 toggle_window（前台→最小化，否则恢复置前）
            app.win_menu = None;
            if let Some(w) = app.wins.get(i).cloned() {
                sys::toggle_window(w.hwnd);
            }
            Task::none()
        }
        Message::TrayLang => {
            // 语言格：展开输入法浮层（真实调用 ActivateKeyboardLayout）
            app.ime_open = !app.ime_open;
            if app.ime_open {
                app.vol_popup = false;
                app.net_popup = false;
                app.win_menu = None;
            } else {
                sys::ime_cycle();
            }
            Task::none()
        }
        Message::TaskbarWin(i) => {
            // 点击任务栏上的程序：前台/最小化切换（并收起右键菜单）
            app.win_menu = None;
            if let Some(w) = app.wins.get(i).cloned() {
                sys::toggle_window(w.hwnd);
            }
            Task::none()
        }
        Message::SetVolume(p) => {
            // 真实设置音量（不再只是「点了没反应」）
            let ok = sys::apply_volume(p);
            if ok {
                app.volume_pct = p;
                app.muted = p == 0;
            } else {
                sys::log("WARN", "设置音量失败（Core Audio 不可用：音频服务未运行 / 无播放设备）");
            }
            Task::none()
        }
        Message::ToggleMute => {
            let want = !app.muted;
            if sys::set_mute(want) {
                app.muted = want;
            } else {
                sys::log("WARN", "静音切换失败（Core Audio 不可用：音频服务未运行 / 无播放设备）");
            }
            Task::none()
        }
        Message::ImeSelect(i) => {
            // ★ 用**打开浮层时冻结的那份列表**，不要重新算 ——
            //   以前这里又调了一次 ime_list()，若顺序和绘制时不同就会切错项
            //   （「点了半天选不中」）。
            let it = app.ime_items.get(i).cloned();
            if let Some(it) = it {
                let ok = sys::ime_select_item(&it);
                sys::log(
                    "INFO",
                    &format!("输入法切换为：{}（{}）", it.name, if ok { "成功" } else { "未生效" }),
                );
            }
            app.ime_open = false;
            Task::none()
        }
        Message::ImeMenuToggle => {
            app.ime_open = !app.ime_open;
            if app.ime_open {
                // 打开时刷新并**冻结**输入法列表（TSF 列表读注册表，不能每帧读）
                sys::ime_refresh();
                app.ime_items = sys::ime_list();
                app.vol_popup = false;
                app.net_popup = false;
                app.win_menu = None;
            }
            Task::none()
        }
        Message::Noop => Task::none(),
        Message::Resized(w, h) => {
            if app.view_px != (w, h) {
                app.view_px = (w, h);
                let (lw, lh) = app.view_size();
                app.scale = fit_scale(lw, lh);
                sys::log(
                    "INFO",
                    &format!("客户区尺寸 {}x{} 缩放 {:.2}", w, h, app.scale),
                );
            }
            Task::none()
        }
        Message::PopupClose => {
            app.popup = None;
            Task::none()
        }
        Message::Launch(a) => {
            match a {
                Action::ThemeMenu => {
                    app.theme_menu_open = !app.theme_menu_open;
                    app.start_open = false;
                }
                Action::Refresh => {
                    sys::relaunch_self();
                    std::process::exit(0);
                }
                Action::Quit => {
                    std::process::exit(0);
                }
                other => {
                    let l = tools::resolve(other);
                    handle_launch(app, l);
                    app.start_open = false;
                    app.theme_menu_open = false;
                }
            }
            Task::none()
        }
        Message::LaunchLine(line) => {
            // 桌面图标由外置 Desktop.ini 驱动：直接跑配置里的命令行
            if !sys::run(&line) {
                let m = format!("启动失败：{}", line);
                sys::log("WARN", &m);
                app.popup = Some(m);
            }
            Task::none()
        }
    }
}

fn handle_launch(app: &mut App, l: tools::Launch) {
    match l {
        tools::Launch::Run(line) => {
            sys::run(&line);
        }
        tools::Launch::Shell(t, a) => {
            sys::shell_open(&t, &a);
        }
        tools::Launch::Missing(msg) => {
            sys::log("WARN", &format!("启动失败：{}", msg));
            app.popup = Some(msg.to_string());
        }
    }
}

/* ============================ 订阅 ============================ */
fn subscription(_app: &App) -> iced::Subscription<Message> {
    // 多分辨率：窗口尺寸变化时重算网格与图标坐标
    let resize = iced::window::resize_events()
        .map(|(_, size)| Message::Resized(size.width as u32, size.height as u32));
    iced::Subscription::batch(vec![
        iced::time::every(Duration::from_millis(200)).map(|_| Message::Tick),
        resize,
    ])
}

fn theme(_app: &App) -> Theme {
    Theme::Light
}

fn title(_app: &App) -> String {
    "竹影清风PE启动核心".to_string()
}

/* ============================ 入口 ============================ */
fn main() -> iced::Result {
    // DPI 感知要在建窗口之前打开，否则 GetSystemMetrics 拿到的是被虚拟化的尺寸
    sys::enable_dpi_awareness();
    sys::log("INFO", "ZYWBoot 启动：内嵌字体已注册，窗口=无边框全屏");

    // ---- 无边框全屏：铺满整个主屏工作区，位置锁 (0,0) ----
    // 之前是 86%/90% 的普通窗口（decorations: true），用户要求「成为真正的
    // 自绘桌面」：去掉标题栏/边框、铺满屏幕、resizable:false 防止拖出窗口。
    // 注意 iced 的 window::Settings::size 收的是**逻辑像素**，
    // 而 GetSystemMetrics 在 DPI-aware 进程里返回物理像素，所以要除以 scale。
    let (init_w, init_h) = {
        let d = sys::dpi().max(96) as f32;
        let scale = (d / 96.0).clamp(1.0, 3.0);
        let (sw, sh) = sys::screen_size().unwrap_or((1920, 1080));
        let work_w = (sw as f32 / scale).max(theme::MIN_VIEW_W);
        let work_h = (sh as f32 / scale).max(theme::MIN_VIEW_H);
        // 全屏：整个工作区都归我们，不再乘 0.86 / 0.90
        (work_w, work_h)
    };

    iced::application(title, update, ui::view)
        // 内嵌 CJK 字体字节（关键：不加载系统字体，PE 里必然没有中文字形 → 方块）
        .font(fonts::ZYWUI_TTF)
        // 内嵌真 Bold 面：cosmic-text 不做合成加粗，缺 Bold 面时标题全变方块
        .font(fonts::ZYWUI_BOLD_TTF)
        .default_font(fonts::regular())
        .theme(theme)
        .subscription(subscription)
        .window(iced::window::Settings {
            size: iced::Size::new(init_w, init_h),
            position: iced::window::Position::Specific(iced::Point { x: 0.0, y: 0.0 }),
            // 无边框：去掉标题栏与窗口边框
            decorations: false,
            // 自绘桌面不允许改变大小（否则用户能拖出一个「窗口中的窗口」）
            resizable: false,
            ..Default::default()
        })
        .run_with(move || {
            // 建好窗口后拿真实客户区尺寸。iced 的 window::get_size 是 Task，
            // 在 view() 里拿不到，只能在这里链一次；之后靠 resize_events 维护。
            let probe = iced::window::get_latest().then(|id| match id {
                Some(id) => iced::window::get_size(id)
                    .map(move |s| (s.width as u32, s.height as u32)),
                None => Task::none(),
            });
            (App::default(), probe.map(|(w, h)| Message::Resized(w, h)))
        })
}
