// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  ui.rs - 界面绘制（iced）
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  ============================ 结构 ============================
 *  整个界面 = 一个 stack，从下到上：
 *    [0] 底层：桌面（多列网格图标占位 + 文字）+ 任务栏
 *    [1] 图标层 A：桌面网格图标 + 任务栏图标（build_shell_icons）
 *    [2] 浮层：开始菜单 / 主题菜单（贴任务栏上方、靠左）
 *    [3] 图标层 B：开始菜单行图标（build_menu_icons）
 *    [4] 弹窗：错误提示
 *
 *  ============================ 为什么图标分两层 ============================
 *  图标必须画在 canvas 里（原因见 icons.rs 顶部：tiny-skia 的 clip 坐标系缺陷），
 *  而一张 canvas 只能整体放在**某一个**层高上。桌面图标要垫在菜单卡片**下面**
 *  （否则会「透」在菜单上，就是之前看到的覆盖错乱），菜单图标要盖在卡片**上面**
 *  （否则被卡片的白底挡住）。所以拆成上下两张 canvas，都铺满整窗以满足 clip 自洽。
 *
 *  ============================ 为什么图标要单独一层 ============================
 *  iced 0.13 + tiny-skia 后端下，「一个图标一个 Canvas」会因 clip_bounds 恒为
 *  原点 (0,0) 而被错误裁剪 / 错误计算 damage（详见 icons.rs 顶部注释）。
 *  所以：所有图标合并到**覆盖整窗的 canvas** 里，坐标在 build_shell_icons() /
 *  build_menu_icons() 中按布局常量精确算出。这样 clip 坐标与实际位置自洽，
 *  图标不会被裁、不会错位。
 *
 *  代价是「图标位置」和「点击区域」要分别维护，所以下面所有几何位置都只
 *  在 theme.rs 里定义一次，图标层与布局层共用同一批常量。
 ******************************************************************************/

use iced::widget::{
    button, center, column, container, horizontal_space, image, mouse_area, row, scrollable, slider,
    stack, text, text_input, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Event, Length, Point, Rectangle, Size, Theme};
use iced::advanced::layout::{Layout, Limits, Node};
use iced::advanced::renderer::Renderer as RendererTrait;
use iced::advanced::widget::{self, operation::Operation, tree::Tree, Widget};
use iced::advanced::{mouse, renderer, Clipboard, Shell};
use iced::widget::button::Style as BtnStyle;
use iced::widget::container::Style as CtStyle;
use iced::widget::text::{LineHeight, Style as TxStyle};

use crate::icons::{Icon, IconItem};
use crate::tools::StepState;
use crate::layout;
use crate::theme::*;
use crate::tools;
use crate::App;
use crate::Message;

type Acc = Accent;

/* ============================ 入口分发 ============================ */
pub fn view(app: &App) -> Element<'_, Message> {
    match app.phase {
        crate::Phase::Boot => boot_view(app),
        crate::Phase::Desktop => desktop_view(app),
    }
}

fn accent(app: &App) -> &Acc {
    &ACCENTS[app.accent % ACCENTS.len()]
}

/* 把强调色 c 与白色混合：amt = 保留 c 的比例(0..1)，其余填白。 */
fn tint(c: Color, amt: f32) -> Color {
    Color::from_rgb(
        c.r * amt + (1.0 - amt),
        c.g * amt + (1.0 - amt),
        c.b * amt + (1.0 - amt),
    )
}

/// 按钮内容铺满并双轴居中。iced button 默认把内容按布局摆（实测文字会偏左上），
/// 所有弹出菜单的按钮文字统一用这个包一层，保证视觉居中。
fn btn_center<'a, E: Into<Element<'a, Message>>>(e: E) -> Element<'a, Message> {
    container(e.into())
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}

/// 托盘图标中心 x（与 build_shell_icons 从右往左的累加**完全同源**）。
/// 返回 (音量, 网络, 语言)。弹出菜单全部按各自图标正上方锚定。
fn tray_icon_cx(app: &App) -> (f32, f32, f32) {
    let (vw, _) = app.view_size();
    let m = app.bar_m();
    let gap = m.gap();
    let mut x = vw - m.pad_x();
    // 最右一格（电池）的右边缘就是内容区右边缘，**这里不要再减 gap**：
    // row 的 spacing 只加在格子之间，末端没有间距。以前多减一个 gap 会让
    // 整排图标 / 点击区 / 浮层锚点统一左移 2px（画与点仍同源、但和格子错位）。
    x -= m.w_icon() + gap;
    // 时间（两行：时间 + 日期）
    x -= m.w_time() + gap;
    // 语言格中心
    let x_lang = x - m.w_lang() / 2.0;
    x -= m.w_lang() + gap;
    // 网络图标中心
    let x_net = x - m.w_icon() / 2.0;
    x -= m.w_icon() + gap;
    // 音量图标中心
    let x_vol = x - m.w_icon() / 2.0;
    (x_vol, x_net, x_lang)
}

/// 弹出卡片「贴图标正上方」的右侧留白：让卡片中心对准图标中心 x，并钳制在屏幕内。
fn anchor_right(vw: f32, icon_cx: f32, popup_w: f32) -> f32 {
    ((vw - icon_cx - popup_w / 2.0).max(6.0)).min((vw - popup_w - 6.0).max(6.0))
}

/* ============================ 加载界面 ============================ */
/* 布局（用户定稿）：上面标题「正在加载竹影清风PE」→ 中间一个**固定大小**的预览框，
 * 里面的加载过程（步骤标题 + 该步全部真实命令行）滚动显示：装不下时只显示最新的
 * 若干行（终端式上滚）；**没有右侧对勾**，进度只靠文字变色表达 ——
 * 未轮到 = 暗灰，正在执行 = 强调色，已执行 = 亮白，失败 = 红。
 * 每条命令执行完延时 1 秒（tools::exec_step 的 CMD_DELAY_MS），保证看得清。 */
pub fn boot_view(app: &App) -> Element<'_, Message> {
    let c = accent(app).color;
    let p = app.boot_progress.clamp(0.0, 1.0);
    let s = app.scale;
    let (_, vh) = app.view_size();

    let box_w = s * BOOT_BOX_W;
    let pad = s * BOOT_BOX_PAD;
    let line_h = s * BOOT_LINE_H;
    let title_h = s * BOOT_TITLE_H;

    /* ---- 行模型：(文本, 颜色, 加粗, 缩进)。顺序 = 步骤标题 → 该步命令 → 下一步 ---- */
    let mut lines: Vec<(String, Color, bool, bool)> = Vec::new();
    // 每步的 (标题行下标, 当前执行中的命令行下标)；用于滚动时始终把当前步骤标题/命令留在视口内。
    let mut step_meta: Vec<(usize, usize)> = Vec::new();
    for (i, r) in app.boot_steps.iter().enumerate() {
        let head_color = match r.state {
            StepState::Pending => C_BOOT_DIM,
            StepState::Running => c,
            StepState::Done => C_BOOT_TEXT,
            StepState::Failed => C_BOOT_FAIL,
        };
        let head_txt = if r.state == StepState::Running {
            format!("{}、正在{}", i + 1, r.name)
        } else {
            format!("{}、{}", i + 1, r.name)
        };
        let head_idx = lines.len();
        let mut active_cmd = head_idx;
        lines.push((head_txt, head_color, true, false));
        for (j, cmd) in r.cmds.iter().enumerate() {
            let st = cmd_state(r, j);
            let color = match st {
                StepState::Pending => C_BOOT_DIM,
                StepState::Running => c,
                StepState::Done => C_BOOT_TEXT,
                StepState::Failed => C_BOOT_FAIL,
            };
            if st == StepState::Running {
                active_cmd = lines.len();
            }
            lines.push((fit_cmd(cmd, BOOT_CMD_EM), color, false, true));
        }
        step_meta.push((head_idx, active_cmd));
    }

    /* ---- 滚动显示：预览框尽量装下**全部**行（内容一行不丢、清晰可读），
     * 只有视口实在放不下时才收缩高度、超出部分贴底一行一行往下滚。 ---- */
    let chrome = s
        * (BOOT_TITLE_H
            + BOOT_GAP_TITLE
            + BOOT_GAP_BAR
            + BOOT_BAR_H
            + BOOT_GAP_PCT
            + BOOT_PCT_H
            + BOOT_GAP_SIG
            + BOOT_SIG_H)
        + if app.boot_fail.is_empty() {
            0.0
        } else {
            s * (BOOT_GAP_FAIL + app.boot_fail.len() as f32 * BOOT_FAIL_ROW_H)
        };
    let need_h = lines.len() as f32 * line_h + 2.0 * pad;
    // 下限 BOOT_BOX_H（标准尺寸好看），上限 = 视口减去标题/进度条等其它块
    let max_h = (vh - chrome - 24.0).max(BOOT_BOX_H * s);
    let box_h = need_h.min(max_h);
    let inner_h = box_h - 2.0 * pad;
    let n_visible = ((inner_h / line_h).floor() as usize).max(1);
    let tail_start = lines.len().saturating_sub(n_visible);
    // 默认贴底显示；但若当前步骤的标题在贴底窗口之外（典型：低分辨率首屏，
    // 第一步标题会被挤到视口上方），把视口上移把当前步骤标题露出来；
    // 当前步骤命令很多、活动命令超出窗口时再跟随活动命令滚动。
    let focus_step = app
        .boot_steps
        .iter()
        .position(|r| r.state == StepState::Running)
        .or_else(|| {
            app.boot_steps
                .iter()
                .position(|r| matches!(r.state, StepState::Done | StepState::Failed))
        })
        .unwrap_or(0);
    let mut start = tail_start;
    if let Some(&(head_idx, active_cmd)) = step_meta.get(focus_step) {
        if head_idx < start {
            start = head_idx;
        }
        if active_cmd >= start + n_visible {
            start = active_cmd + 1 - n_visible;
        }
    }
    start = start.min(tail_start);

    let mut inner = column![].spacing(0.0).width(Length::Fill);
    for (txt, color, bold, indent) in lines.iter().skip(start).cloned() {
        let line = container(
            text(txt)
                .size(s * 13.0)
                .font(yahei(if bold {
                    iced::font::Weight::Bold
                } else {
                    iced::font::Weight::Normal
                }))
                .style(move |_| TxStyle { color: Some(color), ..Default::default() }),
        )
        .width(Length::Fill)
        .height(Length::Fixed(line_h))
        .padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom: 0.0,
            left: if indent { s * BOOT_CMD_INDENT } else { 0.0 },
        })
        .align_y(Alignment::Center);
        inner = inner.push(line);
    }

    let preview = container(inner)
        .width(Length::Fixed(box_w))
        .height(Length::Fixed(box_h))
        .padding(pad)
        .style(|_| CtStyle {
            background: Some(C_BOOT_TRACK.into()),
            border: Border {
                width: 1.0,
                color: Color::from_rgba(0.54, 0.55, 0.57, 0.28),
                radius: 6.0.into(),
                ..Default::default()
            },
            ..Default::default()
        });

    /* ---- 标题 ---- */
    let title = slot(
        text(&app.boot_title)
            .size(s * 26.0)
            .font(yahei(iced::font::Weight::Bold))
            .style(move |_| TxStyle { color: Some(c), ..Default::default() }),
        box_w,
        title_h,
    );

    /* ---- 进度条 ---- */
    let fill = Space::new(
        Length::Fixed(s * BOOT_BAR_W * p),
        Length::Fixed(s * BOOT_BAR_H),
    );
    let bar = container(fill)
        .width(Length::Fixed(s * BOOT_BAR_W))
        .height(Length::Fixed(s * BOOT_BAR_H))
        .style(move |_| CtStyle { background: Some(c.into()), ..Default::default() });
    let bar_radius = s * 3.0;
    let track = container(bar)
        .width(Length::Fixed(s * BOOT_BAR_W))
        .height(Length::Fixed(s * BOOT_BAR_H))
        .style(move |_| CtStyle {
            background: Some(C_BOOT_TRACK.into()),
            border: Border { radius: bar_radius.into(), ..Default::default() },
            ..Default::default()
        });

    let pct = slot(
        text(format!("{}%", (p * 100.0) as u32))
            .size(s * 12.0)
            .style(|_| TxStyle { color: Some(C_BOOT_DIM), ..Default::default() }),
        box_w,
        s * BOOT_PCT_H,
    );

    /* ---- 失败列表 ---- */
    let mut fails = column![].spacing(0.0).width(Length::Fixed(box_w));
    for f in &app.boot_fail {
        fails = fails.push(slot(
            text(format!("[失败] {}", f))
                .size(s * 11.0)
                .style(|_| TxStyle { color: Some(C_BOOT_FAIL), ..Default::default() }),
            box_w,
            s * BOOT_FAIL_ROW_H,
        ));
    }

    /* ---- 署名 ---- */
    let sig = slot(
        text("竹影清风制作 · FirTeam出品")
            .size(s * 11.0)
            .style(|_| TxStyle { color: Some(C_BOOT_DIM), ..Default::default() }),
        box_w,
        s * BOOT_SIG_H,
    );

    /* ---- 整体垂直居中拼装 ---- */
    let mut total_h = title_h
        + s * BOOT_GAP_TITLE
        + box_h
        + s * BOOT_GAP_BAR
        + s * BOOT_BAR_H
        + s * BOOT_GAP_PCT
        + s * BOOT_PCT_H
        + s * (BOOT_GAP_SIG + BOOT_SIG_H);
    let nf = app.boot_fail.len();
    if nf > 0 {
        total_h += s * (BOOT_GAP_FAIL + nf as f32 * BOOT_FAIL_ROW_H);
    }
    let y0 = ((vh - total_h) / 2.0).max(0.0);

    let mut col = column![].spacing(0.0).width(Length::Fixed(box_w));
    col = col.push(title);
    col = col.push(vspace(s * BOOT_GAP_TITLE));
    col = col.push(preview);
    col = col.push(vspace(s * BOOT_GAP_BAR));
    col = col.push(slot(track, box_w, s * BOOT_BAR_H));
    col = col.push(vspace(s * BOOT_GAP_PCT));
    col = col.push(pct);
    if nf > 0 {
        col = col.push(vspace(s * BOOT_GAP_FAIL));
        col = col.push(fails);
    }
    col = col.push(vspace(s * BOOT_GAP_SIG));
    col = col.push(sig);

    container(col)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Start)
        .padding(iced::Padding { top: y0, right: 0.0, bottom: 0.0, left: 0.0 })
        .style(|_| CtStyle { background: Some(C_BOOT_BG.into()), ..Default::default() })
        .into()
}

/// 固定宽高的居中块。加载界面每个区块都用它，保证绝对 y 可精确推算。
fn slot<'a, E: Into<Element<'a, Message>>>(e: E, w: f32, h: f32) -> Element<'a, Message> {
    container(e.into())
        .width(Length::Fixed(w))
        .height(Length::Fixed(h))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into()
}

/// 固定高度的竖向留白（块间距，不用 spacing，避免与几何推算产生歧义）
fn vspace(h: f32) -> Element<'static, Message> {
    Space::new(Length::Fill, Length::Fixed(h)).into()
}

