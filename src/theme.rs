// SPDX-License-Identifier: Apache-2.0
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

/// 向白色混合 t（0..1），得到更浅更有活力的同色系颜色（开始菜单浅色主题用）。
pub fn mix_white(c: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color {
        r: c.r + (1.0 - c.r) * t,
        g: c.g + (1.0 - c.g) * t,
        b: c.b + (1.0 - c.b) * t,
        a: c.a,
    }
}

/* ============================ 尺寸 ============================ */
/* 桌面图标：网格的节距/名称位置 1:1 复刻 Windows 桌面（逻辑像素，DPI 由系统/iced 折算）。
 * 以下数值来自 2560×1600@150% 实机测量 Windows 桌面 SysListView32：
 *   单项宽 114 physical = 76 logical；垂直节距 148 physical = 98.67 logical；
 *   首项左上角 y=5 physical = 3.33 logical；文字顶距 77 physical = 51.33 logical；
 *   名称默认 9pt = 12 logical，单行高 26 physical，长名在 76 logical 内折成两行。
 * 图标：Windows 48 logical 图标画布自带内边距，而本项目的矢量描边图标会画满整个方框，
 * 同尺寸会显得偏大；这里按用户反馈收紧到 40 logical，并用 ICON_TOP/GAP 把它居中在
 * Windows 原来的图标矩形中心，名称起点仍停在 51.33 logical。
 * 名称：按反馈定在 11.5 logical，行高 18；最多两行、每行约 6 个汉字，逐行独立居中。 */
pub const DESK_ICON: f32 = 40.0;          // 矢量图标实际绘制边长（略小于 Windows 48 画布）
pub const DESK_ITEM_W: f32 = 76.0;        // 单格宽 / 水平节距（114 physical @150%）
pub const DESK_ITEM_H: f32 = 296.0 / 3.0; // 单格高 / 垂直节距 98.67（148 physical @150%）
pub const DESK_FONT: f32 = 11.5;          // 名称字号
pub const DESK_LINE_H: f32 = 18.0;        // 名称行高
pub const DESK_LABEL_H: f32 = 36.0;       // 名称占位（最多两行，超出裁掉）
pub const DESK_LABEL_CHARS: usize = 6;    // 每行最多字符数（10px 字号在 76 格宽内留两边余量）
pub const DESK_LABEL_GAP: f32 = 6.0;      // 图标下沿到名称顶部的间隙（补足缩短的图标，名称仍从 51.33 开始）
pub const DESK_ICON_TOP: f32 = 16.0 / 3.0;// 格顶到图标顶（让 40 图标中心仍在 25.33 logical）
/* 桌面四周安全边距：选中/悬停灰框画满整个格子，若首列/首行贴边（pad=0）圆角会被屏幕边缘裁掉。
 * 8 logical（@150% = 12 physical）保证灰框完整落在屏内，并且与屏幕边缘还留出可见间隙。 */
pub const DESK_PAD_X: f32 = 8.0;          // 桌面左右安全边距
pub const DESK_PAD_Y: f32 = 8.0;          // 桌面上下安全边距（底部另由任务栏让出空间）
pub const DESK_MIN_ROW_STEP: f32 = 94.0;  // 纵向紧凑下限（内容高 87.33 + 呼吸间隙），差一点放不下时允许略压缩，避免过早换列

/* 任务栏：高度与格宽都是逻辑像素，iced 会按 DPI 折算，这里不再乘 scale。
 * 高度不是固定值 —— 见下方 bar_h_for()：按**逻辑屏高**实时算。
 * 480–1440 逻辑高统一保持正常的 44px，不再在低分辨率下缩成 30px；
 * 超过 1440 后随屏高平滑加到 52px（4K@100%，2160 逻辑高）。 */
pub const BAR_H: f32 = 44.0;          // 任务栏基准高（低/中分辨率不再缩小）
pub const BAR_H_REF: f32 = 1440.0;    // 开始向上增长的屏高基准
pub const BAR_H_GAIN: f32 = 8.0;      // 屏高超出基准 720px 时最多加多少
pub const BAR_H_MAX: f32 = 52.0;      // 上限
/* 「设计基准高」：托盘各格宽、图标边长、字号都是按 40px 栏高画的。
 * BarMetrics 的 k 用 h / BAR_DESIGN_H，栏变高/变矮时内容等比跟随。 */
