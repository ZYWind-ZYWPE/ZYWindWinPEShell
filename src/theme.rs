// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  theme.rs - 配色与主题
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  两套颜色，职责严格分开：
 *
 *  ① 固定配色（下面 C_* 常量）—— 桌面乳白、任务栏浅灰、文字灰阶。
 *     任何主题下都不变。
 *
 *  ② 主题强调色（ACCENTS）—— 「切换主题」只改这一个值，
 *     影响范围**只有**开始菜单按钮（田）和所有图标，别的一概不动。
 *
 *  9 种颜色取自 图标.html 里已画好的那套色板，保证和设计稿一致。
 ******************************************************************************/

use iced::Color;

/* ============================ 固定配色 ============================ */
/* 桌面：乳白色 */
pub const C_DESK: Color = Color::from_rgb(0.984, 0.976, 0.965); // #FBF9F6
/* 任务栏：比桌面乳白稍深一点的浅灰 */
pub const C_BAR: Color = Color::from_rgb(0.937, 0.929, 0.914); // #EFEDE9
pub const C_BAR_LINE: Color = Color::from_rgb(0.886, 0.878, 0.863); // #E2E0DC
/* 文字灰阶 */
pub const C_TEXT: Color = Color::from_rgb(0.169, 0.165, 0.157); // #2B2A28
pub const C_SUB: Color = Color::from_rgb(0.420, 0.408, 0.392); // #6B6864
pub const C_FAINT: Color = Color::from_rgb(0.627, 0.612, 0.588); // #A09C96
/* 交互 */
pub const C_HOVER: Color = Color::from_rgb(0.894, 0.886, 0.871); // #E4E2DE
pub const C_SEL: Color = Color::from_rgb(0.855, 0.847, 0.831); // #DAD8D4
/* 音量条未点亮的档位 */
pub const C_TRACK: Color = Color::from_rgb(0.855, 0.847, 0.831);
/* 输入法列表选中项的文字色（深蓝，在浅底上对比度足够） */
pub const C_ACCENT_TXT: Color = Color::from_rgb(0.157, 0.400, 0.863);
/* 菜单卡片 */
pub const C_MENU: Color = Color::from_rgb(1.0, 1.0, 1.0); // #FFFFFF
pub const C_MENU_LINE: Color = Color::from_rgb(0.906, 0.898, 0.882); // #E7E5E1
pub const C_SHADOW: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.14);
/* 加载界面 */
pub const C_BOOT_BG: Color = Color::from_rgb(0.043, 0.043, 0.047); // #0B0B0C
pub const C_BOOT_TRACK: Color = Color::from_rgb(0.157, 0.161, 0.169); // #28292B
pub const C_BOOT_TEXT: Color = Color::from_rgb(0.925, 0.929, 0.937); // #ECEDEF
pub const C_BOOT_DIM: Color = Color::from_rgb(0.541, 0.553, 0.573); // #8A8D92
pub const C_BOOT_FAIL: Color = Color::from_rgb(0.878, 0.271, 0.271); // #E04545
pub const C_BOOT_OK: Color = Color::from_rgb(0.298, 0.780, 0.451);   // #4CC873 完成/勾

/* ============================ 主题强调色 ============================ */
pub struct Accent {
    pub name: &'static str,
    pub color: Color,
    pub soft: Color, // 悬停 / 淡底
    pub deep: Color, // 按下 / 深色
}

/// 与 图标.html 的色板一一对应（竹青放在第一个，作为默认）
pub const ACCENTS: &[Accent] = &[
    Accent { name: "竹青", color: Color::from_rgb(0.180, 0.620, 0.420), soft: Color::from_rgb(0.878, 0.949, 0.910), deep: Color::from_rgb(0.114, 0.455, 0.310) },
    Accent { name: "蓝",   color: Color::from_rgb(0.000, 0.471, 0.831), soft: Color::from_rgb(0.878, 0.933, 0.984), deep: Color::from_rgb(0.000, 0.337, 0.596) },
    Accent { name: "绿",   color: Color::from_rgb(0.063, 0.725, 0.506), soft: Color::from_rgb(0.878, 0.976, 0.945), deep: Color::from_rgb(0.043, 0.514, 0.357) },
    Accent { name: "黄",   color: Color::from_rgb(0.918, 0.702, 0.031), soft: Color::from_rgb(0.996, 0.965, 0.855), deep: Color::from_rgb(0.663, 0.502, 0.020) },
    Accent { name: "红",   color: Color::from_rgb(0.937, 0.267, 0.267), soft: Color::from_rgb(0.992, 0.902, 0.902), deep: Color::from_rgb(0.678, 0.180, 0.180) },
    Accent { name: "紫",   color: Color::from_rgb(0.545, 0.361, 0.965), soft: Color::from_rgb(0.937, 0.918, 0.996), deep: Color::from_rgb(0.376, 0.243, 0.706) },
    Accent { name: "橙",   color: Color::from_rgb(0.976, 0.451, 0.086), soft: Color::from_rgb(0.996, 0.925, 0.867), deep: Color::from_rgb(0.706, 0.318, 0.043) },
    Accent { name: "青",   color: Color::from_rgb(0.024, 0.714, 0.831), soft: Color::from_rgb(0.867, 0.973, 0.984), deep: Color::from_rgb(0.016, 0.510, 0.596) },
    Accent { name: "粉",   color: Color::from_rgb(0.925, 0.282, 0.600), soft: Color::from_rgb(0.992, 0.898, 0.945), deep: Color::from_rgb(0.671, 0.196, 0.431) },
    Accent { name: "灰",   color: Color::from_rgb(0.420, 0.447, 0.502), soft: Color::from_rgb(0.925, 0.929, 0.937), deep: Color::from_rgb(0.290, 0.310, 0.353) },
];