/// 第 i 步第 j 条命令的状态（用于变色）：
/// Running 步里 done 之前的已完成（亮白）、done 那条正在执行（强调色）、之后的还没轮到（暗灰）；
/// Failed 步把失败那条单独标红（done 被钉在失败那条上，见 tools::exec_step）。
fn cmd_state(r: &tools::BootStepUi, j: usize) -> StepState {
    match r.state {
        StepState::Pending => StepState::Pending,
        StepState::Done => StepState::Done,
        StepState::Failed => {
            if j < r.done {
                StepState::Done
            } else if j == r.done {
                StepState::Failed
            } else {
                StepState::Pending
            }
        }
        StepState::Running => {
            if j < r.done {
                StepState::Done
            } else if j == r.done {
                StepState::Running
            } else {
                StepState::Pending
            }
        }
    }
}

/// 命令行文本按「字宽 em」裁剪：超宽时保留首尾、中间用 … 代替
/// （命令尾部是文件名 / 参数，才是最要紧的信息，不能从右边直接截断）。

/// 命令行文本按「字宽 em」裁剪：超宽时保留首尾、中间用 … 代替
/// （命令尾部是文件名 / 参数，才是最要紧的信息，不能从右边直接截断）。
fn fit_cmd(s: &str, budget_em: f32) -> String {
    let em = |c: char| if (c as u32) < 0x2E80 { 0.55 } else { 1.0 };
    let total: f32 = s.chars().map(em).sum();
    if total <= budget_em {
        return s.to_string();
    }
    let chars: Vec<char> = s.chars().collect();
    let tail_budget = budget_em * 0.5;
    let head_budget = budget_em - 1.0 - tail_budget;

    let mut head = String::new();
    let mut w = 0.0f32;
    for &c in &chars {
        let e = em(c);
        if w + e > head_budget {
            break;
        }
        head.push(c);
        w += e;
    }
    let mut tail: Vec<char> = Vec::new();
    let mut w2 = 0.0f32;
    for &c in chars.iter().rev() {
        let e = em(c);
        if w2 + e > tail_budget {
            break;
        }
        tail.push(c);
        w2 += e;
    }
    tail.reverse();
    format!("{}…{}", head, tail.into_iter().collect::<String>())
}

/// 界面字体：全部指向**内嵌**的 ZYWUI 子集字体。
///
/// ⚠️ 不要再写 `Family::Name("Microsoft YaHei")` 之类指向**系统**字体的东西 ——
/// iced 0.13 的 cosmic-text 字体库启动时只有 Iced-Icons.ttf，**从不加载系统字体**
/// （全 iced 家族里唯一的 `load_system_fonts()` 在 tiny-skia 的 SVG 渲染路径里）。
/// 所以任何指向系统字体的 family 都会找不到字形 → 汉字全渲染成「豆腐块 □」。
/// 详见 fonts.rs 顶部的完整说明。
fn yahei(weight: iced::font::Weight) -> iced::Font {
    if weight == iced::font::Weight::Bold {
        crate::fonts::bold()
    } else {
        crate::fonts::regular()
    }
}

/* ============================ 桌面 ============================ */
pub fn desktop_view(app: &App) -> Element<'_, Message> {
    let base = mouse_area(
        column![build_desktop(app), build_taskbar(app)]
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .on_press(Message::CloseMenus);

    let mut layers: Vec<Element<'_, Message>> = vec![base.into()];

    // 图标层 A：桌面网格图标 + 任务栏图标。垫在菜单卡片**下面**，
    // 这样菜单打开时桌面图标被卡片白底盖住，不会再「透」到菜单上。
    layers.push(crate::icons::layer(build_shell_icons(app)));

    // 桌面右上角常驻面板先于菜单入层；开始菜单加宽后，低分辨率下也不能
    // 让硬件信息盖住右列工具或抢走点击。
    layers.push(topright_panel(app));
    layers.push(crate::icons::layer(build_panel_icons(app)));

    if start_visible(app) || app.theme_menu_open {
        layers.push(menu_overlay(app));
        // 图标层 B：开始菜单行图标，盖在菜单卡片**上面**（否则被卡片挡住）。
        layers.push(crate::icons::layer(build_menu_icons(app)));
        // 左列图标悬停：伸展胶囊压在**最上层**（不透明，盖住下方分类文字/图标），
        // 再叠一层 canvas 只画胶囊上的深色图标。
        if start_visible(app) {
            if let Some(pill) = rail_pill(app) {
                layers.push(pill);
                if let Some(icon_layer) = rail_pill_icon(app) {
                    layers.push(icon_layer);
                }
            }
        }
    }

    // 托盘浮层：音量滑块 / 输入法列表 / 网络状态（贴在任务栏上方）
    if app.vol_popup {
        layers.push(volume_popup(app));
    }
    if app.ime_open {
        layers.push(ime_popup(app));
    }
    if app.net_popup {
        layers.push(net_popup(app));
    }
    if app.bat_popup {
        layers.push(battery_popup(app));
    }
    if app.cal_open {
        layers.push(calendar_popup(app));
    }
    if let Some(i) = app.win_menu {
        layers.push(win_menu_popup(app, i));
    }
    if app.bar_menu.is_some() {
        layers.push(bar_menu_popup(app));
    }

    if app.popup.is_some() {
        layers.push(popup_layer(app));
    }

    stack(layers).into()
}

/* ============================ 托盘浮层：音量 / 输入法 ============================ */

/// 音量浮层：贴音量图标上方，Win10 风格的一条连贯音量条。
/// 拖动过程中 on_change 持续发 Message::SetVolume，直接改系统音量（与原来点档位同一条路径）。
fn volume_popup(app: &App) -> Element<'_, Message> {
    let pct = app.volume_pct;
    let acc = accent(app).color;

    // 静音时滑块显示 0，避免「已静音但条还是满的」这种矛盾观感。
    let shown = if app.muted { 0.0 } else { pct as f32 };
    let bar = slider(0.0..=100.0, shown, |v: f32| {
        Message::SetVolume(v.round() as u8)
    })
    .step(1.0_f32)
    .width(Length::Fill)
    .height(22.0)
    .style(move |_t, _s: slider::Status| slider::Style {
            rail: slider::Rail {
                backgrounds: (acc.into(), C_TRACK.into()),
                width: 4.0,
                border: Border {
                    radius: 2.0.into(),
                    ..Default::default()
                },
            },
            handle: slider::Handle {
                shape: slider::HandleShape::Circle { radius: 7.0 },
                background: acc.into(),
                border_width: 0.0,
                border_color: Color::TRANSPARENT,
            },
        });

    let head = row![
        text(if app.muted { "已静音" } else { "音量" })
            .size(12)
            .font(yahei(iced::font::Weight::Bold))
            .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        horizontal_space(),
        text(format!("{}%", pct))
            .size(12)
            .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
    ]
    .width(Length::Fixed(VOL_POPUP_W - 24.0));

    let mute = button(btn_center(
        text(if app.muted { "取消静音" } else { "静音" })
            .size(12)
            .style(|_| TxStyle { color: Some(Color::WHITE), ..Default::default() }),
    ))
    .on_press(Message::ToggleMute)
    .width(Length::Fixed(84.0))
    .height(Length::Fixed(28.0))
    .padding(0)
    .style(popup_btn());

    let card = container(
        column![
            head,
            container(Space::new(Length::Fill, Length::Fixed(6.0))),
            bar,
            container(Space::new(Length::Fill, Length::Fixed(8.0))),
            mute
        ]
        .spacing(0.0)
        .width(Length::Fill)
        .align_x(Alignment::Center),
    )
    .padding(12)
    .width(Length::Fixed(VOL_POPUP_W))
    .style(card_style());

    // 贴音量图标**正上方**（卡片中心对准音量图标中心）
    let (vw, _) = app.view_size();
    let (x_vol, _, _) = tray_icon_cx(app);
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: anchor_right(vw, x_vol, VOL_POPUP_W),
            bottom: app.bar_h() + 6.0,
            left: 0.0,
        })
        .into()
}

/** 输入法浮层：列出系统已装输入法，点击真实切换。
 *  ★ 列表用 `app.ime_items`（打开浮层时冻结的快照），不是每帧重新算 ——
 *    绘制与点击必须基于同一份，否则顺序一变就会切错项。 */
fn ime_popup(app: &App) -> Element<'_, Message> {
    let cur = crate::sys::ime_current();
    let list = &app.ime_items;

    // 卡片宽度按最长输入法名自适应（「搜狗拼音输入法」比「中文(简体)」长得多，
    // 写死 168 会挤成两行或截断）；钳在 [IME_POPUP_W, 340] 之间。
    let longest = list.iter().map(|i| i.name.chars().count()).max().unwrap_or(0);
    let w = ((longest as f32) * 12.0 + 56.0).max(IME_POPUP_W).min(340.0);

    let mut col = column![].spacing(2.0).padding(8.0);
    col = col.push(
        container(
            text("输入法")
                .size(13)
                .font(yahei(iced::font::Weight::Bold))
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        )
        .width(Length::Fill)
        .height(Length::Fixed(28.0))
        .align_y(Alignment::Center),
    );

    if list.is_empty() {
        col = col.push(
            container(
                text("系统未安装可切换的输入法")
                    .size(12)
                    .style(|_| TxStyle { color: Some(C_FAINT), ..Default::default() }),
            )
            .width(Length::Fill)
            .height(Length::Fixed(32.0))
            .align_y(Alignment::Center),
        );
    } else {
        for (i, it) in list.iter().enumerate() {
            let sel = it.name == cur;
            let content = container(
                text(it.name.clone())
                    .size(12)
                    .style(move |_| TxStyle {
                        color: Some(if sel { C_ACCENT_TXT } else { C_TEXT }),
                        ..Default::default()
                    }),
            )
            .width(Length::Fill)
            .height(Length::Fixed(30.0))
            .padding([0.0, 8.0])
            .align_y(Alignment::Center);

            col = col.push(
                button(content)
                    .on_press(Message::ImeSelect(i))
                    .width(Length::Fill)
                    .height(Length::Fixed(30.0))
                    .padding(0)
                    .style(menu_btn_sel(sel)),
            );
        }
    }

    let card = container(col)
        .width(Length::Fixed(w))
        .style(card_style());

    // 贴语言格**正上方**
    let (vw, _) = app.view_size();
    let (_, _, x_lang) = tray_icon_cx(app);
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: anchor_right(vw, x_lang, w),
            bottom: app.bar_h() + 6.0,
            left: 0.0,
        })
        .into()
}

/** 网络浮层（自研 WiFi 中心）：PENetwork 连不了 WiFi，这里直接用系统
 *  wlanapi 实现「扫描 → 选择 → 输密码 → 连接」，结果四态：
 *  已连接 / 已连接但无法访问因特网 / 密码错误 / 连接失败。
 *  另保留 打开网络管理(PENetwork) / 重新初始化网络(wpeutil)。
 *  卡片贴网络图标**正上方**（中心对准图标中心）。 */
fn net_popup(app: &App) -> Element<'_, Message> {
    let c = accent(app);
    let ok = app.net_ok;

    let mut col = column![].spacing(5.0).padding(10.0).width(Length::Fill);

    // 1) 状态头
    col = col.push(
        text(if ok { "网络：已连接" } else { "网络：未连接" })
            .size(13)
            .font(yahei(iced::font::Weight::Bold))
            .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
    );

    // 2) WiFi 区（三种视图：连接中 / 输密码 / 列表）
    if let Some(ssid) = &app.wifi_busy {
        col = col.push(
            text(format!("正在连接「{}」…（最长约 20 秒）", ssid))
                .size(12)
                .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
        );
    } else if let Some(ssid) = &app.wifi_sel {
        col = col.push(
            text(format!("连接到「{}」", ssid))
                .size(12)
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        );
        col = col.push(
            text_input("请输入 WiFi 密码", &app.wifi_input)
                .on_input(Message::WifiInput)
                .on_submit(Message::WifiConnect)
                .size(12)
                .padding(6)
                .width(Length::Fill),
        );
        let conn = button(btn_center(
            text("连 接")
                .size(12)
                .style(|_| TxStyle { color: Some(Color::WHITE), ..Default::default() }),
        ))
        .on_press(Message::WifiConnect)
        .width(Length::Fill)
        .height(Length::Fixed(28.0))
        .padding(0)
        .style(popup_btn());
        let back = button(btn_center(
            text("返 回")
                .size(12)
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        ))
        .on_press(Message::WifiBack)
        .width(Length::Fill)
        .height(Length::Fixed(28.0))
        .padding(0)
        .style(menu_btn_sel(false));
        col = col.push(row![conn, back].spacing(6.0));
    } else {
        if app.wifi_scanning {
            col = col.push(
                text("正在扫描 WiFi…")
                    .size(12)
                    .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
            );
        } else if let Some(err) = &app.wifi_err {
            /* ★ 扫描失败必须**说清原因**。以前这里只显示「未扫描到 WiFi 网络」，
             *   用户完全看不出为什么，还被误导成「提示没有什么 dll」——
             *   真相是「位置服务被关闭，枚举 WiFi 列表被系统拒绝」。
             *   宽度给满让长文案自动折行。 */
            col = col.push(
                text(err.clone())
                    .size(11)
                    .width(Length::Fill)
                    .style(|_| TxStyle { color: Some(C_BOOT_FAIL), ..Default::default() }),
            );
            if err.contains("位置") {
                let open = button(btn_center(
                    text("打开「位置」设置")
                        .size(12)
                        .style(|_| TxStyle { color: Some(Color::WHITE), ..Default::default() }),
                ))
                .on_press(Message::WifiOpenLocation)
                .width(Length::Fill)
                .height(Length::Fixed(28.0))
                .padding(0)
                .style(popup_btn());
                col = col.push(open);
            }
        } else if app.wifi_list.is_empty() {
            col = col.push(
                text("未扫描到 WiFi 网络")
                    .size(12)
                    .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
            );
        }

        /* 已保存的网络：扫描被位置权限拦下时的降级路径。
         * `WlanGetProfileList` **不需要位置权限**（实测），所以这条路一定能用，
         * 至少让用户能连回以前连过的网络。 */
        if !app.wifi_saved.is_empty() {
            col = col.push(
                text("已保存的网络（可直接连接）")
                    .size(11)
                    .style(|_| TxStyle { color: Some(C_FAINT), ..Default::default() }),
            );
            for ssid in app.wifi_saved.iter().take(6) {
                let item = button(btn_center(
                    text(ssid.clone())
                        .size(12)
                        .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
                ))
                .on_press(Message::WifiPickSaved(ssid.clone()))
                .width(Length::Fill)
                .height(Length::Fixed(26.0))
                .padding(0)
                .style(menu_btn_sel(false));
                col = col.push(item);
            }
        }

        for net in app.wifi_list.iter().take(8) {
            let label = format!(
                "{}　{}　{}%",
                net.ssid,
                if net.secure { "加密" } else { "开放" },
                net.signal
            );
            let item = button(btn_center(
                text(label)
                    .size(12)
                    .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
            ))
            .on_press(Message::WifiPick(net.ssid.clone()))
            .width(Length::Fill)
            .height(Length::Fixed(26.0))
            .padding(0)
            .style(menu_btn_sel(false));
            col = col.push(item);
        }
        if app.wifi_list.len() > 8 {
            col = col.push(
                text(format!("… 共 {} 个网络", app.wifi_list.len()))
                    .size(11)
                    .style(|_| TxStyle { color: Some(C_FAINT), ..Default::default() }),
            );
        }
        let scan = button(btn_center(
            text(if app.wifi_scanning { "扫描中…" } else { "重新扫描 WiFi" })
                .size(12)
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        ))
        .on_press(Message::WifiScan)
        .width(Length::Fill)
        .height(Length::Fixed(26.0))
        .padding(0)
        .style(menu_btn_sel(false));
        col = col.push(scan);
    }

    // 3) 连接结果（成功 = 主题色，失败 = 红）
    if let Some((good, msg)) = &app.wifi_result {
        let color = if *good { c.color } else { C_BOOT_FAIL };
        col = col.push(
            text(msg.clone())
                .size(12)
                .style(move |_| TxStyle { color: Some(color), ..Default::default() }),
        );
    }

    // 4) 底部：PENetwork / 重新初始化
    let open_mgr = button(btn_center(
        text("打开网络管理 (PENetwork)")
            .size(12)
            .style(|_| TxStyle { color: Some(Color::WHITE), ..Default::default() }),
    ))
    .on_press(Message::NetOpenManager)
    .width(Length::Fill)
    .height(Length::Fixed(28.0))
    .padding(0)
    .style(popup_btn());
    let reinit = button(btn_center(
        text("重新初始化网络")
            .size(12)
            .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
    ))
    .on_press(Message::NetReinit)
    .width(Length::Fill)
    .height(Length::Fixed(28.0))
    .padding(0)
    .style(menu_btn_sel(false));
    col = col.push(open_mgr);
    col = col.push(reinit);

    let card = container(col)
        .width(Length::Fixed(NET_POPUP_W))
        .style(card_style());

    // 贴网络图标**正上方**
    let (vw, _) = app.view_size();
    let (_, x_net, _) = tray_icon_cx(app);
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: anchor_right(vw, x_net, NET_POPUP_W),
            bottom: app.bar_h() + 6.0,
            left: 0.0,
        })
        .into()
}