pub const BAR_DESIGN_H: f32 = 40.0;
#[allow(dead_code)] // 仅作为「田」占格比例的设计基准（实际尺寸由 BarMetrics 派生）
pub const START_W: f32 = 40.0;       // 开始按钮宽（= 任务栏基准高）
#[allow(dead_code)]
pub const START_ICON: f32 = 22.0;     // 开始按钮图标边长（= 0.55 × START_W）
pub const TRAY_ICON: f32 = 18.0;      // 托盘图标边长
pub const BAR_PAD_X: f32 = 6.0;       // 任务栏左右内边距
pub const BAR_GAP: f32 = 2.0;         // 托盘各项间距

/* 托盘各格宽度：布局与图标坐标反推共用同一批常量。
 * 一格装不下就会把整排挤歪，导致图标与文字重叠（踩过：电池格 38 装不下 "80%"）。 */
pub const TRAY_W_ICON: f32 = 34.0;    // 音量 / 网络 / 电池图标格
pub const TRAY_W_LANG: f32 = 40.0;    // 语言格（"中文"）
/* 时间格：从 58 加宽到 96 —— 现在要装两行（"下午 10:16" / "2026/12/7"），
 * 58 只够一行 "20:49"，装两行会截断成 "下午 10…"。 */
pub const TRAY_W_TIME: f32 = 96.0;

/* 任务栏「运行中程序」按钮：EnumWindows 枚举到的可见窗口，每个一个按钮。
 * 这三个常量被 build_taskbar（布局）与 build_shell_icons（图标坐标）共用，
 * 改一处必须同步另一处，否则图标与文字会错位。 */
pub const TASK_BTN_W: f32 = 34.0;       // 单个程序按钮总宽（纯图标，无标题文字）
pub const TASK_BTN_ICON: f32 = 18.0;    // 按钮内图标边长
pub const TASK_BTN_GAP: f32 = 4.0;      // 按钮之间间距

/* ----------------------- 任务栏动态尺寸（分辨率自适应） -----------------------
 * 任务栏里所有尺寸都由「高度」派生，改高度一处，宽度 / 图标 / 字号自动跟着走。
 * 这样高分屏（4K@100%，逻辑高 2160）不会出现「栏细、字小、图标挤在一起」的别扭感，
 * 也不会在低分辨率下算得过大 —— 上下限见 BAR_H/BAR_H_MAX。 */
pub fn bar_h_for(view_h: f32) -> f32 {
    // 低/中分辨率（640×480 到 2560×1440@100%）都保持 44px 正常高度，
    // 绝不按比例缩到 30px 那种「小细条」；更高屏（4K@100%）再平滑增高到 52px。
    let extra = if view_h > BAR_H_REF {
        ((view_h - BAR_H_REF) / 720.0).clamp(0.0, 1.0) * BAR_H_GAIN
    } else {
        0.0
    };
    // 半像素对齐，避免 1px 描边发虚
    ((BAR_H + extra).min(BAR_H_MAX) * 2.0).round() / 2.0
}

/// 任务栏几何：以 40px 为基准的等比放大。
/// 布局（build_taskbar）与图标层（build_shell_icons）**必须**都从这里取数，
/// 否则栏变高后图标和点击区就会错位（这两处历史上就是靠同源常量对齐的）。
#[derive(Debug, Clone, Copy)]
pub struct BarMetrics {
    pub h: f32,
    pub k: f32, // = h / BAR_DESIGN_H
}

impl BarMetrics {
    pub fn new(view_h: f32) -> Self {
        let h = bar_h_for(view_h);
        Self { h, k: h / BAR_DESIGN_H }
    }
    pub fn start_w(&self) -> f32 { self.h }
    pub fn start_icon(&self) -> f32 { START_ICON * self.k }
    pub fn tray_icon(&self) -> f32 { TRAY_ICON * self.k }
    pub fn pad_x(&self) -> f32 { BAR_PAD_X * self.k }
    pub fn gap(&self) -> f32 { BAR_GAP * self.k }
    pub fn w_icon(&self) -> f32 { TRAY_W_ICON * self.k }
    pub fn w_lang(&self) -> f32 { TRAY_W_LANG * self.k }
    pub fn w_time(&self) -> f32 { TRAY_W_TIME * self.k }
    pub fn task_btn_w(&self) -> f32 { TASK_BTN_W * self.k }
    pub fn task_btn_icon(&self) -> f32 { TASK_BTN_ICON * self.k }
    pub fn task_btn_gap(&self) -> f32 { TASK_BTN_GAP * self.k }
    /// 托盘文字字号（基准 12px），半像素对齐
    pub fn font(&self) -> f32 { (12.0 * self.k * 2.0).round() / 2.0 }
}

/* 托盘浮层（音量 / 输入法）：贴任务栏上方的卡片。位置用「距左边距」锚定，
 * 因为任务栏左侧是开始按钮、右侧是托盘，浮层分别开在两端不重叠。 */
