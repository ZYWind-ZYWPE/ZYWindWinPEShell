// SPDX-License-Identifier: Apache-2.0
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

mod boot;
mod fonts;
mod hw;
mod icons;
mod layout;
mod theme;
mod sys;
mod calendar;
mod lunar_table;
mod tool_list;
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
    AnimTick,        // 左列悬停胶囊动画帧
    StartToggle,     // 开始菜单开/关
    CloseMenus,      // 点空白关闭菜单
    ThemeMenuToggle, // 主题菜单开/关
    ThemePick(usize),
    TrayVolume,      // 托盘音量点击 → 展开音量浮层
    TrayNetwork,     // 托盘网络点击 → 开/关网络浮层（真实状态 + 操作）
    TrayLang,        // 托盘语言点击 → 切换输入法 / 展开输入法列表
    TrayBattery,     // 托盘电池图标点击 → 展开电池详情浮层
    TrayClock,       // 托盘时钟点击 → 展开日历浮层
    CalPrev,         // 日历：上个月
    CalNext,         // 日历：下个月
    CalToday,        // 日历：回到本月（点月份标题）
    TrayWinClose(usize), // 右键菜单「关闭程序」→ 关闭该程序（发 WM_CLOSE）
    WinMenu(usize),      // 任务栏程序图标右键 → 弹出操作菜单（只有「关闭程序」）
    BarMenu,             // 任务栏空白处右键 → 弹出系统工具菜单
    BarTaskMgr,          // 任务栏右键菜单：任务管理器
    BarCmd,              // 任务栏右键菜单：命令提示符（管理员）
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
    RailHover(usize),   // 开始菜单左列：鼠标移入图标按钮 → 显示名称气泡
    RailLeave(usize),    // 开始菜单左列：鼠标离开第 i 个图标按钮 → 胶囊收起
    ToolCatHover(usize), // 开始菜单：鼠标移入分类 → 右侧立即展开该类工具
    ToolCatPick(usize),  // 开始菜单：点击分类（与悬停同一行为，键盘/触屏也能用）
    ToolAreaLeave,       // 开始菜单：鼠标离开分类+工具区 → 收起右侧工具列
    LaunchTool(usize, usize), // 开始菜单工具列：启动「分类, 该类内序号」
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
    /// 启动界面命令行滚动累计时间（秒）；切换命令时归零
    pub boot_scroll_t: f32,
    /// 启动界面步骤列表当前纵向滚动偏移（平滑跟随当前步骤）
    pub boot_scroll_y: f32,
    /// 启动界面「执行中」旋转指示器累计时间（秒）
    pub boot_spin_t: f32,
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
    /// 任务栏时钟上行：「下午 10:16」
    pub clock: String,
    /// 任务栏时钟下行：「2026/12/7」
    pub clock_day: String,
    pub boot_rx: Option<Receiver<BootMsg>>,
    /// 客户区尺寸（iced 上报的逻辑像素，已按 DPI 折算），resize 时更新
    pub view_px: (u32, u32),
    /// 是否通过 `--size` / `ZYW_DEBUG_SIZE` 启动了调试窗口（带标题栏、可拖动缩放）
    pub debug_window: bool,
    /// UI 自动分辨率缩放系数。1.0 = 用 theme.rs 里的原始尺寸（普通分辨率）；
    /// 低分辨率时由 fit_scale() 自动缩小到 0.6~1.0。只影响元素尺寸，
    /// 不影响 view_size() 的坐标空间。
    pub scale: f32,
    /// 硬件属性探测结果（桌面右上角面板用）。Boot→Desktop 时跑一次 detect()。
    pub hw: crate::hw::HwInfo,
    /// 桌面图标（外置 Desktop.ini 驱动，启动时读一次）
    pub desktop: Vec<tools::DesktopItem>,
    /// 开始菜单工具列：工具分类（启动时通过工具箱 export: 接口后台读取一次）。
    /// 「全部」这一类在加载时就被剔掉（它只是所有分类的合集，展开后等于把
    /// 46 个工具再列一遍）。
    pub tool_groups: Vec<tool_list::ToolGroup>,
    /// 当前展开的分类下标；None = 只显示分类列，鼠标离开后回到这个状态
    pub tool_cat: Option<usize>,
    /// 左列图标轨道上当前悬停的按钮（None = 不显示名称气泡）
    pub rail_hover: Option<usize>,
    /// 左列悬停胶囊展开动画：当前/上次动画的按钮下标
    pub rail_anim_idx: Option<usize>,
    /// 展开进度 0.0（收起）→ 1.0（完全展开）
    pub rail_anim_p: f32,
    /// 上一次动画帧时间（计算 dt，全局动画时钟）
    pub rail_anim_last: Option<std::time::Instant>,
    /// 开始菜单整体滑出/收回进度 0.0（收起）→ 1.0（完全打开）
    pub start_anim_p: f32,
    /// 右侧二级菜单（工具列）滑入/滑出进度
    pub tool_anim_p: f32,
    /// 当前二级菜单动画对应的分类（收起动画期间保留，归零后才清空）
    pub tool_anim_cat: Option<usize>,
    /// Logo 呼吸动画累计时间（秒）
    pub logo_t: f32,
    pub tool_total: usize,
    pub tool_list_rx: Option<Receiver<Result<tool_list::ToolList, String>>>,
    pub tool_list_loading: bool,
    pub tool_list_status: String,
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
    /// 电池详情浮层（托盘电池图标左键）
    pub bat_popup: bool,
    /// 日历浮层（托盘时钟左键）
    pub cal_open: bool,
    /// 日历当前显示的年月（None = 跟随今天）
    pub cal_ym: Option<(i32, u32)>,
    /// 运行程序右键菜单（Some(索引) = 菜单开着，指向任务栏程序图标）
    pub win_menu: Option<usize>,
    /// 任务栏右键菜单的弹出锚点（窗口逻辑坐标，鼠标位置）；None = 不显示。
    pub bar_menu: Option<(f32, f32)>,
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
        let mut app = App {
            phase: Phase::Boot,
            accent: if cfg.random_color { random_accent() } else { 0 },
            boot_progress: 0.0,
            boot_label: "正在准备…".into(),
            boot_title: cfg.title,
            boot_fail: Vec::new(),
            boot_steps: tools::load_boot_steps()
                .iter()
                .map(|s| {
                    let cmds = tools::step_display_cmds(s);
                    tools::BootStepUi {
                        name: s.name.clone(),
                        state: StepState::Pending,
                        cmds: cmds.clone(),
                        current: 0,
                        results: vec![tools::CmdState::Pending; cmds.len()],
                    }
                })
                .collect(),
            boot_scroll_t: 0.0,
            boot_scroll_y: 0.0,
            boot_spin_t: 0.0,
            start_open: false,
            theme_menu_open: false,
            ime_open: false,
            ime_items: Vec::new(),
            popup: None,
            clock: sys::clock_parts().0,
            clock_day: sys::clock_parts().1,
            boot_rx: Some(rx),
            view_px: (theme::FALLBACK_W as u32, theme::FALLBACK_H as u32),
            debug_window: false,
            scale: 1.0,
            hw: crate::hw::HwInfo::default(),
            desktop: tools::load_desktop_items(),
            tool_groups: Vec::new(),
            tool_cat: None,
            rail_hover: None,
            rail_anim_idx: None,
            rail_anim_p: 0.0,
            rail_anim_last: None,
            start_anim_p: 0.0,
            tool_anim_p: 0.0,
            tool_anim_cat: None,
            logo_t: 0.0,
            tool_total: 0,
            tool_list_rx: None,
            tool_list_loading: false,
            tool_list_status: "启动时自动读取".into(),
            wins: Vec::new(),
            win_icons: Vec::new(),
            win_icons_pid: Vec::new(),
            vol_popup: false,
            net_popup: false,
            bat_popup: false,
            cal_open: false,
            cal_ym: None,
            win_menu: None,
            bar_menu: None,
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
        };
        // 启动时只读取一次；导出与图标提取全部在后台完成。
        refresh_tool_list(&mut app);
        app
    }
}