/** 运行中程序的右键操作菜单：标题显示程序名，只有「关闭程序」一项（发 WM_CLOSE 温和退出）。
 *  最小化/还原**只走左键点任务栏按钮**这一条路（用户定稿：右键菜单里不再放这个按钮，
 *  免得同一个动作有两个入口、反而记不清该点哪儿）。
 *  右键点任务栏程序图标弹出，**贴该图标正上方**（中心对准图标中心）；
 *  再右键同一图标或点别处收起。 */
fn win_menu_popup(app: &App, i: usize) -> Element<'_, Message> {
    let title = app
        .wins
        .get(i)
        .map(|w| w.title.clone())
        .unwrap_or_else(|| "程序".to_string());

    let mut col = column![].spacing(2.0).padding(8.0);
    col = col.push(
        container(
            text(title)
                .size(13)
                .font(yahei(iced::font::Weight::Bold))
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        )
        .width(Length::Fill)
        .height(Length::Fixed(28.0))
        .padding([0.0, 4.0])
        .align_y(Alignment::Center),
    );
    col = col.push(
        button(btn_center(
            text("关闭程序")
                .size(12)
                .style(|_| TxStyle { color: Some(Color::WHITE), ..Default::default() }),
        ))
        .on_press(Message::TrayWinClose(i))
        .width(Length::Fill)
        .height(Length::Fixed(28.0))
        .padding(0)
        .style(popup_btn()),
    );

    let card = container(col)
        .width(Length::Fixed(WIN_MENU_W))
        .style(card_style());

    // 锚定：菜单中心对准第 i 个程序图标的中心 x（与 taskbar_wins 布局同源），
    // 并钳制在屏幕内。
    let (vw, _) = app.view_size();
    let m = app.bar_m();
    let icon_cx = m.pad_x() + m.start_w() + m.gap()
        + i as f32 * (m.task_btn_w() + m.task_btn_gap())
        + m.task_btn_w() / 2.0;
    let left = (icon_cx - WIN_MENU_W / 2.0).clamp(6.0, (vw - WIN_MENU_W - 6.0).max(6.0));
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Start)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom: app.bar_h() + 6.0,
            left,
        })
        .into()
}

/* ------------------------------------------------------------------
 *  桌面：网格自动填充。格尺寸/格数/图标字号由 layout::desk_grid() 按分辨率计算，
 *  图标位置留空（由图标层画），这里只放透明占位 + 文字 + 点击区域，
 *  保证占位与图标层坐标严格同源（都走 layout.rs）。
 * ------------------------------------------------------------------ */
fn build_desktop(app: &App) -> Element<'_, Message> {
    let (vw, vh) = app.view_size();
    // 桌面图标来自外置 Desktop.ini（tools::load_desktop_items）
    let items = &app.desktop;
    let grid = layout::desk_grid(vw, vh, app.bar_h(), items.len());
    let cap = layout::grid_capacity(&grid);

    // 列优先：每列最多 grid.rows 个图标（竖排），列与列横排。
    // 关键：每列用 Shrink 宽度 + 显式 height(Fixed)，这样列内不会溢出，
    // 也不会把后面的列挤出可视区（之前用 while 嵌套 column 导致过这个 bug）。
    let mut cols = row![].spacing(grid.h_gap).align_y(Alignment::Start);
    let mut ci = 0usize;
    while ci < items.len() && ci < cap {
        let end = (ci + grid.rows).min(items.len()).min(cap);
        let mut col = column![].spacing(grid.v_gap);
        for it in &items[ci..end] {
            let slot = Space::new(
                Length::Fixed(grid.icon),
                Length::Fixed(grid.icon),
            );
            // 图标 + 名称顶对齐（Windows 桌面项：名称起点固定 51.33 logical）。
            // 名称按字符拆成最多两行，每行是独立 Text 并在列/容器里双重居中：
            // iced 的折行段落只对齐整块边界，第二行会贴左，所以不交给 wrapping。
            // 图标中心与图标层 cell_center() 严格同源。
            let (line1, line2) = layout::desktop_label_lines(&it.name, DESK_LABEL_CHARS);
            let mut lines = column![text(line1)
                .size(grid.font)
                .line_height(LineHeight::Absolute(iced::Pixels(DESK_LINE_H)))
                .align_x(Alignment::Center)
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() })]
            .spacing(0.0)
            .align_x(Alignment::Center);
            if let Some(line2) = line2 {
                lines = lines.push(
                    text(line2)
                        .size(grid.font)
                        .line_height(LineHeight::Absolute(iced::Pixels(DESK_LINE_H)))
                        .align_x(Alignment::Center)
                        .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
                );
            }
            let label = container(lines)
                .width(Length::Fill)
                .height(Length::Fixed(grid.label_h))
                .align_x(Alignment::Center)
                .align_y(Alignment::Start)
                .clip(true);
            let content = container(
                column![slot, label]
                    .spacing(grid.icon_gap)
                    .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(iced::Padding {
                top: grid.pad_top,
                right: 0.0,
                bottom: 0.0,
                left: 0.0,
            })
            .align_x(Alignment::Center)
            .align_y(Alignment::Start);

            // 点击：@动作走内置 resolve，命令行直接跑
            let msg = match (it.target.is_empty(), it.action) {
                (false, _) => Message::LaunchLine(it.target.clone()),
                (true, Some(a)) => Message::Launch(a),
                _ => Message::Noop,
            };

            let btn = button(content)
                .on_press(msg)
                .width(Length::Fixed(grid.cell_w))
                .height(Length::Fixed(grid.cell_h))
                .padding(0)
                .style(desk_btn());
            col = col.push(btn);
        }
        // 每列用 Shrink 宽高，让它按内容自然撑开，不溢出
        cols = cols.push(container(col).width(Length::Shrink).height(Length::Shrink));
        ci = end;
    }

    // 网格从左上角按固定格距铺开（外边距 pad_x/pad_y、格间距 v_gap 都来自
    // layout::desk_grid），不再按图标数把行距拉伸到整屏，避免间距过大。
    container(cols)
        .padding([grid.pad_y, grid.pad_x])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| CtStyle { background: Some(C_DESK.into()), ..Default::default() })
        .into()
}

/* ============================ 任务栏 ============================ */
fn build_taskbar(app: &App) -> Element<'_, Message> {
    let c = accent(app);
    let m = app.bar_m();
    let bar_h = m.h;
    // 顶边那条 1px 细线占掉 1px，所以栏体内容高度 = bar_h - 1。
    // 图标层的 bar_cy 也按这个来算（vh - bar_h/2 + 0.5），画与点才同心。
    let inner_h = bar_h - 1.0;
    let mut r = row![].spacing(m.gap()).align_y(Alignment::Center);

    // 开始按钮：背景用主题色，图标由图标层画（白色）
    let start = button(Space::new(Length::Fill, Length::Fill))
        .on_press(Message::StartToggle)
        .width(Length::Fixed(m.start_w()))
        .height(Length::Fixed(inner_h))
        .padding(0)
        .style(start_btn(app.start_open, c));
    r = r.push(start);

    /* ---- 运行中程序：图标按钮（EnumWindows 实时枚举，Tick 里刷新） ----
     * ⚠️ 必须紧跟开始按钮，中间**不能**放 horizontal_space()（Fill）——
     * 之前在 start 和程序按钮条之间垫了一个 Fill 空位，把按钮条推向任务栏中部，
     * 而图标层按「紧跟开始按钮」画 → 出现「图标在左、按钮阴影在右」的错位，
     * 用户点可见图标也点不中按钮（左键/右键像没生效）。 */
    if !app.wins.is_empty() {
        r = r.push(taskbar_wins(app));
    }
    /* 这个 Fill 必须在 if **外面**：没有程序运行时也要靠它把托盘顶到右端，
     * 否则托盘会紧贴开始按钮跑到左边（用户反馈：不打开软件时声音/网络/语言
     * 全跑到左边，一打开程序又回到右边 —— 就是因为 Fill 只在有程序时才加）。 */
    r = r.push(horizontal_space());

    // 托盘：从左到右 = 音量 / 网络 / 语言 / 时间（两行） / 电池图标
    // 运行中程序统一显示在任务栏左侧「纯图标」按钮条（taskbar_wins），
    // 不再在托盘区重复出现一排程序图标（之前两处都显示，看着一大堆）。
    // 每格宽度必须与 build_shell_icons() 里反推用的宽度**完全一致**，
    // 统一引用 theme.rs 的 TRAY_W_* 常量，不要在两处各写数字（之前就因为写死 38
    // 装不下 "80%" 导致整排左移、图标与文字重叠）。
    // 电池百分比文字已去掉（用户定稿）：托盘只留图标，点击图标弹出详情。
    let lang: String = crate::sys::ime_short();

    r = r.push(tray_cell(m.w_icon(), Message::TrayVolume, m.font()));    // 音量（点开滑块）
    r = r.push(tray_cell(m.w_icon(), Message::TrayNetwork, m.font()));   // 网络（打开网络管理）
    r = r.push(tray_text_cell(m.w_lang(), &lang, Message::TrayLang, m.font())); // 语言（切输入法）
    // 时间格两行："下午 10:16" / "2026/12/7"，点击弹日历
    r = r.push(tray_time_cell(
        m.w_time(),
        &app.clock,
        &app.clock_day,
        Message::TrayClock,
        m.font(),
    ));
    r = r.push(tray_cell(m.w_icon(), Message::TrayBattery, m.font()));   // 电池（点开详情）

    // 任务栏空白处右键：弹出系统工具菜单（任务管理器 / 命令提示符）。
    // 包在 mouse_area 里只接右键，左键仍冒泡给底层做「点空白处收起菜单」。
    // ★ 顶边一条 1px 细线：iced 的 Border 只能四边同宽，没法「只画上边」，
    //   所以用一条 1px 高的容器代替。为了让总高仍是 bar_h（桌面可用区、
    //   浮层锚点、图标层 bar_cy 全按 bar_h 算），细线占 1px、栏体给 bar_h-1。
    let hairline = container(Space::new(Length::Fill, Length::Fixed(1.0)))
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(|_| CtStyle {
            background: Some(C_BAR_LINE.into()),
            ..Default::default()
        });
    let bar = container(r)
        .padding([0.0, m.pad_x()])
        .width(Length::Fill)
        .height(Length::Fixed(inner_h))
        .style(bar_style(c));
    let bar_body = mouse_area(bar).on_right_press(Message::BarMenu);
    column![hairline, bar_body]
        .width(Length::Fill)
        .height(Length::Fixed(bar_h))
        .into()
}

/// 任务栏右键菜单：贴着鼠标弹出，底边压在任务栏上方。
fn bar_menu_popup(app: &App) -> Element<'_, Message> {
    let (vw, vh) = app.view_size();
    let item_h = 30.0;
    // PE 里没有 PowerShell，只保留任务管理器与命令提示符。
    let items = [
        ("任务管理器", Message::BarTaskMgr),
        ("命令提示符(管理员)", Message::BarCmd),
    ];
    let rows = items.len() as f32;
    let card_h = rows * item_h + (rows - 1.0) * 2.0 + 16.0;
    let (mx, my) = app
        .bar_menu
        .unwrap_or((vw / 2.0, vh - app.bar_h() - 8.0));

    let mut col = column![].spacing(2.0).padding(8.0);
    for (label, msg) in items {
        col = col.push(
            button(btn_center(
                text(label)
                    .size(12)
                    .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
            ))
            .on_press(msg)
            .width(Length::Fill)
            .height(Length::Fixed(item_h))
            .padding(0)
            .style(menu_btn_sel(false)),
        );
    }

    let card = container(col).width(Length::Fixed(BAR_MENU_W)).style(card_style());

    let left = mx.clamp(6.0, (vw - BAR_MENU_W - 6.0).max(6.0));
    // 菜单底边保持在任务栏上沿之外，向上展开。
    let bottom = (vh - my + 4.0)
        .max(app.bar_h() + 6.0)
        .min((vh - card_h - 6.0).max(app.bar_h() + 6.0));

    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Start)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom,
            left,
        })
        .into()
}

/// 托盘右端两个格的**中心 x**：(电池图标, 时间格)。
/// 从右边沿直接往里算，不经过 tray_icon_cx —— 电池详情和日历浮层都要按这里锚定。
/// 它自己与 tray_icon_cx / build_shell_icons 用的是同一套常量与同一累加顺序，
/// 所以三处结果天然一致；改托盘顺序时**这三处一起改**。
fn tray_right_cx(app: &App) -> (f32, f32) {
    let (vw, _) = app.view_size();
    let m = app.bar_m();
    let x_bat = vw - m.pad_x() - m.w_icon() / 2.0;
    let x_time = x_bat - m.w_icon() / 2.0 - m.gap() - m.w_time() / 2.0;
    (x_bat, x_time)
}