pub const VOL_POPUP_W: f32 = 214.0;      // 音量浮层宽（连贯音量条需要横向空间）
pub const IME_POPUP_W: f32 = 168.0;      // 输入法浮层宽（贴语言格正上方）
pub const NET_POPUP_W: f32 = 280.0;      // 网络浮层宽（自研 WiFi 中心，贴网络图标正上方）
pub const WIN_MENU_W: f32 = 176.0;       // 运行程序右键菜单宽（贴程序图标正上方）
pub const BAR_MENU_W: f32 = 208.0;       // 任务栏右键菜单宽（贴鼠标位置弹出）
pub const BATT_POPUP_W: f32 = 236.0;     // 电池详情浮层宽（贴电池图标正上方）
/* 日历浮层：7 列 × 42px + 左右内边距 12×2 + 边框 ≈ 320 */
pub const CAL_POPUP_W: f32 = 324.0;
pub const CAL_CELL_W: f32 = 42.0;        // 日期格宽（7 列正好 294）
pub const CAL_CELL_H: f32 = 38.0;        // 日期格高（日期 + 下面一行农历）

/* 开始菜单（纯白线条风）：顶部 Logo 栏 + 左侧图标轨道 + 两列等宽列表。
 * 交互亮点：悬停左列图标时，按钮本身横向伸展成白色胶囊，显示图标 + 完整名称。
 * 所有间距先以 1.0 设计基准定义，再经下方 MenuMetrics 按分辨率缩放。 */
/* 以下是 1.0 缩放下的设计基准尺寸；实际布局全部经 MenuMetrics 乘分辨率系数，
 * 不再直接拿这些常量排版（静态审计：开始菜单层不允许残留固定像素布局）。 */
pub const MENU_HERO_H: f32 = 50.0;    // 顶部英雄栏高（Logo + 字标）
pub const MENU_RAIL_W: f32 = 64.0;    // 左列（图标轨道）宽
pub const MENU_RAIL_PAD: f32 = 10.0;  // 轨道内边距（按钮宽 = RAIL_W - 2*PAD）
pub const MENU_RAIL_TOP_GAP: f32 = 8.0; // 轨道首枚图标距顶距离
pub const MENU_RAIL_ROW_H: f32 = 44.0;// 左列每个图标按钮高（= 分类行高，悬停胶囊同高）
pub const MENU_RAIL_PILL_W: f32 = 148.0; // 悬停伸展后的胶囊宽
pub const MENU_CAT_W: f32 = 268.0;    // 分类列设计宽（上限）
pub const MENU_TOOLS_W: f32 = 268.0;  // 工具列设计宽（上限）
#[allow(dead_code)] // 三列总宽的参考值，实际宽度按屏幕与缩放动态计算
pub const MENU_W: f32 = MENU_RAIL_W + MENU_CAT_W + MENU_TOOLS_W + 1.0;
pub const MENU_COL_PAD: f32 = 8.0;    // 列左右内边距
pub const MENU_LIST_PAD_Y: f32 = 8.0; // 列表上下内边距
pub const MENU_ROW_PAD: f32 = 14.0;   // 行内左右边距
pub const MENU_ROW_GAP: f32 = 0.0;    // 行与行之间的间距（连续列表）
pub const MENU_CAT_ROW_H: f32 = 44.0; // 分类行高
pub const MENU_TOOL_ROW_H: f32 = 44.0;// 工具行高（与分类行一致）
pub const MENU_ICON: f32 = 24.0;      // 左列图标边长
pub const MENU_CAT_ICON: f32 = 24.0;  // 分类行前的图标边长
pub const MENU_CAT_ICON_GAP: f32 = 12.0; // 分类图标与名称的间距
pub const MENU_TOOL_ICON: f32 = 28.0; // 工具行图标边长
pub const MENU_TOOLS_HEAD_H: f32 = 40.0; // 工具列小标题高
pub const MENU_SHADOW: f32 = 0.0;     // 菜单卡片外圈柔和投影的宽度（canvas 布局坐标要扣掉它）
pub const MENU_OVERLAY_PAD: f32 = 8.0;// 浮层左边距
/* 列表行交互色：白底上的中性浅灰 */
pub const C_ROW_HOVER: Color = Color::from_rgb(0.953, 0.949, 0.941); // #F3F2F0
pub const C_ROW_PRESS: Color = Color::from_rgb(0.910, 0.902, 0.886); // #E8E6E2
pub const THEME_MENU_W: f32 = 240.0;  // 主题菜单设计宽
pub const THEME_ROW_H: f32 = 40.0;    // 主题行设计高