impl App {
    /// 客户区尺寸（逻辑像素）。iced 上报的就是逻辑像素，不要再除 DPI。
    /// 注意：**这里刻意传 1.0**，让坐标空间永远等于 iced 上报的逻辑像素，
    /// 与 `app.scale`（自动分辨率缩放）无关——否则会把界面整体缩放、图标错位。
    pub fn view_size(&self) -> (f32, f32) {
        layout::logical_size(self.view_px.0, self.view_px.1, 1.0)
    }
    /// 自动分辨率缩放系数：低分辨率等比缩小，普通/高分屏保持 1.0 原设计尺寸（不再放大）。
    /// 小窗口至少按 0.72 渲染，保证托盘浮层/面板文字仍可读。
    pub fn px(&self, v: f32) -> f32 {
        v * self.scale.clamp(0.72, 1.0)
    }
    /// 开始菜单几何（按当前分辨率缩放）；布局、图标层、悬停胶囊共用这一份。
    pub fn menu_m(&self) -> theme::MenuMetrics {
        theme::MenuMetrics::new(self.scale)
    }
    /// 当前任务栏高度：**按逻辑屏高实时算**（不是常量）。
    /// 逻辑像素已由 iced 折算掉 DPI，所以 4K@200%（1080 逻辑高）仍是 40px，
    /// 4K@100%（2160 逻辑高）自动放到 64px —— 高分屏上不再细得像一条线。
    /// 每次调用都按当前 view_size 重算，窗口 resize 后布局与图标层同帧就跟上。
    pub fn bar_h(&self) -> f32 {
        let (_, vh) = self.view_size();
        theme::bar_h_for(vh)
    }