/// 秒数 → 「2 小时 05 分」/「48 分钟」
fn dur_text(sec: u32) -> String {
    let h = sec / 3600;
    let m = (sec % 3600) / 60;
    if h > 0 {
        format!("{} 小时 {} 分", h, m)
    } else {
        format!("{} 分钟", m.max(1))
    }
}

fn kv_row<'a>(k: &'static str, v: String) -> Element<'a, Message> {
    row![
        text(k)
            .size(11)
            .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
        horizontal_space(),
        text(v)
            .size(11)
            .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
    ]
    .width(Length::Fill)
    .align_y(Alignment::Center)
    .into()
}

/** 电池详情浮层：点托盘电池图标弹出。
 *  用户定稿：托盘只留电池图标、**不再显示 "77%" 文字**，电量等信息改成点图标看。
 *  数据全部来自 GetSystemPowerStatus 的真实上报值；系统说「不知道」就写「未上报」，
 *  不拿 100% 冒充真值（旧实现里 percent 未知时硬填 100，属于报假数据）。 */
fn battery_popup(app: &App) -> Element<'_, Message> {
    let b = crate::sys::battery();
    let acc = accent(app).color;

    let state = if !b.present {
        "未检测到电池".to_string()
    } else if b.charging {
        "正在充电".to_string()
    } else if b.ac {
        "已接通电源".to_string()
    } else {
        "使用电池".to_string()
    };

    let head = row![
        text("电池")
            .size(13)
            .font(yahei(iced::font::Weight::Bold))
            .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        horizontal_space(),
        text(state)
            .size(11)
            .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
    ]
    .width(Length::Fixed(BATT_POPUP_W - 24.0))
    .align_y(Alignment::Center);

    let mut col = column![head].spacing(0.0).width(Length::Fill);

    if b.present {
        col = col.push(
            container(
                text(if b.percent_known {
                    format!("{}%", b.percent)
                } else {
                    "电量未知".to_string()
                })
                .size(24)
                .font(yahei(iced::font::Weight::Bold))
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
            )
            .padding(iced::Padding { top: 10.0, right: 0.0, bottom: 8.0, left: 0.0 })
            .width(Length::Fill),
        );

        // 电量条：底槽 + 按百分比填充（低电量橙、严重不足红）
        let bar_w = BATT_POPUP_W - 24.0;
        let fill = if b.percent_known {
            (b.percent as f32 / 100.0).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let fill_c = if b.critical {
            Color::from_rgb(0.87, 0.24, 0.24)
        } else if b.low {
            Color::from_rgb(0.94, 0.62, 0.16)
        } else {
            acc
        };
        let bar = container(
            container(Space::new(Length::Fixed(bar_w * fill), Length::Fixed(8.0))).style(move |_| {
                CtStyle {
                    background: Some(fill_c.into()),
                    border: Border { radius: 4.0.into(), ..Default::default() },
                    ..Default::default()
                }
            }),
        )
        .width(Length::Fixed(bar_w))
        .height(Length::Fixed(8.0))
        .align_x(Alignment::Start)
        .style(|_| CtStyle {
            background: Some(C_TRACK.into()),
            border: Border { radius: 4.0.into(), ..Default::default() },
            ..Default::default()
        });
        col = col.push(bar);
        col = col.push(container(Space::new(Length::Fill, Length::Fixed(10.0))));

        let power = if b.ac { "已接通交流电" } else { "仅使用电池" };
        let remain = match (b.charging, b.full_time, b.life_time) {
            (true, Some(t), _) => format!("还需 {} 充满", dur_text(t)),
            (true, None, _) => "充电中（充满时间未上报）".to_string(),
            (false, _, Some(t)) => format!("约可用 {}", dur_text(t)),
            (false, _, None) => "系统未上报剩余时间".to_string(),
        };
        let health = if b.critical {
            "电量严重不足"
        } else if b.low {
            "电量低"
        } else {
            "正常"
        };

        col = col.push(kv_row("电源", power.to_string()));
        col = col.push(container(Space::new(Length::Fill, Length::Fixed(4.0))));
        col = col.push(kv_row("剩余", remain));
        col = col.push(container(Space::new(Length::Fill, Length::Fixed(4.0))));
        col = col.push(kv_row("电池状态", health.to_string()));
    } else {
        col = col.push(
            container(
                text("本机没有系统可识别的电池")
                    .size(11)
                    .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
            )
            .padding(iced::Padding { top: 10.0, right: 0.0, bottom: 2.0, left: 0.0 })
            .width(Length::Fill),
        );
        col = col.push(kv_row(
            "电源",
            if b.ac { "已接通交流电" } else { "未接通交流电" }.to_string(),
        ));
    }

    let card = container(col)
        .padding(12)
        .width(Length::Fixed(BATT_POPUP_W))
        .style(card_style());

    let (vw, _) = app.view_size();
    let (x_bat, _) = tray_right_cx(app);
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: anchor_right(vw, x_bat, BATT_POPUP_W),
            bottom: app.bar_h() + 6.0,
            left: 0.0,
        })
        .into()
}

/// 日历里的一天：上面日期数字（今天套圆底），下面一行农历 / 节气 / 节日。
fn cal_day_cell<'a>(
    cell: crate::calendar::Cell,
    today: (i32, u32, u32),
    acc: Color,
) -> Element<'a, Message> {
    let is_today = (cell.y, cell.m, cell.d) == today;
    let num_c = if is_today {
        Color::WHITE
    } else if cell.in_month {
        C_TEXT
    } else {
        C_FAINT
    };
    let sub_c = if is_today {
        acc
    } else if cell.in_month {
        C_SUB
    } else {
        C_FAINT
    };

    let num = text(format!("{}", cell.d))
        .size(12)
        .font(yahei(if is_today {
            iced::font::Weight::Bold
        } else {
            iced::font::Weight::Normal
        }))
        .style(move |_| TxStyle { color: Some(num_c), ..Default::default() });

    let mut num_box = container(num)
        .width(Length::Fixed(22.0))
        .height(Length::Fixed(22.0))
        .align_x(Alignment::Center)
        .align_y(Alignment::Center);
    if is_today {
        num_box = num_box.style(move |_| CtStyle {
            background: Some(acc.into()),
            border: Border { radius: 11.0.into(), ..Default::default() },
            ..Default::default()
        });
    }

    let label = crate::calendar::cell_label(cell.y, cell.m, cell.d);

    column![
        num_box,
        text(label)
            .size(9.0)
            .style(move |_| TxStyle { color: Some(sub_c), ..Default::default() }),
    ]
    .width(Length::Fixed(CAL_CELL_W))
    .height(Length::Fixed(CAL_CELL_H))
    .spacing(0.0)
    .align_x(Alignment::Center)
    .into()
}

/** 日历浮层：点托盘时钟弹出（Win10 风格，只做日历本身）。
 *  · 头部两行：「12月7日, 星期一」+「十月廿九 大雪」
 *  · 月份导航：`<` 2026年12月 `>`（点中间的月份名 → 回到本月）
 *  · 周六列起，6 行日期格，每格下面是农历日 / 节气 / 节日，今天套圆底
 *  农历与节气全在本机算（calendar.rs + lunar_table.rs），不联网、不读系统设置。
 *  截图底部那条「－ 30 分钟 ＋ 开始专注」是 Win10 专注助手，用户明确不做。 */
fn calendar_popup(app: &App) -> Element<'_, Message> {
    let acc = accent(app).color;
    // sys::now() 给的是 u16 七元组，calendar 内部统一用 i32/u32，这里一次性转好
    let (ty, tm, td, _, _, _, _) = crate::sys::now();
    let today = (ty as i32, tm as u32, td as u32);
    let (vy, vm) = app.cal_ym.unwrap_or((ty as i32, tm as u32));

    // 头部：看的是本月 → 显示今天；翻到别的月 → 显示该月 1 号
    let head_day: u32 = if (vy, vm) == (ty as i32, tm as u32) { td as u32 } else { 1 };

    // weekday_mon0 是「周一为 0」，sys::WEEK 是「周日为 0」，+1 再取模对齐
    let w = (crate::calendar::weekday_mon0(vy, vm, head_day) as usize + 1) % 7;
    let l1 = format!("{}月{}日, 星期{}", vm, head_day, crate::sys::WEEK[w]);
    let l2 = crate::calendar::lunar_line(vy, vm, head_day);

    let nav_btn = |s: &'static str, msg: Message| -> Element<'_, Message> {
        button(btn_center(
            text(s)
                .size(10)
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        ))
        .on_press(msg)
        .width(Length::Fixed(26.0))
        .height(Length::Fixed(22.0))
        .padding(0)
        .style(menu_btn_sel(false))
        .into()
    };

    let nav = row![
        nav_btn("<", Message::CalPrev),
        horizontal_space(),
        button(btn_center(
            text(format!("{}年{}月", vy, vm))
                .size(12)
                .font(yahei(iced::font::Weight::Bold))
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        ))
        .on_press(Message::CalToday)
        .width(Length::Fixed(120.0))
        .height(Length::Fixed(22.0))
        .padding(0)
        .style(menu_btn_sel(false)),
        horizontal_space(),
        nav_btn(">", Message::CalNext),
    ]
    .width(Length::Fixed(CAL_CELL_W * 7.0))
    .align_y(Alignment::Center);

    // 周标题（周一起）
    let mut head_row = row![].spacing(0.0);
    for s in ["一", "二", "三", "四", "五", "六", "日"] {
        head_row = head_row.push(
            container(
                text(s)
                    .size(10)
                    .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
            )
            .width(Length::Fixed(CAL_CELL_W))
            .align_x(Alignment::Center),
        );
    }

    let cells = crate::calendar::month_grid(vy, vm);
    let mut grid = column![].spacing(2.0);
    for r in 0..6 {
        let mut line = row![].spacing(0.0);
        for c in 0..7 {
            line = line.push(cal_day_cell(cells[r * 7 + c], today, acc));
        }
        grid = grid.push(line);
    }

    let body = column![
        text(l1)
            .size(14)
            .font(yahei(iced::font::Weight::Bold))
            .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        container(
            text(l2)
                .size(11)
                .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
        )
        .padding(iced::Padding { top: 2.0, right: 0.0, bottom: 8.0, left: 0.0 }),
        nav,
        container(head_row).padding(iced::Padding { top: 6.0, right: 0.0, bottom: 4.0, left: 0.0 }),
        grid,
    ]
    .spacing(0.0)
    .align_x(Alignment::Center);

    let card = container(body)
        .padding(12)
        .width(Length::Fixed(CAL_POPUP_W))
        .style(card_style());

    let (vw, _) = app.view_size();
    let (_, x_time) = tray_right_cx(app);
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: anchor_right(vw, x_time, CAL_POPUP_W),
            bottom: app.bar_h() + 6.0,
            left: 0.0,
        })
        .into()
}

/// 任务栏上的「运行中程序」按钮条：**纯图标**按钮（不显示标题文字）。
/// 左键 = 展开/最小化/置前（唯一的切换入口）；右键 = 弹出「关闭程序」菜单。
/// 图标由 build_shell_icons() 在同一坐标绘制（与托盘同一套做法）。
fn taskbar_wins(app: &App) -> Element<'_, Message> {
    let m = app.bar_m();
    let mut r = row![].spacing(m.task_btn_gap()).align_y(Alignment::Center);
    for (i, w) in app.wins.iter().enumerate() {
        // ★ 图标优先用程序的**真实 exe 图标**（sys::app_icon_rgba 从 exe 资源里提）；
        //   拿不到才退回自绘的 Icon::AppWin —— 那条路由 build_shell_icons 在
        //   同一坐标画，所以这里留一块等大占位。
        //   两种情况下内容都「铺满 + 双轴居中」，保证按钮渲染中心与图标层画的
        //   中心（wx + TASK_BTN_W/2）严格一致（画/点同源）。
        let icon = app.win_icons.get(i).and_then(|x| x.clone());
        let content: Element<'_, Message> = match icon {
            Some(h) => container(
                image(h)
                    .width(Length::Fixed(m.task_btn_icon()))
                    .height(Length::Fixed(m.task_btn_icon())),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
            None => container(Space::new(
                Length::Fixed(m.task_btn_icon()),
                Length::Fixed(m.task_btn_icon()),
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
        };
        r = r.push(
            mouse_area(
                button(content)
                    .on_press(Message::TaskbarWin(i))
                    .width(Length::Fixed(m.task_btn_w()))
                    .height(Length::Fill)
                    .padding(0)
                    .style(task_btn(w.minimized)),
            )
            .on_right_press(Message::WinMenu(i)),
        );
    }
    r.into()
}

/// 托盘图标格：只占位，图标由图标层按同一坐标画
fn tray_cell<'a>(w: f32, msg: Message, _font: f32) -> Element<'a, Message> {
    button(Space::new(Length::Fill, Length::Fill))
        .on_press(msg)
        .width(Length::Fixed(w))
        .height(Length::Fill)
        .padding(0)
        .style(tray_btn())
        .into()
}

/// 托盘文字格。`msg == Noop` 时是纯文字（时钟 / 电池% 不可点），
/// 否则包成 button（语言格点击 = 切换输入法）。
/// 字号跟随任务栏高度（高分屏上 12px 会显得又小又飘）。
fn tray_text_cell<'a>(w: f32, s: &str, msg: Message, font: f32) -> Element<'a, Message> {
    let t = text(s.to_string())
        .size(font)
        .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() });
    if matches!(msg, Message::Noop) {
        container(t)
            .width(Length::Fixed(w))
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into()
    } else {
        // 按钮内容用**铺满并双轴居中**的 container 包住：iced button 默认的内容
        // 对齐与图标层画在同一中心的其它托盘图标不一致（语言栏文字明显偏上）。
        button(
            container(t)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(msg)
        .width(Length::Fixed(w))
        .height(Length::Fill)
        .padding(0)
        .style(tray_btn())
        .into()
    }
}

/// 时钟格：两行（"下午 10:16" / "2026/12/7"），整格可点 → 弹日历。
/// 单独一个函数而不是复用 tray_text_cell，是因为两行的字号/行距要单独控：
/// 上行用标准字号（时间最常看），下行小 1.5px（日期是次要信息）。
fn tray_time_cell<'a>(
    w: f32,
    line1: &str,
    line2: &str,
    msg: Message,
    font: f32,
) -> Element<'a, Message> {
    let body = column![
        text(line1.to_string())
            .size(font)
            .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
        text(line2.to_string())
            .size((font - 1.5).max(8.0))
            .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
    ]
    .spacing(1.0)
    .align_x(Alignment::Center);

    button(
        container(body)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center),
    )
    .on_press(msg)
    .width(Length::Fixed(w))
    .height(Length::Fill)
    .padding(0)
    .style(tray_btn())
    .into()
}