/// 开始菜单几何：所有尺寸都由分辨率缩放系数 s 统一派生，布局层 / 图标层 / 悬停胶囊
/// 必须共用同一个实例，保证画与点严格同源。
#[derive(Debug, Clone, Copy)]
pub struct MenuMetrics {
    pub s: f32,
    pub hero_h: f32,
    pub rail_w: f32,
    pub rail_pad: f32,
    pub rail_top_gap: f32,
    pub rail_row_h: f32,
    pub rail_pill_w: f32,
    pub cat_w: f32,
    pub col_pad: f32,
    pub list_pad_y: f32,
    pub row_pad: f32,
    pub row_gap: f32,
    pub cat_row_h: f32,
    pub tool_row_h: f32,
    pub icon: f32,
    pub cat_icon: f32,
    pub cat_icon_gap: f32,
    pub tool_icon: f32,
    pub overlay_pad: f32,
    pub theme_w: f32,
    pub theme_row_h: f32,
}

impl MenuMetrics {
    /// s 取自动缩放系数，只在低分辨率下缩小并夹在 [0.78, 1.0]：
    /// 普通/高分屏保持原设计尺寸不变（不再放大把菜单撑变形），小窗口等比收紧。
    pub fn new(raw_scale: f32) -> Self {
        let s = raw_scale.clamp(0.78, 1.0);
        let p = |v: f32| v * s;
        Self {
            s,
            hero_h: p(MENU_HERO_H),
            rail_w: p(MENU_RAIL_W),
            rail_pad: p(MENU_RAIL_PAD),
            rail_top_gap: p(MENU_RAIL_TOP_GAP),
            rail_row_h: p(MENU_RAIL_ROW_H),
            rail_pill_w: p(MENU_RAIL_PILL_W),
            cat_w: p(MENU_CAT_W),
            col_pad: p(MENU_COL_PAD),
            list_pad_y: p(MENU_LIST_PAD_Y),
            row_pad: p(MENU_ROW_PAD),
            row_gap: p(MENU_ROW_GAP),
            cat_row_h: p(MENU_CAT_ROW_H),
            tool_row_h: p(MENU_TOOL_ROW_H),
            icon: p(MENU_ICON),
            cat_icon: p(MENU_CAT_ICON),
            cat_icon_gap: p(MENU_CAT_ICON_GAP),
            tool_icon: p(MENU_TOOL_ICON),
            overlay_pad: p(MENU_OVERLAY_PAD),
            theme_w: p(THEME_MENU_W),
            theme_row_h: p(THEME_ROW_H),
        }
    }
    /// 分类列与工具列共用的列宽：两列等宽，窄屏时一起收缩。
    pub fn col_w(&self, view_w: f32) -> f32 {
        let avail = view_w - self.overlay_pad - 32.0 * self.s - self.rail_w;
        (avail * 0.5).clamp(self.cat_w * 0.80, self.cat_w)
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn taskbar_height_keeps_normal_floor_and_grows_for_4k() {
        // 低分辨率不再缩成 30px；所有常见分辨率保持 44px 正常高度
        for h in [480.0, 600.0, 720.0, 768.0, 1066.0, 1080.0, 1440.0] {
            assert_eq!(bar_h_for(h), 44.0, "屏高 {h} 任务栏不应缩小");
        }
        assert_eq!(bar_h_for(2160.0), 52.0);
        assert!(bar_h_for(1800.0) > 44.0 && bar_h_for(1800.0) < 52.0);
    }

    #[test]
    fn menu_metrics_scale_and_stay_compact() {
        let m = MenuMetrics::new(1.0);
        let total = m.hero_h + 1.0 + m.list_pad_y * 2.0 + 8.0 * m.cat_row_h;
        assert!(total <= 430.0, "8 类菜单基准高度应比旧版更低，实际 {total}");
        // 低分辨率收紧但保留可读下限，高分屏保持原设计尺寸、不放大
        let small = MenuMetrics::new(0.5);
        assert!((small.cat_row_h / MENU_CAT_ROW_H - 0.78).abs() < 1e-4);
        let big = MenuMetrics::new(4.0);
        assert!((big.cat_row_h / MENU_CAT_ROW_H - 1.0).abs() < 1e-4);
        // 窄屏列宽收缩后两列 + 轨道仍能放进视口
        let narrow_w = 640.0;
        let mw = small.col_w(narrow_w);
        assert!(small.rail_w + 1.0 + mw * 2.0 + small.overlay_pad + 24.0 <= narrow_w);
    }
}