    /// 任务栏整体几何（高度 + 全部派生尺寸）。布局与图标层必须共用这一份。
    pub fn bar_m(&self) -> theme::BarMetrics {
        theme::BarMetrics::new(self.view_size().1)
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
    let task = match msg {
        Message::Tick => {
            // 启动核心是桌面外壳，必须始终待在 Z 序最底层，不能盖住应用窗口
            sys::keep_at_bottom();
            let (c1, c2) = sys::clock_parts();
            app.clock = c1;
            app.clock_day = c2;
            app.tick_seq = app.tick_seq.wrapping_add(1);

            // 工具箱 export: 在后台线程执行；这里只接收结果，绝不让 UI 等进程。
            let tool_result = match app.tool_list_rx.as_ref() {
                Some(rx) => match rx.try_recv() {
                    Ok(result) => Some(result),
                    Err(std::sync::mpsc::TryRecvError::Empty) => None,
                    Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                        Some(Err("工具列表读取线程意外中断".into()))
                    }
                },
                None => None,
            };
            if let Some(result) = tool_result {
                app.tool_list_rx = None;
                app.tool_list_loading = false;
                match result {
                    Ok(list) => {
                        let n = list.total;
                        app.tool_total = n;
                        app.tool_cat = None;
                        // ★ 去掉「全部」分类：它是所有分类的合集，展开后跟右侧
                        //   工具列里再列一遍 46 个工具没区别，用户明确要求删掉。
                        //   只在确实还有别的分类时才剔，避免极端情况（导出的清单
                        //   里只有「全部」一类）把整个列表清空。
                        let mut groups = list.groups;
                        if groups.len() > 1 {
                            groups.retain(|g| g.name.trim() != "全部");
                        }
                        app.tool_groups = groups;
                        app.tool_list_status = if n == 0 {
                            "未扫描到工具".into()
                        } else {
                            format!("共 {} 个工具", n)
                        };
                        sys::log("INFO", &format!("开始菜单已加载 {} 个工具", n));
                    }
                    Err(e) => {
                        sys::log("WARN", &format!("开始菜单工具列表读取失败：{}", e));
                        app.tool_list_status = if app.tool_groups.is_empty() {
                            e
                        } else {
                            format!("刷新失败，保留上次 {} 个工具", app.tool_total)
                        };
                    }
                }
            }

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
                                app.boot_scroll_t = 0.0;
                            }
                        }
                        BootMsg::CmdStart(idx, j) => {
                            if let Some(row) = app.boot_steps.get_mut(idx) {
                                row.current = j;
                                if let Some(r) = row.results.get_mut(j) {
                                    *r = tools::CmdState::Running;
                                }
                                app.boot_scroll_t = 0.0;
                            }
                        }
                        BootMsg::CmdResult(idx, j, ok) => {
                            if let Some(row) = app.boot_steps.get_mut(idx) {
                                if let Some(r) = row.results.get_mut(j) {
                                    *r = if ok {
                                        tools::CmdState::Ok
                                    } else {
                                        tools::CmdState::Failed
                                    };
                                }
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
            app.rail_hover = None;
            app.rail_anim_idx = None;
            app.rail_anim_p = 0.0;
            if app.start_open {
                app.theme_menu_open = false;
                app.ime_open = false;
                app.vol_popup = false;
                app.net_popup = false;
                app.bat_popup = false;
                app.cal_open = false;
                app.win_menu = None;
            }
            Task::none()
        }
        Message::CloseMenus => {
            app.start_open = false;
            app.rail_hover = None;
            app.rail_anim_idx = None;
            app.rail_anim_p = 0.0;
            app.theme_menu_open = false;
            app.ime_open = false;
            app.vol_popup = false;
            app.net_popup = false;
            app.bat_popup = false;
            app.cal_open = false;
            app.win_menu = None;
            app.bar_menu = None;
            Task::none()
        }
        Message::TrayBattery => {
            // 电池图标左键：开/关详情浮层（电量、剩余时间、是否充电全在这里看）
            app.bat_popup = !app.bat_popup;
            if app.bat_popup {
                app.start_open = false;
                app.theme_menu_open = false;
                app.ime_open = false;
                app.vol_popup = false;
                app.net_popup = false;
                app.cal_open = false;
                app.win_menu = None;
                app.bar_menu = None;
            }
            Task::none()
        }
        Message::TrayClock => {
            // 时钟格左键：开/关日历；每次打开都回到「本月」
            app.cal_open = !app.cal_open;
            if app.cal_open {
                app.cal_ym = None;
                app.start_open = false;
                app.theme_menu_open = false;
                app.ime_open = false;
                app.vol_popup = false;
                app.net_popup = false;
                app.bat_popup = false;
                app.win_menu = None;
                app.bar_menu = None;
                // 打开时刷一次，避免时钟停在上一分钟
                let (c1, c2) = sys::clock_parts();
                app.clock = c1;
                app.clock_day = c2;
            }
            Task::none()
        }
        Message::CalPrev => {
            let (ty, tm, _, _, _, _, _) = sys::now();
            let cur = app.cal_ym.unwrap_or((ty as i32, tm as u32));
            app.cal_ym = Some(crate::calendar::shift_month(cur.0, cur.1, -1));
            Task::none()
        }
        Message::CalNext => {
            let (ty, tm, _, _, _, _, _) = sys::now();
            let cur = app.cal_ym.unwrap_or((ty as i32, tm as u32));
            app.cal_ym = Some(crate::calendar::shift_month(cur.0, cur.1, 1));
            Task::none()
        }
        Message::CalToday => {
            // 点月份标题 → 回到本月（None 即跟随今天）
            app.cal_ym = None;
            Task::none()
        }
        Message::ThemeMenuToggle => {
            app.theme_menu_open = !app.theme_menu_open;
            if app.theme_menu_open {
                app.start_open = false;
                app.ime_open = false;
                app.net_popup = false;
                app.bat_popup = false;
                app.cal_open = false;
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
                app.bat_popup = false;
                app.cal_open = false;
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
                app.bat_popup = false;
                app.cal_open = false;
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
            app.win_menu = None;
            if let Some(w) = app.wins.get(i).cloned() {
                sys::close_window(w.hwnd);
                sys::log("INFO", &format!("关闭程序：{}", w.title));
            }
            Task::none()
        }
        Message::BarMenu => {
            // 任务栏空白处右键：再按一次收起；否则在鼠标处弹出。
            if app.bar_menu.is_some() {
                app.bar_menu = None;
            } else {
                app.start_open = false;
                app.theme_menu_open = false;
                app.ime_open = false;
                app.vol_popup = false;
                app.net_popup = false;
                app.bat_popup = false;
                app.cal_open = false;
                app.win_menu = None;
                // 取不到鼠标位置时退回左下角，保证菜单一定看得见。
                let (vw, vh) = app.view_size();
                app.bar_menu = Some(sys::cursor_logical().unwrap_or((vw / 2.0, vh - 40.0)));
            }
            Task::none()
        }
        Message::BarTaskMgr => {
            app.bar_menu = None;
            // 任务管理器：优先 System32\taskmgr.exe；精简 PE 里没有就明确提示，
            // 不静默失败（点了没反应最难排查）。
            let exe = std::path::Path::new(&sys::sys_dir()).join("taskmgr.exe");
            if !sys::shell_run_as(&exe.display().to_string(), "") {
                app.popup = Some(format!(
                    "无法启动任务管理器：\n{}\n\n当前 PE 可能未内置 taskmgr.exe。",
                    exe.display()
                ));
            }
            Task::none()
        }
        Message::BarCmd => {
            app.bar_menu = None;
            // 命令提示符（管理员）：/k 让窗口执行完保持打开
            let exe = std::path::Path::new(&sys::sys_dir()).join("cmd.exe");
            if !sys::shell_run_as(&exe.display().to_string(), "/k") {
                app.popup = Some(format!("无法启动命令提示符：\n{}", exe.display()));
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
                app.bat_popup = false;
                app.cal_open = false;
            }
            Task::none()
        }
        Message::TrayLang | Message::ImeMenuToggle => {
            // 语言格：只负责展开/收起输入法浮层。
            // ★ 这里原来在「收起」分支调了 sys::ime_cycle()：用户点托盘打开菜单、
            //   再点一下收起，输入法就被悄悄切走了 —— 关面板不该改变输入法。
            // ★ 原来只有没人会发的 ImeMenuToggle 才刷新 ime_items，托盘这条路径
            //   一辈子读不到列表 —— 点开是空的，所以「点托盘切不了」。现在两条
            //   消息合并，打开时统一刷新并冻结快照（绘制与点击共用同一份）。
            app.ime_open = !app.ime_open;
            if app.ime_open {
                sys::ime_refresh();
                app.ime_items = sys::ime_list();
                app.vol_popup = false;
                app.net_popup = false;
                app.bat_popup = false;
                app.cal_open = false;
                app.win_menu = None;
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
        Message::RailHover(i) => {
            if i < tools::start_items().len() && app.rail_hover != Some(i) {
                if app.rail_hover.is_none() {
                    // 从无到有：胶囊从按钮宽度开始展开
                    app.rail_anim_idx = Some(i);
                    app.rail_anim_p = 0.0;
                } else {
                    // 已展开状态直接切到另一个按钮（不重播动画）
                    app.rail_anim_idx = Some(i);
                }
                app.rail_hover = Some(i);
                app.rail_anim_last = Some(std::time::Instant::now());
            }
            Task::none()
        }
        Message::RailLeave(i) => {
            // 只认「当前悬停的那个按钮」的离开事件，避免从 A 移到 B 时把 B 的悬停清掉
            if app.rail_hover == Some(i) {
                app.rail_hover = None;
                app.rail_anim_last = Some(std::time::Instant::now());
            }
            Task::none()
        }
        Message::AnimTick => {
            let now = std::time::Instant::now();
            let last = app.rail_anim_last.unwrap_or(now);
            app.rail_anim_last = Some(now);
            let dt = now.duration_since(last).as_secs_f32().clamp(0.0, 0.05);

            // 启动界面：命令行上下翻行时钟 + 步骤列表平滑纵向跟随
            if app.phase == Phase::Boot {
                app.boot_scroll_t += dt;
                app.boot_spin_t += dt;
                let target = crate::boot::scroll_target(app);
                let k = (dt * 10.0).clamp(0.0, 1.0);
                app.boot_scroll_y += (target - app.boot_scroll_y) * k;
                if (target - app.boot_scroll_y).abs() < 0.5 {
                    app.boot_scroll_y = target;
                }
            }

            // 左列图标悬停胶囊：展开 160ms / 收起 130ms
            let target = if app.rail_hover.is_some() { 1.0 } else { 0.0 };
            let speed = if target > app.rail_anim_p { 1.0 / 0.16 } else { 1.0 / 0.13 };
            if app.rail_anim_p < target {
                app.rail_anim_p = (app.rail_anim_p + dt * speed).min(target);
            } else if app.rail_anim_p > target {
                app.rail_anim_p = (app.rail_anim_p - dt * speed).max(target);
            }
            if target == 0.0 && app.rail_anim_p <= 0.001 {
                app.rail_anim_p = 0.0;
                app.rail_anim_idx = None;
            }

            // 开始菜单整体滑出 220ms / 收回 150ms
            let st_target = if app.start_open { 1.0 } else { 0.0 };
            let st_speed = if st_target > app.start_anim_p { 1.0 / 0.22 } else { 1.0 / 0.15 };
            if app.start_anim_p < st_target {
                app.start_anim_p = (app.start_anim_p + dt * st_speed).min(st_target);
            } else if app.start_anim_p > st_target {
                app.start_anim_p = (app.start_anim_p - dt * st_speed).max(st_target);
            }

            // 右侧二级菜单：滑入 180ms / 滑出 120ms
            let tool_target = if app.tool_cat.is_some() { 1.0 } else { 0.0 };
            let tool_speed = if tool_target > app.tool_anim_p { 1.0 / 0.18 } else { 1.0 / 0.12 };
            if app.tool_anim_p < tool_target {
                app.tool_anim_p = (app.tool_anim_p + dt * tool_speed).min(tool_target);
            } else if app.tool_anim_p > tool_target {
                app.tool_anim_p = (app.tool_anim_p - dt * tool_speed).max(tool_target);
            }
            if tool_target == 0.0 && app.tool_anim_p <= 0.001 {
                app.tool_anim_p = 0.0;
                app.tool_anim_cat = None;
            }

            // Logo 呼吸动画时钟（菜单可见期间持续走）
            if app.start_open || app.start_anim_p > 0.0 {
                app.logo_t += dt;
            }

            // 菜单完全收回后收尾清状态
            if !app.start_open && app.start_anim_p <= 0.001 {
                app.start_anim_p = 0.0;
                app.tool_cat = None;
                app.tool_anim_cat = None;
                app.tool_anim_p = 0.0;
                app.rail_hover = None;
                app.rail_anim_p = 0.0;
                app.rail_anim_idx = None;
                app.logo_t = 0.0;
            }
            Task::none()
        }
        Message::ToolCatHover(i) | Message::ToolCatPick(i) => {
            // 悬停与点击走同一逻辑：在右侧展开该分类。
            // 越界一律忽略，避免列表刷新瞬间的旧索引导致展开错类别。
            if i < app.tool_groups.len() && app.tool_cat != Some(i) {
                app.tool_cat = Some(i);
                // 仅在二级菜单真正处于关闭态（首次打开 / 已完全收起）时才重播展开动画；
                // 已展开或正在展开/收起途中切换分类 → 只换内容，进度保持连续，不重播。
                if app.tool_anim_cat.is_none() || app.tool_anim_p <= 0.001 {
                    app.tool_anim_p = 0.0;
                    app.rail_anim_last = Some(std::time::Instant::now());
                }
                app.tool_anim_cat = Some(i);
            }
            Task::none()
        }
        Message::ToolAreaLeave => {
            // 鼠标离开「分类 + 工具」整块区域才收起；
            // 只在分类/工具两列之间移动不会触发，避免鼠标刚移到工具列就消失。
            // 这里只清 tool_cat：工具列保留到 tool_anim_p 滑出归零再真正卸载。
            app.tool_cat = None;
            app.rail_anim_last = Some(std::time::Instant::now());
            Task::none()
        }
        Message::LaunchTool(cat, i) => {
            // 绘制与点击共用同一份分组快照，避免索指引到别的工具。
            let tool = app
                .tool_groups
                .get(cat)
                .and_then(|g| g.apps.get(i))
                .map(|t| (t.name.clone(), t.path.clone()));
            if let Some((name, path)) = tool {
                app.start_open = false;
                if !sys::run_exe(std::path::Path::new(&path), "") {
                    let msg = format!("启动工具失败：{}\n{}", name, path);
                    app.popup = Some(msg);
                }
            }
            Task::none()
        }
        Message::SetVolume(p) => {
            // 真实设置音量（不再只是「点了没反应」）
            // ★ 无论设备调用成功与否都更新 UI 值：音量条是滑块，拖动过程中
            //   若失败不更新，滑块会一直弹回原位，看着像拖不动。
            let ok = sys::apply_volume(p);
            app.volume_pct = p;
            if ok {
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
                    // 刷新「文件资源管理器」（WinPE 的 Shell 核心）：给它每个窗口投一次 F5，
                    // 让它重新枚举当前目录。以前这里是 relaunch_self + exit —— 那是重启外壳，
                    // 会闪一下、桌面重建、任务栏条目全丢，用户要的只是「刷新」。
                    app.start_open = false;
                    app.theme_menu_open = false;
                    if sys::refresh_explorer() == 0 {
                        app.popup = Some(
                            "没有已打开的文件资源管理器窗口（刷新只作用于已打开的窗口）".into(),
                        );
                    }
                }
                Action::Quit => {
                    std::process::exit(0);
                }
                Action::Shutdown => {
                    app.start_open = false;
                    app.theme_menu_open = false;
                    if !sys::power_off() {
                        app.popup = Some("关机失败：wpeutil / shutdown.exe 都不可用".into());
                    }
                }
                Action::Reboot => {
                    app.start_open = false;
                    app.theme_menu_open = false;
                    if !sys::reboot() {
                        app.popup = Some("重启失败：wpeutil / shutdown.exe 都不可用".into());
                    }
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
    };

    // 任务栏右键菜单与其它浮层互斥：只要别的浮层是打开的，就收起它。
    // 放在末尾统一处理，避免在十几个「打开别的菜单」分支里各写一遍。
    if app.bar_menu.is_some()
        && (app.start_open
            || app.theme_menu_open
            || app.ime_open
            || app.vol_popup
            || app.net_popup
            || app.bat_popup
            || app.cal_open
            || app.win_menu.is_some()
            || app.popup.is_some())
    {
        app.bar_menu = None;
    }
    // 任何一次界面交互都可能把窗口重新激活/抬到前景；立刻压回最底层，
    // 保证应用窗口（包括刚启动的新窗口）不会被启动核心盖住。
    sys::keep_at_bottom();
    task
}

fn refresh_tool_list(app: &mut App) {
    if app.tool_list_loading {
        return; // 上一次导出尚未结束，禁止并发写同一份临时清单
    }
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(tool_list::load());
    });
    app.tool_list_rx = Some(rx);
    app.tool_list_loading = true;
    app.tool_list_status = if app.tool_groups.is_empty() {
        "正在读取工具列表…".into()
    } else {
        format!("正在刷新 {} 个工具…", app.tool_total)
    };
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
fn subscription(app: &App) -> iced::Subscription<Message> {
    // 多分辨率：窗口尺寸变化时重算网格与图标坐标
    let resize = iced::window::resize_events()
        .map(|(_, size)| Message::Resized(size.width as u32, size.height as u32));
    let mut subs = vec![
        iced::time::every(Duration::from_millis(200)).map(|_| Message::Tick),
        resize,
    ];
    // 开始菜单打开期间（滑入/滑出、二级菜单、胶囊、Logo 呼吸）或启动界面
    // （单行命令横向滚动）保持 60fps 动画帧
    if app.phase == Phase::Boot
        || app.start_open
        || app.start_anim_p > 0.0
        || app.tool_anim_p > 0.0
        || app.tool_anim_cat.is_some()
        || app.rail_hover.is_some()
    {
        subs.push(iced::time::every(Duration::from_millis(16)).map(|_| Message::AnimTick));
    }
    iced::Subscription::batch(subs)
}

fn theme(_app: &App) -> Theme {
    Theme::Light
}

fn title(app: &App) -> String {
    if app.debug_window {
        let (w, h) = app.view_size();
        format!("竹影清风PE启动核心 · 调试窗口 {:.0}×{:.0}", w, h)
    } else {
        "竹影清风PE启动核心".to_string()
    }
}

/// 调试接口：从命令行参数取窗口尺寸。
/// 支持 `--size 1366x768`、`--size=1366x768`（`--debug-size` 同义）。
fn debug_size_arg(args: &[String]) -> Option<String> {
    let mut i = 1;
    while i < args.len() {
        let a = &args[i];
        if a == "--size" || a == "--debug-size" {
            return args.get(i + 1).cloned();
        }
        if let Some(v) = a
            .strip_prefix("--size=")
            .or_else(|| a.strip_prefix("--debug-size="))
        {
            return Some(v.to_string());
        }
        i += 1;
    }
    None
}

/// 解析 `宽x高`（逻辑像素，x/X 均可）。范围限制在 320×240 ~ 7680×4320。
fn parse_window_size(raw: &str) -> Option<(f32, f32)> {
    let s = raw.trim();
    let sep = s.find(|c| c == 'x' || c == 'X')?;
    let w: u32 = s[..sep].trim().parse().ok()?;
    let h: u32 = s[sep + 1..].trim().parse().ok()?;
    if (320..=7680).contains(&w) && (240..=4320).contains(&h) {
        Some((w as f32, h as f32))
    } else {
        None
    }
}

/// 读取调试窗口尺寸：优先命令行 `--size`，其次环境变量 `ZYW_DEBUG_SIZE`。
fn debug_window_size() -> Option<(f32, f32)> {
    let args: Vec<String> = std::env::args().collect();
    let raw = debug_size_arg(&args).or_else(|| std::env::var("ZYW_DEBUG_SIZE").ok())?;
    match parse_window_size(&raw) {
        Some(size) => Some(size),
        None => {
            sys::log(
                "WARN",
                &format!("忽略无效的调试窗口尺寸：{}（用法：--size 1366x768）", raw),
            );
            None
        }
    }
}

/* ============================ 入口 ============================ */
fn main() -> iced::Result {
    // DPI 感知要在建窗口之前打开，否则 GetSystemMetrics 拿到的是被虚拟化的尺寸
    sys::enable_dpi_awareness();
    let debug_size = debug_window_size();
    if debug_size.is_some() {
        let (w, h) = debug_size.unwrap();
        sys::log(
            "INFO",
            &format!(
                "ZYWBoot 启动：调试窗口 {}×{}（逻辑像素，可拖动窗口边缘实时缩放）",
                w, h
            ),
        );
    } else {
        sys::log("INFO", "ZYWBoot 启动：内嵌字体已注册，窗口=无边框全屏");
    }

    // 逻辑屏幕尺寸（iced 的窗口尺寸都是逻辑像素，所以物理像素要除以 DPI 缩放）
    let (screen_lw, screen_lh) = {
        let d = sys::dpi().max(96) as f32;
        let scale = (d / 96.0).clamp(1.0, 3.0);
        let (sw, sh) = sys::screen_size().unwrap_or((1920, 1080));
        ((sw as f32 / scale).max(theme::MIN_VIEW_W), (sh as f32 / scale).max(theme::MIN_VIEW_H))
    };

    // ---- 常规模式：无边框全屏铺满主屏工作区，位置锁 (0,0) ----
    // 调试模式（--size / ZYW_DEBUG_SIZE）：按指定客户区尺寸开一个带标题栏、
    // 可拖动边缘缩放的窗口，方便直接观察不同分辨率下的布局表现。
    let (init_w, init_h, init_x, init_y) = match debug_size {
        Some((w, h)) => (
            w,
            h,
            ((screen_lw - w) * 0.5).max(0.0),
            ((screen_lh - h) * 0.5).max(0.0),
        ),
        None => (screen_lw, screen_lh, 0.0, 0.0),
    };
    let debug_mode = debug_size.is_some();

    iced::application(title, update, ui::view)
        // 内嵌 Noto Sans SC 字体字节（关键：不加载系统字体，PE 里必然没有中文字形 → 方块）
        .font(fonts::NOTO_REGULAR)
        // 内嵌真 Bold 面：cosmic-text 不做合成加粗，缺 Bold 面时标题全变方块
        .font(fonts::NOTO_BOLD)
        .default_font(fonts::regular())
        .theme(theme)
        .subscription(subscription)
        .window(iced::window::Settings {
            size: iced::Size::new(init_w, init_h),
            position: iced::window::Position::Specific(iced::Point { x: init_x, y: init_y }),
            // 启动核心的置底由 sys::keep_at_bottom() 持续维持：
            // 压在所有应用窗口之下、系统桌面之上（不能用 winit 的 AlwaysOnBottom，
            // 那会落到 Progman/WorkerW 下面，在普通 Windows 下整窗不可见）。
            // 常规无边框；调试窗口带标题栏，方便看到当前尺寸并拖动边缘缩放
            decorations: debug_mode,
            // 自绘桌面不允许改变大小；调试模式允许拖动缩放观察实时布局
            resizable: debug_mode,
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
            let mut app = App::default();
            app.debug_window = debug_mode;
            (app, probe.map(|(w, h)| Message::Resized(w, h)))
        })
}

#[cfg(test)]
mod debug_size_tests {
    use super::*;

    #[test]
    fn ui_scale_shrinks_on_small_windows_and_keeps_design_on_normal_screens() {
        let mut app = App::default();
        app.scale = fit_scale(640.0, 480.0);
        assert!(app.px(100.0) < 100.0, "低分辨率应缩小桌面浮层/弹窗");
        assert!(app.menu_m().s < 1.0, "低分辨率开始菜单应同步收紧");
        assert_eq!(theme::bar_h_for(480.0), 44.0, "低分辨率任务栏也要保持正常高度");

        // 1706×1066 逻辑尺寸（2560×1600@150%）与 4K 逻辑高分屏都不能放大标准界面，
        // 否则会重演“开始菜单被撑大、样式走形”的问题。
        for (w, h) in [(1706.0, 1066.0), (3840.0, 2160.0)] {
            app.scale = fit_scale(w, h);
            assert_eq!(app.px(100.0), 100.0, "{w}x{h} 普通/高分屏保持 1.0 设计尺寸");
            assert_eq!(app.menu_m().s, 1.0, "{w}x{h} 开始菜单保持原设计尺寸");
        }
    }

    #[test]
    fn parses_debug_size_arg_and_value() {
        let a1 = vec!["ZYWBoot.exe".to_string(), "--size".to_string(), "1366x768".to_string()];
        assert_eq!(debug_size_arg(&a1).as_deref(), Some("1366x768"));
        let a2 = vec!["ZYWBoot.exe".to_string(), "--size=1024X768".to_string()];
        assert_eq!(debug_size_arg(&a2).as_deref(), Some("1024X768"));
        assert_eq!(parse_window_size("800x600"), Some((800.0, 600.0)));
        assert_eq!(parse_window_size("1366*768"), None);
        assert_eq!(parse_window_size("0x768"), None);
        assert_eq!(parse_window_size("bad"), None);
    }
}