/* ============================ 图标层：所有图标坐标集中在这里算 ============================ */
/* 分两张铺满整窗的 canvas（clip 自洽），只为解决「谁盖谁」：
 *   build_shell_icons —— 桌面网格图标 + 任务栏图标（垫在菜单卡片下面）
 *   build_menu_icons  —— 开始菜单行图标（盖在菜单卡片上面）                */
fn build_shell_icons(app: &App) -> Vec<IconItem> {
    let c = accent(app);
    let mut v = Vec::new();
    let (vw, vh) = app.view_size();

    /* ---- 桌面：网格，格数由空间反算，与 build_desktop 同一套 layout::desk_grid ---- */
    let items = &app.desktop;
    let grid = layout::desk_grid(vw, vh, app.bar_h(), items.len());
    for (i, it) in items.iter().enumerate() {
        if let Some((cx, cy)) = layout::cell_center(&grid, i) {
            v.push(IconItem::new(it.icon, c.color, cx, cy, grid.icon));
        }
    }

    /* ---- 任务栏 ----
     * 托盘从右往左依次是：电池%(可选) → 电池图标 → 时间 → 语言 → 网络 → 音量。
     * 每格宽度引用 theme.rs 的 TRAY_W_* 常量，与 build_taskbar 的布局完全一致；
     * 改动时只改常量表，不要在这里另写数字。 */
    let bar_h = app.bar_h();
    let m = app.bar_m();
    // 栏体上方压着 1px 细线，内容区的垂直中心比整栏中心低 0.5px
    let bar_cy = vh - bar_h / 2.0 + 0.5;
    let gap = m.gap();

    // 开始按钮：平时只画强调色「田」、**不铺底**（否则「不被点击的时候还有背景色」——
    // 图标层一定渲染，铺了就一直在）。菜单打开时才加一块强调色圆角底，田转白色。
    let mut start = IconItem::new(
        Icon::Start,
        if app.start_open { Color::WHITE } else { c.color },
        m.pad_x() + m.start_w() / 2.0,
        bar_cy,
        m.start_w(),
    );
    if app.start_open {
        start = start.tile(c.color);
    }
    v.push(start);

    /* ---- 运行中程序的按钮图标（纯图标按钮，无标题文字） ----
     * 横向起点与 taskbar_wins() 完全一致：开始按钮右边缘 + gap。
     * 纵向：按钮高 Fill（= 任务栏高），故中心就是 bar_cy。 */
    if !app.wins.is_empty() {
        let mut wx = m.pad_x() + m.start_w() + gap;
        for (i, _w) in app.wins.iter().enumerate() {
            // ★ 只有「拿不到真实 exe 图标」的程序才在这里画自绘的 Icon::AppWin
            //   （兜底）；有真实图标的由 taskbar_wins() 里的 image 控件显示。
            //   两种占位尺寸/居中方式一致，所以图标中心都 = wx + task_btn_w/2。
            if app.win_icons.get(i).and_then(|x| x.as_ref()).is_none() {
                v.push(IconItem::new(
                    Icon::AppWin,
                    c.color,
                    wx + m.task_btn_w() / 2.0,
                    bar_cy,
                    m.task_btn_icon(),
                ));
            }
            wx += m.task_btn_w() + m.task_btn_gap();
        }
    }

    let bat = crate::sys::battery();
    // 从任务栏右边缘开始向左累加（必须与 tray_icon_cx / build_taskbar 同序同宽）
    let mut x = vw - m.pad_x();
    let x_bat = x - m.w_icon() / 2.0; // 电池图标中心（末端没有 spacing，所以不减 gap）
    x -= m.w_icon() + gap;
    x -= m.w_time() + gap;
    x -= m.w_lang() + gap;
    let x_net = x - m.w_icon() / 2.0; // 网络图标中心
    x -= m.w_icon() + gap;
    let x_vol = x - m.w_icon() / 2.0; // 音量图标中心

    // 音量（读 App 缓存：Tick 每秒同步一次，避免每帧都做 COM 调用）
    let muted = app.muted;
    v.push(IconItem::new(
        if muted { Icon::VolumeMute } else { Icon::Volume },
        c.color,
        x_vol,
        bar_cy,
        m.tray_icon(),
    ));
    // 网络（同上，读 Tick 缓存）
    let net_ok = app.net_ok;
    v.push(IconItem::new(
        if net_ok { Icon::Net } else { Icon::NetOff },
        c.color,
        x_net,
        bar_cy,
        m.tray_icon(),
    ));
    // 电池
    v.push(IconItem::new(
        if bat.present && bat.percent <= 20 { Icon::BatteryLow } else { Icon::Battery },
        c.color,
        x_bat,
        bar_cy,
        m.tray_icon(),
    ));

    v
}

/* ---- 开始菜单行图标（只在菜单打开时画，且画在卡片之上） ----
 * 横向：浮层左pad + row左pad + col pad + 按钮内row左pad + 图标半宽
 * 纵向：卡片底 - 卡片高 + col pad + 头部高 + 行高/2，逐行递增
 * 这些常量必须与 menu_overlay / build_menu_panel / start_menu_panel 的
 * padding / spacing 严格一致，改动时四处同步。 */
fn build_menu_icons(app: &App) -> Vec<IconItem> {
    let mut v = Vec::new();
    if !start_visible(app) {
        return v; // 主题菜单的色块是普通 container，不走 canvas
    }
    let c = accent(app);
    let fade = ease_out_cubic(app.start_anim_p);
    let (_, vh) = app.view_size();
    let bar_h = app.bar_h();
    let items = tools::start_items();

    // 卡片外有一圈 MENU_SHADOW 的投影垫底，所以卡片的左上角 / 底边都要把这段扣掉
    let card_left = MENU_OVERLAY_PAD + 12.0 + MENU_SHADOW;
    // 与三列卡片共用同一高度公式，左列图标仍逐行精确对齐。
    let card_h = start_menu_height(app);
    let card_bottom = vh - (bar_h + 6.0) - 10.0 - MENU_SHADOW + menu_slide(app);
    let card_top = card_bottom - card_h;
    // 英雄栏横跨卡片顶部，下面才是轨道 + 两列列表
    let content_top = card_top + MENU_HERO_H + 1.0;

    // 左列：强调色轨道上的图标，水平居中。
    // 悬停那一项被白色伸展胶囊覆盖 → 图标改画成深强调色（白底上可见）；其余白色。
    let rail_cx = card_left + MENU_RAIL_W / 2.0;
    let first_cy = content_top + MENU_RAIL_PAD + MENU_RAIL_TOP_GAP + MENU_RAIL_ROW_H / 2.0;

    // 关机 / 重启贴底：最后一个按钮底边 = 卡片底 - MENU_RAIL_PAD，往上按行高数
    let n = items.len();
    let bottom_top = card_bottom - MENU_RAIL_PAD - MENU_RAIL_ROW_H; // 最后一行按钮的顶边
    let split = n.saturating_sub(2); // 后两项（关机/重启）走底部

    for (i, (icon, _, _)) in items.iter().enumerate() {
        let cy = if i < split {
            first_cy + i as f32 * (MENU_RAIL_ROW_H + 2.0)
        } else {
            let j = (n - 1 - i) as f32; // 0 = 最后一个
            bottom_top - j * (MENU_RAIL_ROW_H + 2.0) + MENU_RAIL_ROW_H / 2.0
        };
        v.push(IconItem::new(*icon, with_a(c.color, fade), rail_cx, cy, MENU_ICON));
    }

    /* ---- 分类列行首图标（无列头，直接列表）----
     * 坐标与 category_panel 布局严格同源：
     *   分类列左缘 = card_left + MENU_RAIL_W
     *   列 padding top MENU_LIST_PAD_Y；行 i 顶边 = content_top + MENU_LIST_PAD_Y + i * 行高
     *   行内：左 padding (MENU_COL_PAD + MENU_ROW_PAD) → 图标
     * 颜色跟随行状态：选中行是深强调色实心块 → 图标白色；其余次要文字灰。 */
    let panel_x = card_left + MENU_RAIL_W + 1.0;
    let icon_cx = panel_x + MENU_COL_PAD + MENU_ROW_PAD + MENU_CAT_ICON / 2.0;
    let rows_top = content_top + MENU_LIST_PAD_Y;
    for (i, group) in app.tool_groups.iter().enumerate() {
        let sel = app.tool_cat == Some(i);
        let cy = rows_top
            + i as f32 * (MENU_CAT_ROW_H + MENU_ROW_GAP)
            + MENU_CAT_ROW_H / 2.0;
        v.push(IconItem::new(
            crate::icons::icon_for_category(&group.name),
            with_a(if sel { Color::WHITE } else { c.color }, fade),
            icon_cx,
            cy,
            MENU_CAT_ICON,
        ));
    }
    v
}
/* ============================ 菜单浮层 ============================ */
fn menu_overlay(app: &App) -> Element<'_, Message> {
    let card = mouse_area(build_menu_panel(app)).on_press(Message::CloseMenus);
    container(card)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Start)
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: 0.0,
            bottom: app.bar_h() + (6.0),
            left: (MENU_OVERLAY_PAD),
        })
        .into()
}

fn build_menu_panel(app: &App) -> Element<'_, Message> {
    let mut r = row![]
        .spacing((10.0))
        .align_y(Alignment::End)
        .padding(iced::Padding {
            top: 0.0,
            right: (12.0),
            bottom: (10.0),
            left: (12.0),
        });
    if start_visible(app) {
        r = r.push(menu_shadow(start_menu_panel(app)));
    }
    if app.theme_menu_open {
        r = r.push(menu_shadow(theme_menu_panel(app)));
    }
    r.into()
}

/// 给开始菜单卡片垫一圈 4px 的柔和投影（tiny-skia 下 blur shadow 会糊掉整张卡片，
/// 所以用一圈低透明度圆角底模拟 elevation）。几何上会让卡片整体内缩 MENU_SHADOW，
/// build_menu_icons 的坐标已同步扣掉这部分。
fn menu_shadow<'a>(card: Element<'a, Message>) -> Element<'a, Message> {
    // 不再包灰色垫底层，直接返回卡片（保持函数签名，调用处无需改动）
    card
}

/* ============================ SlideBox：平移 / 裁剪包装控件 ============================
 * iced 的 container 一旦指定宽度就会把子控件的可用宽度一起压窄（Fixed 会被钳制、文字会重排换行）。
 * 开始菜单做「宽度平滑变化」时，右侧工具列需要按最终宽度排版、只把超出部分裁掉，
 * 所以写一个不传递尺寸约束的包装控件：子内容按无约束尺寸排版，再整体位移 (dx, dy)，
 * 可选裁剪到自身 bounds（clip=true）。自身布局尺寸固定为 (w, h)。
 * 事件 / 悬停 / 绘制全部转发给子内容；clip 时自身范围外的指针事件不转发。 */
struct SlideBox<'a> {
    w: f32,
    h: f32,
    dx: f32,
    dy: f32,
    clip: bool,
    content: Element<'a, Message>,
}

fn slide_box<'a>(
    w: f32,
    h: f32,
    dx: f32,
    dy: f32,
    clip: bool,
    content: impl Into<Element<'a, Message>>,
) -> Element<'a, Message> {
    Element::new(SlideBox { w, h, dx, dy, clip, content: content.into() })
}

impl<'a> Widget<Message, Theme, iced::Renderer> for SlideBox<'a> {
    fn tag(&self) -> widget::tree::Tag {
        self.content.as_widget().tag()
    }
    fn state(&self) -> widget::tree::State {
        self.content.as_widget().state()
    }
    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }
    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree)
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(self.w), Length::Fixed(self.h))
    }
    fn layout(&self, tree: &mut Tree, renderer: &iced::Renderer, _limits: &Limits) -> Node {
        // 给子内容足够宽的可用空间（不与外部动画宽度挂钩），保证工具列始终按最终宽度排版
        let big = Limits::new(Size::ZERO, Size::new(8192.0, 8192.0));
        let child = self.content.as_widget().layout(tree, renderer, &big);
        let child = child.move_to(Point::new(self.dx, self.dy));
        Node::with_children(Size::new(self.w, self.h), vec![child])
    }
    fn operate(&self, state: &mut Tree, layout: Layout<'_>, renderer: &iced::Renderer, operation: &mut dyn Operation) {
        if let Some(child) = layout.children().next() {
            self.content.as_widget().operate(state, child, renderer, operation);
        }
    }
    fn on_event(
        &mut self,
        state: &mut Tree,
        event: Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &iced::Renderer,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        viewport: &Rectangle,
    ) -> iced::event::Status {
        let Some(child) = layout.children().next() else {
            return iced::event::Status::Ignored;
        };
        let cursor = if self.clip && !cursor.is_over(layout.bounds()) {
            mouse::Cursor::Unavailable
        } else {
            cursor
        };
        self.content.as_widget_mut().on_event(state, event, child, cursor, renderer, clipboard, shell, viewport)
    }
    fn mouse_interaction(
        &self,
        state: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &iced::Renderer,
    ) -> mouse::Interaction {
        let Some(child) = layout.children().next() else {
            return mouse::Interaction::None;
        };
        if self.clip && !cursor.is_over(layout.bounds()) {
            return mouse::Interaction::None;
        }
        self.content.as_widget().mouse_interaction(state, child, cursor, viewport, renderer)
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut iced::Renderer,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        let Some(child) = layout.children().next() else {
            return;
        };
        if self.clip {
            renderer.with_layer(layout.bounds(), |r| {
                self.content.as_widget().draw(tree, r, theme, style, child, cursor, viewport);
            });
        } else {
            self.content.as_widget().draw(tree, renderer, theme, style, child, cursor, viewport);
        }
    }
}

/// 给颜色乘上淡入透明度。
fn with_a(c: Color, a: f32) -> Color {
    Color { a: c.a * a.clamp(0.0, 1.0), ..c }
}

/// EaseOutCubic：起步快、收尾稳。
fn ease_out_cubic(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    1.0 - (1.0 - x).powi(3)
}

/// 开始菜单是否可见（打开中 / 打开 / 关闭动画中）。
fn start_visible(app: &App) -> bool {
    app.start_open || app.start_anim_p > 0.002
}

/// 开始菜单整体滑入偏移（0 = 完全展开，h = 完全在下方不可见）。
fn menu_slide(app: &App) -> f32 {
    // 向上淡入：位移 24px（不是从整高滑上来），透明度同步 0→1
    (1.0 - ease_out_cubic(app.start_anim_p)) * 24.0
}

fn start_menu_height(app: &App) -> f32 {
    let (_, vh) = app.view_size();
    let cap = (vh - app.bar_h() - 28.0).max(360.0);
    let rows = app.tool_groups.len().max(6) as f32;
    let want = MENU_HERO_H
        + 1.0
        + MENU_LIST_PAD_Y * 2.0
        + rows * (MENU_CAT_ROW_H + MENU_ROW_GAP);
    want.clamp(440.0, (vh * 0.80).min(cap).max(440.0))
}

/// 分类列与工具列共用的列宽：两列始终等宽；屏幕窄时两列一起缩。
fn menu_col_w(app: &App) -> f32 {
    let (vw, _) = app.view_size();
    let avail = vw - MENU_OVERLAY_PAD - 34.0 - MENU_RAIL_W;
    (avail * 0.5).clamp(210.0, MENU_TOOLS_W.min(MENU_CAT_W))
}