pub fn accent(i: usize) -> &'static Accent {
    &ACCENTS[i % ACCENTS.len()]
}

/* ============================ 尺寸 ============================ */
/* 桌面图标：网格自动填充（列优先，先往下填满一列再换列）。
 * 格数不写死，由可用空间反算，见 layout::desk_grid()。
 * 只有「一格多大、间距多少」是常量，格数是算出来的 —— 这样任意分辨率都能排下。 */
pub const DESK_ICON: f32 = 40.0;      // 桌面图标边长
pub const DESK_ITEM_W: f32 = 100.0;   // 桌面图标格宽
pub const DESK_ITEM_H: f32 = 68.0;    // 桌面图标格高
pub const DESK_SPACING: f32 = 10.0;   // 图标格间距（横竖共用）
pub const DESK_PAD_X: f32 = 20.0;     // 桌面左边距
pub const DESK_PAD_Y: f32 = 16.0;     // 桌面上边距（纵向实际由 grid.v_gap 均匀分配）

/* 任务栏：高度与格宽都是逻辑像素，iced 会按 DPI 折算，这里不再乘 scale */
pub const BAR_H: f32 = 40.0;          // 任务栏高度
pub const START_W: f32 = 40.0;       // 开始按钮宽（= 任务栏高）
pub const START_ICON: f32 = 22.0;     // 开始按钮图标边长
pub const TRAY_ICON: f32 = 18.0;      // 托盘图标边长
pub const BAR_PAD_X: f32 = 6.0;       // 任务栏左右内边距
pub const BAR_GAP: f32 = 2.0;         // 托盘各项间距

/* 托盘各格宽度：布局与图标坐标反推共用同一批常量。
 * 一格装不下就会把整排挤歪，导致图标与文字重叠（踩过：电池格 38 装不下 "80%"）。 */
pub const TRAY_W_ICON: f32 = 34.0;    // 音量 / 网络 / 电池图标格
pub const TRAY_W_LANG: f32 = 40.0;    // 语言格（"中文"）
pub const TRAY_W_TIME: f32 = 58.0;    // 时间格（"20:49"）
pub const TRAY_W_BATTXT: f32 = 44.0;  // 电池百分比格（"100%"）

/* 任务栏「运行中程序」按钮：EnumWindows 枚举到的可见窗口，每个一个按钮。
 * 这三个常量被 build_taskbar（布局）与 build_shell_icons（图标坐标）共用，
 * 改一处必须同步另一处，否则图标与文字会错位。 */
pub const TASK_BTN_W: f32 = 34.0;       // 单个程序按钮总宽（纯图标，无标题文字）
pub const TASK_BTN_ICON: f32 = 18.0;    // 按钮内图标边长
pub const TASK_BTN_GAP: f32 = 4.0;      // 按钮之间间距

/* 托盘浮层（音量 / 输入法）：贴任务栏上方的卡片。位置用「距左边距」锚定，
 * 因为任务栏左侧是开始按钮、右侧是托盘，浮层分别开在两端不重叠。 */
pub const VOL_POPUP_W: f32 = 172.0;      // 音量浮层宽（贴音量图标正上方）
pub const IME_POPUP_W: f32 = 168.0;      // 输入法浮层宽（贴语言格正上方）
pub const NET_POPUP_W: f32 = 280.0;      // 网络浮层宽（自研 WiFi 中心，贴网络图标正上方）
pub const WIN_MENU_W: f32 = 176.0;       // 运行程序右键菜单宽（贴程序图标正上方）