fn menu_divider() -> Element<'static, Message> {
    menu_divider_a(1.0)
}

fn menu_divider_a(a: f32) -> Element<'static, Message> {
    container(Space::new(Length::Fixed(1.0), Length::Fill))
        .width(Length::Fixed(1.0))
        .height(Length::Fill)
        .style(move |_| CtStyle {
            background: Some(with_a(C_MENU_LINE, a).into()),
            ..Default::default()
        })
        .into()
}

/// 细分隔线（标题下 / 选中颜色上方的 1px 线）。
fn menu_head_line() -> Element<'static, Message> {
    menu_head_line_a(1.0)
}

fn menu_head_line_a(a: f32) -> Element<'static, Message> {
    container(Space::new(Length::Fill, Length::Fixed(1.0)))
        .width(Length::Fill)
        .height(Length::Fixed(1.0))
        .style(move |_| CtStyle {
            background: Some(with_a(C_MENU_LINE, a).into()),
            ..Default::default()
        })
        .into()
}

fn total_tools(app: &App) -> usize {
    if app.tool_total > 0 {
        app.tool_total
    } else {
        app.tool_groups.iter().map(|g| g.apps.len()).sum()
    }
}

fn start_menu_panel(app: &App) -> Element<'_, Message> {
    let h = start_menu_height(app);
    // 顶部品牌栏 + 下方 1px 分隔线
    let body_h = h - MENU_HERO_H - 1.0;
    // 整体淡入透明度（与向上位移同步 0→1）
    let fade = ease_out_cubic(app.start_anim_p);

    /* ---- 整体纯白 + 细线分割：顶部品牌栏（白底，深绿字标）---- */
    // PE Logo（D:\竹影清风PE\ZYWLOGO.ico → 128×128 RGBA）与品牌字标
    // 「竹影清风PE维护系统」（斜体 Black/Medium 混排，深绿渐变，1068×128 RGBA 位图）
    const LOGO_RGBA: &[u8] = include_bytes!("../res/logo_128.rgba");
    const WORDMARK_RGBA: &[u8] = include_bytes!("../res/wordmark.rgba");
    // 顶部 Logo 动画：随菜单展开淡入 + 持续轻微呼吸缩放（31 → 33.2px，周期 2.6s）
    let ap = app.start_anim_p.clamp(0.0, 1.0);
    let logo_alpha = ((ap - 0.10) / 0.60).clamp(0.0, 1.0) * fade;
    let breath = ((app.logo_t * std::f32::consts::TAU / 2.6).sin() * 0.5 + 0.5).clamp(0.0, 1.0);
    let logo_sz = 31.0 + 2.2 * breath;
    let wm_alpha = ((ap - 0.30) / 0.70).clamp(0.0, 1.0) * fade;
    let logo = image(iced::widget::image::Handle::from_rgba(
        128,
        128,
        LOGO_RGBA.to_vec(),
    ))
    .width(Length::Fixed(logo_sz))
    .height(Length::Fixed(logo_sz))
    .opacity(logo_alpha);
    let wordmark = image(iced::widget::image::Handle::from_rgba(
        1068,
        128,
        WORDMARK_RGBA.to_vec(),
    ))
    .width(Length::Fixed(183.6))
    .height(Length::Fixed(22.0))
    .opacity(wm_alpha);

    let hero = container(
        row![logo, wordmark]
            .spacing(4.0 + 4.0 * ease_out_cubic(app.start_anim_p))
            .align_y(Alignment::Center),
    )
    .width(Length::Fill)
    .height(Length::Fixed(MENU_HERO_H))
    .padding(iced::Padding {
        top: 0.0,
        right: 0.0,
        bottom: 0.0,
        left: MENU_ROW_PAD,
    })
    .align_x(Alignment::Start)
    .align_y(Alignment::Center);

    let header = column![hero, menu_head_line_a(fade)].spacing(0).width(Length::Fill);

    /* ---- 左列：白色图标轨道（右侧一条 1px 竖线与分类列分割）----
     * 上：切换主题 / 刷新系统；下：关机 / 重启（Fill 顶到底部，电源组单独分隔）。
     * 悬停时按钮本身横向伸展成白色胶囊显示完整名称（见 rail_pill 浮层 + 图标层）。 */
    let items = tools::start_items();
    let mut rail_col = column![]
        .spacing(2.0)
        .padding(MENU_RAIL_PAD)
        .width(Length::Fixed(MENU_RAIL_W))
        .height(Length::Fill);

    rail_col = rail_col.push(Space::new(Length::Fill, Length::Fixed(MENU_RAIL_TOP_GAP)));

    for (i, &(_, _name, action)) in items.iter().enumerate() {
        if i == items.len().saturating_sub(2) {
            rail_col = rail_col.push(Space::new(Length::Fill, Length::Fill));
            rail_col = rail_col.push(
                container(Space::new(Length::Fixed(24.0), Length::Fixed(1.0)))
                    .width(Length::Fill)
                    .height(Length::Fixed(1.0))
                    .align_x(Alignment::Center)
                    .style(|_| CtStyle {
                        background: Some(C_MENU_LINE.into()),
                        ..Default::default()
                    }),
            );
            rail_col = rail_col.push(Space::new(Length::Fill, Length::Fixed(8.0)));
        }
        let placeholder = Space::new(Length::Fixed(MENU_ICON), Length::Fixed(MENU_ICON));
        let btn = button(
            container(placeholder)
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(Alignment::Center)
                .align_y(Alignment::Center),
        )
        .on_press(Message::Launch(action))
        .width(Length::Fixed(MENU_RAIL_W - MENU_RAIL_PAD * 2.0))
        .height(Length::Fixed(MENU_RAIL_ROW_H))
        .padding(0)
        .style(rail_btn());
        rail_col = rail_col.push(
            mouse_area(btn)
                .on_enter(Message::RailHover(i))
                .on_exit(Message::RailLeave(i)),
        );
    }

    let rail = container(rail_col)
        .width(Length::Fixed(MENU_RAIL_W))
        .height(Length::Fill);
    // 展开/收起只跟随鼠标悬停/离开那个按钮本身（见上方每个按钮的 mouse_area）

    // 右侧区域：分类列常驻；二级工具列宽度随 tool_anim_p 从 0 平滑展开到 1+col_w。
    // 工具列内容按最终宽度排版（SlideBox 不压缩子内容），只按动画宽度裁剪可见部分，
    // 避免宽度动画期间文字重排/换行。卡片宽度 total_w 每帧变化 → 顶部 Logo 自动居中跟随。
    let mut right = row![].spacing(0).width(Length::Fill).height(Length::Fill);
    let col_w = menu_col_w(app);
    let sec_full = 1.0 + col_w;
    let sec_w = sec_full * ease_out_cubic(app.tool_anim_p);
    right = right.push(category_panel(app, body_h, fade));
    if let Some(cat) = app.tool_anim_cat {
        if sec_w > 0.5 {
            let content = row![menu_divider_a(fade), tool_list_panel(app, cat, body_h, fade)]
                .spacing(0)
                .width(Length::Fixed(sec_full))
                .height(Length::Fixed(body_h));
            right = right.push(slide_box(sec_w, body_h, 0.0, 0.0, true, content));
        }
    }
    let total_w = MENU_RAIL_W + 1.0 + col_w + sec_w;
    let right_area = mouse_area(right).on_exit(Message::ToolAreaLeave);

    let body = row![rail, menu_divider_a(fade), right_area]
        .spacing(0)
        .width(Length::Fill)
        .height(Length::Fixed(body_h));

    let card = container(column![header, body].spacing(0))
        .width(Length::Fixed(total_w))
        .height(Length::Fixed(h))
        .style(start_card_style_a(fade));

    // 打开/关闭：整卡向上淡入 / 向下淡出（SlideBox 平移 24px，不压缩内容）
    let slide = menu_slide(app);
    slide_box(total_w, h, 0.0, slide, false, card)
}

/// 开始菜单卡片：4px 圆角、1px 描边、纯白底（无阴影）。
fn start_card_style() -> impl Fn(&Theme) -> CtStyle {
    start_card_style_a(1.0)
}

fn start_card_style_a(a: f32) -> impl Fn(&Theme) -> CtStyle {
    move |_t| CtStyle {
        background: Some(with_a(C_MENU, a).into()),
        border: Border { radius: 8.0.into(), width: 1.0, color: with_a(C_MENU_LINE, a) },
        ..Default::default()
    }
}

/// 分类列：无列头（全局英雄栏已写「所有工具」），直接从分类行开始。
/// 选中行 = 深强调色实心圆角块 + 白字白图标（现在就是「当前类」的强调色状态），
/// 悬停/按下是中性浅灰；未选中行白底黑字。
fn category_panel(app: &App, h: f32, a: f32) -> Element<'_, Message> {
    let acc = accent(app);
    let mut list = column![].spacing(MENU_ROW_GAP).width(Length::Fill);

    for (i, group) in app.tool_groups.iter().enumerate() {
        let sel = app.tool_cat == Some(i);

        let label = row![
            // 图标占位：图标本体由 canvas 层（build_menu_icons）画在完全相同的位置
            Space::new(Length::Fixed(MENU_CAT_ICON), Length::Fixed(MENU_CAT_ICON)),
            text(group.name.clone()).size(15).style(move |_| TxStyle {
                color: Some(with_a(if sel { Color::WHITE } else { acc.color }, a)),
                ..Default::default()
            }),
        ]
        .spacing(MENU_CAT_ICON_GAP)
        .align_y(Alignment::Center);

        let content = container(
            row![label]
                .align_y(Alignment::Center)
                .padding([0.0, MENU_ROW_PAD]),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Center);

        let btn = button(content)
            .on_press(Message::ToolCatPick(i))
            .width(Length::Fill)
            .height(Length::Fixed(MENU_CAT_ROW_H))
            .padding(0)
            .style(cat_btn_sel(sel, with_a(acc.color, a), with_a(mix_white(acc.color, 0.22), a)));

        // 悬停即展开，不需要先点一下。
        list = list.push(mouse_area(btn).on_enter(Message::ToolCatHover(i)));
    }

    column![list]
        .spacing(0)
        .padding(iced::Padding {
            top: MENU_LIST_PAD_Y,
            right: MENU_COL_PAD,
            bottom: MENU_LIST_PAD_Y,
            left: MENU_COL_PAD,
        })
        .width(Length::Fixed(menu_col_w(app)))
        .height(Length::Fixed(h))
        .into()
}

/// 工具列专用的细滚动条（4px 圆头滑块 + 10px 轨道，Win11 风格）。
fn menu_scroll_style() -> impl Fn(&Theme, scrollable::Status) -> scrollable::Style {
    move |_t, s| {
        let thumb = match s {
            scrollable::Status::Hovered { .. } | scrollable::Status::Dragged { .. } => {
                Color::from_rgba(0.0, 0.0, 0.0, 0.42)
            }
            _ => Color::from_rgba(0.0, 0.0, 0.0, 0.24),
        };
        let rail = scrollable::Rail {
            background: None,
            border: Border::default(),
            scroller: scrollable::Scroller {
                color: thumb,
                border: Border {
                    radius: 2.0.into(),
                    ..Default::default()
                },
            },
        };
        scrollable::Style {
            container: CtStyle::default(),
            vertical_rail: rail,
            horizontal_rail: rail,
            gap: None,
        }
    }
}

/// 当前分类的软件列表：16px 加粗分类名 + 数量（40px 小标题），下面细分隔线 + 52px 行高列表。
fn tool_list_panel(app: &App, cat: usize, h: f32, a: f32) -> Element<'_, Message> {
    let group = app.tool_groups.get(cat);


    let body: Element<'_, Message> = match group {
        Some(g) if !g.apps.is_empty() => {
            let mut list = column![].spacing(MENU_ROW_GAP).width(Length::Fill);
            for (i, tool) in g.apps.iter().enumerate() {
                let icon_view: Element<'_, Message> = if let Some(handle) = &tool.icon {
                    container(
                        image(handle.clone())
                            .width(Length::Fixed(MENU_TOOL_ICON))
                            .height(Length::Fixed(MENU_TOOL_ICON))
                            .opacity(a),
                    )
                    .width(Length::Fixed(MENU_TOOL_ICON))
                    .height(Length::Fixed(MENU_TOOL_ICON))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .into()
                } else {
                    // 极少数程序无图标时，用名称首字兜底，不依赖系统图标字体。
                    let initial = tool.name.chars().next().unwrap_or('?').to_string();
                    container(text(initial).size(14).style(move |_| TxStyle {
                        color: Some(with_a(C_SUB, a)),
                        ..Default::default()
                    }))
                    .width(Length::Fixed(MENU_TOOL_ICON))
                    .height(Length::Fixed(MENU_TOOL_ICON))
                    .align_x(Alignment::Center)
                    .align_y(Alignment::Center)
                    .into()
                };

                let content = container(
                    row![
                        icon_view,
                        text(tool.name.clone()).size(15).style(move |_| TxStyle {
                            color: Some(with_a(C_TEXT, a)),
                            ..Default::default()
                        }),
                    ]
                    .spacing(MENU_CAT_ICON_GAP)
                    .align_y(Alignment::Center)
                    .padding([0.0, MENU_ROW_PAD]),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(Alignment::Center);

                let item = button(content)
                    .on_press(Message::LaunchTool(cat, i))
                    .width(Length::Fill)
                    .height(Length::Fixed(MENU_TOOL_ROW_H))
                    .padding(0)
                    .style(menu_btn());
                list = list.push(item);
            }
            scrollable(list)
                .width(Length::Fill)
                .height(Length::Fill)
                .direction(scrollable::Direction::Vertical(
                    scrollable::Scrollbar::new()
                        .width(10.0)
                        .scroller_width(4.0)
                        .margin(3.0),
                ))
                .style(menu_scroll_style())
                .into()
        }
        _ => container(
            text(app.tool_list_status.clone())
                .size(13)
                .style(move |_| TxStyle {
                    color: Some(with_a(C_SUB, a)),
                    ..Default::default()
                }),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Center)
        .align_y(Alignment::Center)
        .into(),
    };

    let panel = column![body]
        .spacing(0)
        .padding(iced::Padding {
            top: MENU_LIST_PAD_Y,
            right: MENU_COL_PAD,
            bottom: MENU_COL_PAD,
            left: MENU_COL_PAD,
        })
        .width(Length::Fixed(menu_col_w(app)))
        .height(Length::Fixed(h));

    panel.into()
}

/// 左列第 idx 个按钮中心点的绝对坐标（与 build_menu_icons / 胶囊共用）。
fn rail_icon_center(app: &App, idx: usize) -> (f32, f32) {
    let items = tools::start_items();
    let (_, vh) = app.view_size();
    let h = start_menu_height(app);
    let card_left = MENU_OVERLAY_PAD + 12.0 + MENU_SHADOW;
    let card_bottom = vh - (app.bar_h() + 6.0) - 10.0 - MENU_SHADOW + menu_slide(app);
    let card_top = card_bottom - h;
    let content_top = card_top + MENU_HERO_H + 1.0;
    let n = items.len();
    let split = n.saturating_sub(2);
    let cy = if idx < split {
        content_top
            + MENU_RAIL_PAD
            + MENU_RAIL_TOP_GAP
            + MENU_RAIL_ROW_H / 2.0
            + idx as f32 * (MENU_RAIL_ROW_H + 2.0)
    } else {
        let j = (n - 1 - idx) as f32;
        card_bottom - MENU_RAIL_PAD - MENU_RAIL_ROW_H / 2.0 - j * (MENU_RAIL_ROW_H + 2.0)
    };
    (card_left + MENU_RAIL_W / 2.0, cy)
}

/// 当前正在显示（含收起动画中）的轨道按钮和进度。
fn rail_active(app: &App) -> Option<(usize, f32)> {
    let p = app.rail_anim_p.clamp(0.0, 1.0);
    if p <= 0.001 {
        return None;
    }
    let idx = app.rail_anim_idx?;
    if idx >= tools::start_items().len() {
        return None;
    }
    Some((idx, p))
}

/// 左列图标悬停时「按钮身伸展」的白色胶囊（带宽度展开动画，最上层不透明）：
/// 宽度从按钮宽 44 平滑长到 MENU_RAIL_PILL_W；名称在接近完全展开时淡入。
fn rail_pill(app: &App) -> Option<Element<'_, Message>> {
    let (idx, p) = rail_active(app)?;
    let label = tools::start_items().get(idx)?.1;

    let (cx, cy) = rail_icon_center(app, idx);
    let left = cx - MENU_RAIL_W / 2.0 + MENU_RAIL_PAD;
    let top = cy - MENU_RAIL_ROW_H / 2.0;

    let btn_w = MENU_RAIL_W - MENU_RAIL_PAD * 2.0;
    // EaseOutCubic：起步快、收尾稳，像 Win11 胶囊平滑滑出
    let e = 1.0 - (1.0 - p).powi(3);
    let w = btn_w + (MENU_RAIL_PILL_W - btn_w) * e;
    let alpha = ((p - 0.85) / 0.15).clamp(0.0, 1.0);
    let text_color = Color { a: C_TEXT.a * alpha, ..C_TEXT };

    Some(
        container(
            container(
                row![
                    // 图标占位（深色图标由最上层 canvas 画在胶囊上）
                    Space::new(Length::Fixed(32.0), Length::Fixed(MENU_ICON)),
                    text(label.to_string()).size(14).style(move |_| TxStyle {
                        color: Some(text_color),
                        ..Default::default()
                    }),
                ]
                .spacing(12.0)
                .align_y(Alignment::Center)
                .padding(iced::Padding {
                    top: 0.0,
                    right: 12.0,
                    bottom: 0.0,
                    left: 6.0,
                }),
            )
            .width(Length::Fixed(w))
            .height(Length::Fixed(MENU_RAIL_ROW_H))
            .clip(true)
            .align_y(Alignment::Center)
            .style(|_| CtStyle {
                background: Some(Color::WHITE.into()),
                border: Border {
                    radius: 3.0.into(),
                    width: 1.0,
                    color: C_MENU_LINE,
                },
                ..Default::default()
            }),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::Start)
        .align_y(Alignment::Start)
        .padding(iced::Padding {
            top,
            right: 0.0,
            bottom: 0.0,
            left,
        })
        .into(),
    )
}

/// 胶囊上的图标：覆盖在胶囊最上层，用深强调色（白底可见）。
fn rail_pill_icon(app: &App) -> Option<Element<'_, Message>> {
    let (idx, _) = rail_active(app)?;
    let (icon, _, _) = tools::start_items().get(idx)?;
    let (cx, cy) = rail_icon_center(app, idx);
    let main = accent(app).color;
    Some(crate::icons::layer(vec![crate::icons::IconItem::new(
        *icon,
        main,
        cx,
        cy,
        MENU_ICON,
    )]))
}
fn theme_menu_panel(app: &App) -> Element<'_, Message> {
    let mut col = column![]
        .spacing(0.0)
        .padding(MENU_COL_PAD)
        .width(Length::Fixed(THEME_MENU_W));

    col = col.push(
        column![
            container(
                row![
                    text("主题颜色")
                        .size(18)
                        .font(yahei(iced::font::Weight::Bold))
                        .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
                    horizontal_space(),
                    text(format!("{} 种", ACCENTS.len()))
                        .size(12)
                        .style(|_| TxStyle { color: Some(C_FAINT), ..Default::default() }),
                ]
                .align_y(Alignment::Center)
                .padding([0.0, MENU_ROW_PAD]),
            )
            .width(Length::Fill)
            .height(Length::Fixed(56.0))
            .align_y(Alignment::Center),
            menu_head_line(),
            Space::new(Length::Fill, Length::Fixed(8.0)),
        ]
        .spacing(0)
        .width(Length::Fill),
    );

    let mut list = column![].spacing(MENU_ROW_GAP).width(Length::Fill);

    for (i, a) in ACCENTS.iter().enumerate() {
        let sel = app.accent % ACCENTS.len() == i;

        // 圆形色样；选中时外圈加 1.5px 同色圆环（中间留 2px 白，像系统颜色选择器）
        let dot = container(Space::new(Length::Fixed(20.0), Length::Fixed(20.0)))
            .width(Length::Fixed(20.0))
            .height(Length::Fixed(20.0))
            .style(move |_| CtStyle {
                background: Some(a.color.into()),
                border: Border {
                    radius: 10.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            });
        let ring: Element<'_, Message> = container(dot)
            .width(Length::Fixed(26.0))
            .height(Length::Fixed(26.0))
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .style(move |_| CtStyle {
                border: Border {
                    color: a.color,
                    width: if sel { 1.5 } else { 0.0 },
                    radius: 13.0.into(),
                    ..Default::default()
                },
                ..Default::default()
            })
            .into();

        let content = container(
            row![
                ring,
                text(a.name)
                    .size(14)
                    .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
                horizontal_space(),
                text(if sel { "使用中" } else { "" })
                    .size(11)
                    .style(move |_| TxStyle {
                        color: Some(a.color),
                        ..Default::default()
                    }),
            ]
            .spacing(10.0)
            .align_y(Alignment::Center)
            .padding([0.0, MENU_ROW_PAD]),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(Alignment::Center);

        let btn = button(content)
            .on_press(Message::ThemePick(i))
            .width(Length::Fill)
            .height(Length::Fixed(THEME_ROW_H))
            .padding(0)
            .style(theme_row_btn(sel));
        list = list.push(btn);
    }

    col = col.push(list);

    container(col).style(start_card_style()).into()
}

/// 主题面板行：选中/悬停都是中性浅灰，2px 微圆角。
fn theme_row_btn(sel: bool) -> impl Fn(&Theme, button::Status) -> BtnStyle {
    move |_t, s| {
        let r = Border {
            radius: 2.0.into(),
            ..Default::default()
        };
        let bg = match s {
            button::Status::Active | button::Status::Disabled => {
                if sel { Some(C_ROW_HOVER) } else { None }
            }
            button::Status::Hovered => Some(C_ROW_HOVER),
            button::Status::Pressed => Some(C_ROW_PRESS),
        };
        BtnStyle {
            background: bg.map(Background::from),
            border: r,
            ..Default::default()
        }
    }
}
/* ============================ 报错弹窗 ============================ */
fn popup_layer(app: &App) -> Element<'_, Message> {
    let msg = app.popup.clone().unwrap_or_default();

    let backdrop = mouse_area(
        container(Space::new(Length::Fill, Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| CtStyle {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.35))),
                ..Default::default()
            }),
    )
    .on_press(Message::PopupClose);

    let card = container(
        column![
            text("提示")
                .size(15)
                .font(yahei(iced::font::Weight::Bold))
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
            container(text(msg).size(13).style(|_| TxStyle {
                color: Some(C_SUB),
                ..Default::default()
            }))
            .width(Length::Fill),
            button(
                text("确定")
                    .size(13)
                    .style(|_| TxStyle { color: Some(Color::WHITE), ..Default::default() }),
            )
            .on_press(Message::PopupClose)
            .width(Length::Fixed(120.0))
            .padding(8)
            .style(popup_btn()),
        ]
        .spacing(14)
        .align_x(Alignment::Center),
    )
    .padding(24)
    .width(Length::Fixed(320.0))
    .style(card_style());

    stack(vec![
        backdrop.into(),
        center(card).width(Length::Fill).height(Length::Fill).into(),
    ])
    .into()
}

/* ============================ 桌面右上角常驻面板（硬件属性 + 快速换肤 + 署名） ============================
 * 纯桌面排版：**没有任何背景 / 边框 / 卡片**，只有「大图标 + 大号加粗标题」
 * 与缩进的明细行，直接浮在桌面上（对齐用户给的参考图）。
 * 结构 = 若干「组」：每组 = 一个标题行(带大图标) + 若干缩进明细行；
 * 组与组之间只用留白分隔，不画任何分隔线。
 * 图标画在 canvas 层、文字画在 iced 层，两者用同一批固定常量算坐标 → 严格对齐。 */

/// 面板的一行（决定 iced 怎么画、canvas 图标画在哪）。
struct PanelRow {
    icon: Option<Icon>, // 只有标题行带大图标，明细行缩进对齐即可
    h: f32,             // 行高
    gap_before: f32,    // 本行之前的额外留白（组间距）
    kind: PanelKind,
}

enum PanelKind {
    Head(String),     // 大图标 + 大号加粗标题
    Sub(String),      // 缩进明细行（常规灰）
    SubFaint(String), // 缩进明细行（更淡的灰，用于署名第二行）
    Theme,            // 主题色块行（缩进到明细列）
    Tool(String),     // 小工具试用行（文案 + Go→ 按钮，无大图标）
}

/// 构造面板数据（顺序即显示顺序）：CPU / 主板 / 内存 / 硬盘 / 主题 / 署名。
fn panel_rows(app: &App) -> Vec<PanelRow> {
    let info = &app.hw;
    let mut rows: Vec<PanelRow> = Vec::new();

    // 标题行（带大图标）/ 明细行（缩进）两个小构造器
    let head = |icon: Icon, text: String, gap_before: f32| PanelRow {
        icon: Some(icon),
        h: app.px(PANEL_HEAD_H),
        gap_before: app.px(gap_before),
        kind: PanelKind::Head(text),
    };
    let sub = |text: String| PanelRow {
        icon: None,
        h: app.px(PANEL_SUB_H),
        gap_before: 0.0,
        kind: PanelKind::Sub(text),
    };
    let sub_faint = |text: String| PanelRow {
        icon: None,
        h: app.px(PANEL_SUB_H),
        gap_before: 0.0,
        kind: PanelKind::SubFaint(text),
    };

    /* ---- CPU：标题 = 型号，明细 = 核心数 ---- */
    let cpu = if info.cpu_name.is_empty() {
        "—".to_string()
    } else {
        cpu_model(&info.cpu_name)
    };
    rows.push(head(Icon::Cpu, format!("处理器: {}", cpu), 0.0));
    rows.push(sub(if info.cpu_cores > 0 {
        format!("核心: {}", info.cpu_cores)
    } else {
        "核心: —".to_string()
    }));

    /* ---- 主板：标题 = 型号，明细 = 厂商 / 固件 / 启动 ---- */
    let board = if info.board_product.is_empty() {
        "—".to_string()
    } else {
        info.board_product.clone()
    };
    rows.push(head(Icon::Board, format!("主板: {}", board), PANEL_GROUP_GAP));
    if !info.board_vendor.is_empty() {
        rows.push(sub(format!("厂商: {}", info.board_vendor)));
    }
    let bios = {
        let mut p: Vec<String> = Vec::new();
        if !info.bios_version.is_empty() { p.push(info.bios_version.clone()); }
        if !info.bios_date.is_empty() { p.push(info.bios_date.clone()); }
        if p.is_empty() { "—".to_string() } else { p.join(" ") }
    };
    rows.push(sub(format!("固件: {}", bios)));
    let boot = if info.boot_mode.is_empty() { "—".to_string() } else { info.boot_mode.clone() };
    rows.push(sub(format!("启动: {}", boot)));

    /* ---- 内存：标题 = 总容量，明细 = 每条内存（插槽 / 容量 / 类型 / 频率） ---- */
    rows.push(head(
        Icon::Ram,
        format!("内存: {}", crate::hw::fmt_mem(info.mem_total)),
        PANEL_GROUP_GAP,
    ));
    if info.mem_modules.is_empty() {
        rows.push(sub("插槽: —".to_string()));
    } else {
        for m in &info.mem_modules {
            let mut s = if m.locator.is_empty() {
                "插槽: ".to_string()
            } else {
                format!("{}: ", m.locator)
            };
            if m.size_mb > 0 {
                s.push_str(&format!("{}GB", m.size_mb / 1024));
            }
            if !m.kind.is_empty() {
                s.push_str(&format!(" {}", m.kind));
            }
            if m.speed > 0 {
                s.push_str(&format!(" {}MT/s", m.speed));
            }
            rows.push(sub(s));
        }
    }

    /* ---- 硬盘：标题 = 型号，明细 = 容量 / 格式 / 类别（多块磁盘各成一组） ---- */
    if info.disks.is_empty() {
        rows.push(head(Icon::Partition, "硬盘: —".to_string(), PANEL_GROUP_GAP));
        rows.push(sub("容量: —".to_string()));
    } else {
        for (i, d) in info.disks.iter().enumerate() {
            let model = if d.model.is_empty() { "物理磁盘".to_string() } else { d.model.clone() };
            let title = if i == 0 { format!("硬盘: {}", model) } else { model };
            rows.push(head(Icon::Partition, title, PANEL_GROUP_GAP));
            let mut det = format!("容量: {}", crate::hw::fmt_disk(d.size));
            if !d.style.is_empty() {
                det.push_str(&format!("    格式: {}", d.style));
            }
            if !d.bus.is_empty() {
                det.push_str(&format!("    类别: {}", d.bus));
            }
            rows.push(sub(det));
        }
    }

    /* ---- 主题：标题 + 一排色块（点击换肤），色块行缩进到明细列 ---- */
    rows.push(head(Icon::Palette, "主题".to_string(), PANEL_GROUP_GAP));
    rows.push(PanelRow { icon: None, h: app.px(PANEL_HEAD_H), gap_before: app.px(4.0), kind: PanelKind::Theme });

    /* ---- 署名 ---- */
    rows.push(head(Icon::Sign, "竹影清风制作".to_string(), PANEL_GROUP_GAP));
    rows.push(sub_faint("FirTeam出品".to_string()));

    /* ---- 小工具：Breeze10 试用行（最下面；Go→ 后端 = Desktop.ini「Breeze10|路径」行） ---- */
    rows.push(PanelRow {
        icon: None,
        h: app.px(PANEL_HEAD_H),
        gap_before: app.px(PANEL_GROUP_GAP),
        kind: PanelKind::Tool("Breeze10！一个全新外观，超低占用，轻盈如风的Win10".to_string()),
    });

    rows
}