pub const MENU_W: f32 = 300.0;        // 开始菜单宽
pub const MENU_HEAD_H: f32 = 52.0;    // 开始菜单头部高
pub const MENU_ROW_H: f32 = 38.0;     // 开始菜单行高
pub const MENU_ICON: f32 = 20.0;      // 开始菜单图标边长
pub const MENU_OVERLAY_PAD: f32 = 8.0;// 浮层左边距
pub const THEME_MENU_W: f32 = 210.0;  // 主题菜单宽
pub const THEME_ROW_H: f32 = 34.0;    // 主题行高
pub const THEME_SWATCH: f32 = 15.0;

/* 桌面右上角：合并后的常驻面板（硬件属性 + 快速换肤 + 署名）。
 * 纯桌面排版 —— **没有任何背景 / 边框 / 卡片**，只有「大图标 + 大号加粗标题」
 * 与缩进的明细行，直接浮在桌面上。
 * 布局全用固定常量，让图标层(canvas)与 iced 文本层严格对齐（任意分辨率都对齐）。 */
pub const PANEL_W: f32 = 384.0;        // 整列宽（文本换行上限，也是组的右边界）
pub const PANEL_CORNER: f32 = 20.0;    // 距桌面右上角的内边距
pub const PANEL_ICON: f32 = 22.0;      // 标题前的大图标边长
pub const PANEL_ICON_GAP: f32 = 10.0;  // 图标与标题文字的水平间距（= 明细缩进基准）
pub const PANEL_HEAD_SZ: f32 = 15.0;   // 标题字号（加粗）
pub const PANEL_SUB_SZ: f32 = 12.0;    // 明细字号（缩进行）
pub const PANEL_HEAD_H: f32 = 28.0;    // 标题行高
pub const PANEL_SUB_H: f32 = 21.0;     // 明细行高
pub const PANEL_GROUP_GAP: f32 = 12.0; // 组与组之间的额外留白（纯排版靠留白分组，不画线）
pub const PANEL_SWATCH: f32 = 17.0;    // 主题色块边长

/* 加载界面：全部是固定几何，**文本层(iced) 与 图标层(canvas) 共用同一批常量**，
 * 由 ui.rs 的 BootGeom::new() 算一次，两层据此各自绘制 → 天然严格对齐。
 * 块高一律固定，这样每行 / 每个命令框的绝对坐标都能精确推算（见 BootGeom）。
 * 只改这里，两层自动同步；内容整体在窗口中水平 + 垂直居中。 */
/* 加载界面（用户定稿）：上标题 → 固定大小预览框（加载过程滚动显示，只变色无对勾）
 * → 最下面进度条。每条命令执行完延时 1 秒（tools::exec_step）。 */
pub const BOOT_BOX_W: f32 = 640.0;        // 预览框宽（固定大小）
pub const BOOT_BOX_H: f32 = 340.0;        // 预览框高（固定大小，装不下的滚动显示）
pub const BOOT_BOX_PAD: f32 = 14.0;       // 预览框内边距
pub const BOOT_LINE_H: f32 = 26.0;        // 预览框内每行高
pub const BOOT_CMD_INDENT: f32 = 28.0;    // 命令行相对步骤标题的缩进
pub const BOOT_TITLE_H: f32 = 40.0;       // 标题行高
pub const BOOT_GAP_TITLE: f32 = 16.0;     // 标题 → 预览框
pub const BOOT_GAP_BAR: f32 = 16.0;       // 预览框 → 进度条
pub const BOOT_GAP_PCT: f32 = 8.0;        // 进度条 → 百分比
pub const BOOT_PCT_H: f32 = 18.0;         // 百分比行高
pub const BOOT_GAP_FAIL: f32 = 12.0;      // 百分比 → 失败列表
pub const BOOT_FAIL_ROW_H: f32 = 18.0;    // 每条失败信息行高
pub const BOOT_GAP_SIG: f32 = 14.0;       // 失败列表 / 百分比 → 署名
pub const BOOT_SIG_H: f32 = 20.0;         // 署名行高
pub const BOOT_BAR_W: f32 = 420.0;        // 加载进度条宽
pub const BOOT_BAR_H: f32 = 6.0;          // 加载进度条高
pub const BOOT_CMD_EM: f32 = 44.0;        // 命令行文本可用宽度（em，超出按首…尾裁剪）
pub const BOOT_CMD_DELAY_MS: u64 = 1000;  // 每条命令执行完后的延时（用户要求 1 秒）

/* ============================ 兜底窗口尺寸 ============================ */
/* 只在拿不到真实客户区尺寸时用（比如 build_shell_icons 早于首个 resize 事件）。
 * 真实尺寸一律来自 sys::client_size(hwnd)，由 main.rs 存进 App.view_size。 */
pub const FALLBACK_W: f32 = 1280.0;
pub const FALLBACK_H: f32 = 800.0;
/* 客户区最小尺寸：低于这个值网格就没意义了，钳住避免算出 0 行 0 列 */
pub const MIN_VIEW_W: f32 = 640.0;
pub const MIN_VIEW_H: f32 = 480.0;