/// 取 CPU 型号短名：去掉 "13th Gen Intel(R) Core(TM) " 这类前缀，只留 "i5-13500H"。
fn cpu_model(s: &str) -> String {
    let after = s.split("Core(TM) ").nth(1).unwrap_or(s);
    after.trim().to_string()
}

/// 右上角整列（iced 文本层）。**不带任何背景 / 边框**，只用容器做定位。
/// 所有几何尺寸按分辨率自动缩放（app.px）—— 只有这一块随分辨率变，
/// 桌面图标 / 任务栏 / 开始菜单都固定。
fn topright_panel(app: &App) -> Element<'_, Message> {
    let c = accent(app);
    let cur = app.accent % ACCENTS.len();
    let rows = panel_rows(app);
    // 所有几何尺寸按分辨率缩放：低分辨率自动缩小，普通/高分屏 = 1.0（视图不变）
    let pw = app.px(PANEL_W);
    let pico = app.px(PANEL_ICON);
    let pgap = app.px(PANEL_ICON_GAP);
    let pcorner = app.px(PANEL_CORNER);
    let phead = app.px(PANEL_HEAD_SZ);
    let psub = app.px(PANEL_SUB_SZ);
    let psw = app.px(PANEL_SWATCH);
    let text_w = pw - pico - pgap;
    let indent = pico + pgap;

    let mut col = column![].spacing(0.0).width(Length::Fixed(pw));

    for r in &rows {
        // 组间距用显式 Space 占位（不用 padding，避免与图标层坐标算法产生歧义）
        if r.gap_before > 0.0 {
            col = col.push(Space::new(Length::Fill, Length::Fixed(r.gap_before)));
        }

        let body: Element<'_, Message> = match &r.kind {
            PanelKind::Head(s) => row![
                // 图标位置留空，由 canvas 层按同一套常量画
                Space::new(Length::Fixed(pico), Length::Fixed(pico)),
                text(s.clone())
                    .size(phead)
                    .font(yahei(iced::font::Weight::Bold))
                    .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() })
                    .width(Length::Fixed(text_w)),
            ]
            .spacing(pgap)
            .align_y(Alignment::Center)
            .into(),

            PanelKind::Sub(s) | PanelKind::SubFaint(s) => {
                let faint = matches!(&r.kind, PanelKind::SubFaint(_));
                row![
                    Space::new(Length::Fixed(indent), Length::Shrink),
                    text(s.clone())
                        .size(psub)
                        .style(move |_| TxStyle {
                            color: Some(if faint { C_FAINT } else { C_SUB }),
                            ..Default::default()
                        })
                        .width(Length::Fixed(text_w)),
                ]
                .align_y(Alignment::Center)
                .into()
            }

            PanelKind::Theme => {
                let mut sw = row![].spacing(app.px(8.0)).align_y(Alignment::Center);
                for (i, a) in ACCENTS.iter().enumerate() {
                    let swatch = container(Space::new(Length::Fixed(psw), Length::Fixed(psw)))
                        .width(Length::Fixed(psw))
                        .height(Length::Fixed(psw))
                        .style(move |_| CtStyle {
                            background: Some(a.color.into()),
                            border: Border { radius: app.px(5.0).into(), ..Default::default() },
                            ..Default::default()
                        });
                    sw = sw.push(
                        button(swatch)
                            .on_press(Message::ThemePick(i))
                            .padding(0)
                            .style(swatch_btn(cur == i, c)),
                    );
                }
                row![Space::new(Length::Fixed(indent), Length::Shrink), sw]
                    .align_y(Alignment::Center)
                    .into()
            }

            PanelKind::Tool(s) => {
                // Go 按钮：真实后端 = Desktop.ini 里「Breeze10|真实exe路径」行，
                // Breeze10 不再是桌面图标，只保留这里的 Go 入口。
                // 没配置行时走智能搜索（Action::Breeze），找不到弹窗提示。
                let go_msg = match tools::breeze_cmd() {
                    Some(cmd) => Message::LaunchLine(cmd),
                    None => Message::Launch(tools::Action::Breeze),
                };
                let go = button(
                    text("Go→")
                        .size(psub)
                        .style(|_| TxStyle { color: Some(Color::WHITE), ..Default::default() }),
                )
                .on_press(go_msg)
                .padding([4.0, 10.0])
                .style(tool_btn(c));
                row![
                    text(s.clone())
                        .size(psub)
                        .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() })
                        .width(Length::Fill),
                    go,
                ]
                .spacing(pgap)
                .align_y(Alignment::Center)
                .into()
            }
        };

        col = col.push(
            container(body)
                .width(Length::Fixed(pw))
                .height(Length::Fixed(r.h))
                .align_y(Alignment::Center),
        );
    }

    container(col)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(Alignment::End)
        .align_y(Alignment::Start)
        .padding(iced::Padding {
            top: pcorner,
            right: pcorner,
            bottom: 0.0,
            left: 0.0,
        })
        .into()
}

/// 右上角图标层（canvas）。坐标与 topright_panel 的 iced 布局严格同源：
/// 列左缘 = vw - 边距 - 列宽；标题图标中心 x = 左缘 + 图标/2；
/// 行图标中心 y = 边距 + 本行之前的全部高度(含组间距) + 本行 h/2。
/// 全部尺寸同样走 app.px() 缩放，与 iced 文本层严格对齐。
fn build_panel_icons(app: &App) -> Vec<IconItem> {
    let c = accent(app);
    let (vw, _) = app.view_size();
    let rows = panel_rows(app);
    let pw = app.px(PANEL_W);
    let pico = app.px(PANEL_ICON);
    let pcorner = app.px(PANEL_CORNER);
    let left = vw - pcorner - pw;
    let icon_cx = left + pico / 2.0;

    let mut top = 0.0_f32;
    let mut v: Vec<IconItem> = Vec::new();
    for r in &rows {
        top += r.gap_before;
        if let Some(icon) = r.icon {
            v.push(IconItem::new(
                icon,
                c.color,
                icon_cx,
                pcorner + top + r.h / 2.0,
                pico,
            ));
        }
        top += r.h;
    }
    v
}

/* 主题 + 署名 + 硬件明细都已合并进右上角 topright_panel（见上方），
 * 右下角不再有任何面板，整块都是"大图标 + 大文字"的纯桌面排版。 */

/* 主题色块按钮样式：选中时描一圈强调色，悬停/按下给浅灰底 */
fn swatch_btn(sel: bool, c: &Acc) -> impl Fn(&Theme, button::Status) -> BtnStyle {
    let ring = c.color;
    move |_t, s| {
        let border = if sel {
            Border { color: ring, width: 2.0, radius: 4.0.into(), ..Default::default() }
        } else {
            Border::default()
        };
        let bg = match s {
            button::Status::Hovered => C_HOVER,
            button::Status::Pressed => C_SEL,
            _ => Color::TRANSPARENT,
        };
        BtnStyle {
            background: Some(bg.into()),
            border,
            ..Default::default()
        }
    }
}

/* 小工具「Go→」按钮：强调色底 + 白字，悬停 / 按下微调明度 */
fn tool_btn(c: &Acc) -> impl Fn(&Theme, button::Status) -> BtnStyle {
    let bg = c.color;
    move |_t, s| {
        let b = match s {
            button::Status::Hovered => tint(bg, 0.85),
            button::Status::Pressed => tint(bg, 0.7),
            _ => bg,
        };
        BtnStyle {
            background: Some(b.into()),
            text_color: Color::WHITE,
            border: Border { radius: 4.0.into(), ..Default::default() },
            ..Default::default()
        }
    }
}

/* ============================ 样式 ============================ */
fn desk_btn() -> impl Fn(&Theme, button::Status) -> BtnStyle {
    move |_t, s| match s {
        button::Status::Active | button::Status::Disabled => BtnStyle {
            background: None,
            border: Border::default(),
            ..Default::default()
        },
        button::Status::Hovered => BtnStyle {
            background: Some(C_HOVER.into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        },
        button::Status::Pressed => BtnStyle {
            background: Some(C_SEL.into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        },
    }
}

fn bar_style(_c: &Acc) -> impl Fn(&Theme) -> CtStyle {
    // ★ 不再用强调色刷一层底：强调色随主题随机变，刷上去任务栏就成了一条
    //   彩色带，和奶油色桌面（#FBF9F6）+ 细线图标不是一家人（用户原话「样式与
    //   整个桌面风格不匹配」）。改成和桌面同族的暖灰 C_BAR，四周不描边，
    //   只在顶边加一条 1px 细线（见 build_taskbar 的 hairline），和 Win10 一致。
    move |_t| CtStyle {
        background: Some(C_BAR.into()),
        border: Border::default(),
        ..Default::default()
    }
}

fn start_btn(open: bool, c: &Acc) -> impl Fn(&Theme, button::Status) -> BtnStyle + use<'_> {
    // 背景交给图标层绘制（见 build_shell_icons 的 Icon::Start：菜单打开时才铺
    // 强调色圆角底，平时只画强调色「田」、不铺底）。
    // 这里只保留点击区，不再画背景，避免与 canvas 双重绘制 / 某些主题下不显示。
    let _ = (open, c);
    move |_t, _s| BtnStyle {
        background: None,
        border: Border::default(),
        ..Default::default()
    }
}

fn menu_btn() -> impl Fn(&Theme, button::Status) -> BtnStyle {
    // 列表行：2px 微圆角，悬停/按下都是中性浅灰（系统原生列表手感）
    let r = Border { radius: 2.0.into(), ..Default::default() };
    move |_t, s| match s {
        button::Status::Active | button::Status::Disabled => BtnStyle {
            background: None,
            border: r,
            ..Default::default()
        },
        button::Status::Hovered => BtnStyle {
            background: Some(C_ROW_HOVER.into()),
            border: r,
            ..Default::default()
        },
        button::Status::Pressed => BtnStyle {
            background: Some(C_ROW_PRESS.into()),
            border: r,
            ..Default::default()
        },
    }
}

/// 开始菜单左侧强调色轨道上的白色图标按钮：悬停时浮一层淡白、按下再深一点。
fn rail_btn() -> impl Fn(&Theme, button::Status) -> BtnStyle {
    let r = Border { radius: 2.0.into(), ..Default::default() };
    move |_t, s| {
        let bg = match s {
            button::Status::Hovered => Some(C_ROW_HOVER),
            button::Status::Pressed => Some(C_ROW_PRESS),
            _ => None,
        };
        BtnStyle {
            background: bg.map(Background::from),
            border: r,
            ..Default::default()
        }
    }
}

fn menu_btn_sel(sel: bool) -> impl Fn(&Theme, button::Status) -> BtnStyle {    move |_t, s| {
        let bg = if sel { C_SEL } else { C_MENU };
        match s {
            button::Status::Active | button::Status::Disabled => BtnStyle {
                background: Some(bg.into()),
                border: Border::default(),
                ..Default::default()
            },
            button::Status::Hovered => BtnStyle {
                background: Some(C_HOVER.into()),
                border: Border::default(),
                ..Default::default()
            },
            button::Status::Pressed => BtnStyle {
                background: Some(C_SEL.into()),
                border: Border::default(),
                ..Default::default()
            },
        }
    }
}

/// 分类列按钮：选中行只有中性浅灰底（指示条与图标颜色由布局/图标层负责），
/// 悬停/按下同样是中性灰 —— 克制，没有主题色大色块。
fn cat_btn_sel(sel: bool, deep: Color, light: Color) -> impl Fn(&Theme, button::Status) -> BtnStyle {
    // 分类行：未选中 = 白底 (悬停浅灰)；选中 = 深强调色实心圆角块（悬停转为主强调色）。
    move |_t, s| {
        let r = Border { radius: 3.0.into(), ..Default::default() };
        let bg = if sel {
            match s {
                button::Status::Hovered => Some(light),
                _ => Some(deep),
            }
        } else {
            match s {
                button::Status::Hovered => Some(C_ROW_HOVER),
                button::Status::Pressed => Some(C_ROW_PRESS),
                _ => None,
            }
        };
        BtnStyle {
            background: bg.map(Background::from),
            border: r,
            ..Default::default()
        }
    }
}

fn tray_btn() -> impl Fn(&Theme, button::Status) -> BtnStyle {
    move |_t, s| match s {
        button::Status::Active | button::Status::Disabled => BtnStyle {
            background: None,
            border: Border::default(),
            ..Default::default()
        },
        button::Status::Hovered => BtnStyle {
            background: Some(C_HOVER.into()),
            border: Border::default(),
            ..Default::default()
        },
        button::Status::Pressed => BtnStyle {
            background: Some(C_SEL.into()),
            border: Border::default(),
            ..Default::default()
        },
    }
}

/// 任务栏「运行中程序」按钮：最小化的用淡灰文字 + 无底色（未激活观感），
/// 正常窗口给浅底 + 深色文字，悬停/按下加深。
fn task_btn(minimized: bool) -> impl Fn(&Theme, button::Status) -> BtnStyle {
    // 用户要求：去掉运行中程序按钮的背景（看起来像一道阴影）。
    // 平时完全透明，只在悬停时给一点点反馈。
    let _ = minimized;
    move |_t, s| {
        let bg = match s {
            button::Status::Hovered => Some(C_HOVER.into()),
            _ => None,
        };
        BtnStyle {
            background: bg,
            text_color: C_TEXT,
            border: Border::default(),
            ..Default::default()
        }
    }
}

fn popup_btn() -> impl Fn(&Theme, button::Status) -> BtnStyle {
    move |_t, s| {
        let bg = match s {
            button::Status::Active | button::Status::Disabled => C_DEEP_BLUE,
            button::Status::Hovered => C_DEEP_BLUE_HOVER,
            button::Status::Pressed => C_DEEP_BLUE_PRESS,
        };
        BtnStyle {
            background: Some(bg.into()),
            border: Border { radius: 6.0.into(), ..Default::default() },
            ..Default::default()
        }
    }
}

fn card_style() -> impl Fn(&Theme) -> CtStyle {
    // 注意：这里刻意不设 shadow。tiny-skia 后端下 iced 的 blur shadow 会
    // 整片覆盖卡片（实测菜单卡头部被阴影糊成黑块、标题文字消失），
    // 用 1px 边框 + 纯色底更可靠，PE 环境也不需要模糊投影。
    move |_t| CtStyle {
        background: Some(C_MENU.into()),
        border: Border { radius: 10.0.into(), width: 1.0, color: C_MENU_LINE },
        ..Default::default()
    }
}

pub const C_DEEP_BLUE: Color = Color::from_rgb(0.157, 0.400, 0.863);
pub const C_DEEP_BLUE_HOVER: Color = Color::from_rgb(0.200, 0.470, 0.910);
pub const C_DEEP_BLUE_PRESS: Color = Color::from_rgb(0.110, 0.320, 0.760);

/* 让 Point 的导入不产生未使用警告（图标坐标用 f32，Point 供后续扩展） */
#[allow(dead_code)]
type _PointAlias = Point;
