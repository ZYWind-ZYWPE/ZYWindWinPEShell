// SPDX-License-Identifier: MulanPSL-2.0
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
    button, center, column, container, horizontal_space, image, mouse_area, row, stack, text,
    text_input, Space,
};
use iced::{Alignment, Background, Border, Color, Element, Length, Point, Theme};
use iced::widget::button::Style as BtnStyle;
use iced::widget::container::Style as CtStyle;
use iced::widget::text::Style as TxStyle;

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
    let gap = BAR_GAP;
    let bat = crate::sys::battery();
    let mut x = vw - BAR_PAD_X;
    if bat.present {
        x -= TRAY_W_BATTXT;
    }
    x -= gap;
    // 电池图标
    x -= TRAY_W_ICON + gap;
    // 时间
    x -= TRAY_W_TIME + gap;
    // 语言格中心
    let x_lang = x - TRAY_W_LANG / 2.0;
    x -= TRAY_W_LANG + gap;
    // 网络图标中心
    let x_net = x - TRAY_W_ICON / 2.0;
    x -= TRAY_W_ICON + gap;
    // 音量图标中心
    let x_vol = x - TRAY_W_ICON / 2.0;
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
        lines.push((head_txt, head_color, true, false));
        for (j, cmd) in r.cmds.iter().enumerate() {
            let st = cmd_state(r, j);
            let color = match st {
                StepState::Pending => C_BOOT_DIM,
                StepState::Running => c,
                StepState::Done => C_BOOT_TEXT,
                StepState::Failed => C_BOOT_FAIL,
            };
            lines.push((fit_cmd(cmd, BOOT_CMD_EM), color, false, true));
        }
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
    let start = lines.len().saturating_sub(n_visible);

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

    if app.start_open || app.theme_menu_open {
        layers.push(menu_overlay(app));
        // 图标层 B：开始菜单行图标，盖在菜单卡片**上面**（否则被卡片挡住）。
        layers.push(crate::icons::layer(build_menu_icons(app)));
    }

    // 桌面右上角常驻面板：硬件属性 + 快速换肤 + 署名。
    // 纯桌面排版（无背景/边框/卡片），只有大图标 + 大文字。
    // 文本层(iced)在下，图标层(canvas)在上，二者布局同源、严格对齐。
    // 放在菜单之上，开始菜单打开时色块仍点得到。
    layers.push(topright_panel(app));
    layers.push(crate::icons::layer(build_panel_icons(app)));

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
    if let Some(i) = app.win_menu {
        layers.push(win_menu_popup(app, i));
    }

    if app.popup.is_some() {
        layers.push(popup_layer(app));
    }

    stack(layers).into()
}

/* ============================ 托盘浮层：音量 / 输入法 ============================ */

/** 音量浮层：贴任务栏左上方，显示百分比 + 一排 0~100 的音量档位按钮。
 *  点某一档直接 `sys::set_volume`（真实调音量），点「静音」切静音。
 *  之前点音量格「完全没反应」，是因为 tray_cell 根本没接 on_press。 */
fn volume_popup(app: &App) -> Element<'_, Message> {
    let c = accent(app);
    let pct = app.volume_pct;

    // 音量条：11 档，每档一个竖条按钮
    let mut bars = row![].spacing(3.0).align_y(Alignment::Center);
    for i in 0..=10 {
        let level = i * 10;
        let on = level <= pct && !app.muted;
        let h = 8.0 + (i as f32) * 2.6;
        let bar = container(Space::new(Length::Fill, Length::Fixed(h)))
            .width(Length::Fixed(10.0))
            .height(Length::Fixed(h.max(10.0)))
            .style(move |_| CtStyle {
                background: Some(if on { c.color } else { C_TRACK }.into()),
                border: Border { radius: 2.0.into(), ..Default::default() },
                ..Default::default()
            });
        bars = bars.push(
            button(bar)
                .on_press(Message::SetVolume(level as u8))
                .width(Length::Fixed(12.0))
                .height(Length::Fixed(34.0))
                .padding(0)
                .style(vol_btn()),
        );
    }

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
        column![head, container(Space::new(Length::Fill, Length::Fixed(6.0))), bars,
                container(Space::new(Length::Fill, Length::Fixed(8.0))), mute]
            .spacing(0.0)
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

/** 运行中程序的右键操作菜单：标题显示程序名，
 *  「最小化 / 还原」走 toggle_window，「关闭程序」发 WM_CLOSE 温和退出。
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
            text("最小化 / 还原")
                .size(12)
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        ))
        .on_press(Message::WinMin(i))
        .width(Length::Fill)
        .height(Length::Fixed(28.0))
        .padding(0)
        .style(menu_btn_sel(false)),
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
    let icon_cx = BAR_PAD_X + START_W + BAR_GAP + i as f32 * (TASK_BTN_W + TASK_BTN_GAP) + TASK_BTN_W / 2.0;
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
 *  桌面图标网格：3 列。图标位置留空（由图标层画），这里只放透明占位
 *  + 文字 + 点击区域，保证占位与图标层坐标严格同源。
 * ------------------------------------------------------------------ */
/* ------------------------------------------------------------------
 *  桌面：网格自动填充。格数由 layout::desk_grid() 按可用空间反算，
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
    let mut cols = row![].spacing(DESK_SPACING).align_y(Alignment::Start);
    let mut ci = 0usize;
    while ci < items.len() && ci < cap {
        let end = (ci + grid.rows).min(items.len()).min(cap);
        let mut col = column![].spacing(grid.v_gap);
        for it in &items[ci..end] {
            let slot = Space::new(
                Length::Fixed(DESK_ICON),
                Length::Fixed(DESK_ICON),
            );
            // 内容用满整格并顶部对齐：图标贴在格顶、文字在图标下方，
            // 这样图标中心 = 格顶 + 图标边长/2，与图标层 cell_center() 严格同源。
            let content = container(
                column![
                    container(slot)
                        .width(Length::Fixed(DESK_ICON))
                        .height(Length::Fixed(DESK_ICON)),
                    text(it.name.clone())
                        .size(12)
                        .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
                ]
                .spacing(4.0)
                .align_x(Alignment::Center),
            )
            .width(Length::Fill)
            .height(Length::Fill)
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
                .width(Length::Fixed(DESK_ITEM_W))
                .height(Length::Fixed(DESK_ITEM_H))
                .padding(0)
                .style(desk_btn());
            col = col.push(btn);
        }
        // 每列用 Shrink 宽高，让它按内容自然撑开，不溢出
        cols = cols.push(container(col).width(Length::Shrink).height(Length::Shrink));
        ci = end;
    }

    // 上下内边距 = v_gap：与 desk_grid 的均匀分配一致，首行 / 行间 / 末行之后
    // 间距全部等于 v_gap，不存在「底部图标到任务栏间距更大」的观感。
    container(cols)
        .padding([grid.v_gap, DESK_PAD_X])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| CtStyle { background: Some(C_DESK.into()), ..Default::default() })
        .into()
}

/* ============================ 任务栏 ============================ */
fn build_taskbar(app: &App) -> Element<'_, Message> {
    let c = accent(app);
    let bar_h = app.bar_h();
    let mut r = row![].spacing(BAR_GAP).align_y(Alignment::Center);

    // 开始按钮：背景用主题色，图标由图标层画（白色）
    let start = button(Space::new(Length::Fill, Length::Fill))
        .on_press(Message::StartToggle)
        .width(Length::Fixed((START_W)))
        .height(Length::Fixed(bar_h))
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

    // 托盘：从左到右 = 音量 / 网络 / 语言 / 时间 / 电池图标 / 电池百分比
    // 运行中程序统一显示在任务栏左侧「纯图标」按钮条（taskbar_wins），
    // 不再在托盘区重复出现一排程序图标（之前两处都显示，看着一大堆）。
    // 每格宽度必须与 build_shell_icons() 里反推用的宽度**完全一致**，
    // 统一引用 TRAY_W_* 常量，不要在两处各写数字（之前就因为写死 38 装不下
    // "80%" 导致整排左移、图标与文字重叠）。
    let bat = crate::sys::battery();
    let lang: String = crate::sys::ime_short();

    r = r.push(tray_cell(TRAY_W_ICON, Message::TrayVolume));    // 音量（点开滑块）
    r = r.push(tray_cell(TRAY_W_ICON, Message::TrayNetwork));   // 网络（打开网络管理）
    r = r.push(tray_text_cell(TRAY_W_LANG, &lang, Message::TrayLang)); // 语言（切输入法）
    r = r.push(tray_text_cell(TRAY_W_TIME, &app.clock, Message::Noop));
    r = r.push(tray_cell(TRAY_W_ICON, Message::Noop));         // 电池图标
    if bat.present {
        r = r.push(tray_text_cell(TRAY_W_BATTXT, &format!("{}%", bat.percent), Message::Noop));
    }

    container(r)
        .padding([0.0, (BAR_PAD_X)])
        .width(Length::Fill)
        .height(Length::Fixed(bar_h))
        .style(bar_style(c))
        .into()
}

/// 任务栏上的「运行中程序」按钮条：**纯图标**按钮（不显示标题文字）。
/// 左键 = 展开/最小化/置前；右键 = 弹出操作菜单（最小化 / 关闭程序）。
/// 图标由 build_shell_icons() 在同一坐标绘制（与托盘同一套做法）。
fn taskbar_wins(app: &App) -> Element<'_, Message> {
    let mut r = row![].spacing(TASK_BTN_GAP).align_y(Alignment::Center);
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
                    .width(Length::Fixed(TASK_BTN_ICON))
                    .height(Length::Fixed(TASK_BTN_ICON)),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(Alignment::Center)
            .align_y(Alignment::Center)
            .into(),
            None => container(Space::new(
                Length::Fixed(TASK_BTN_ICON),
                Length::Fixed(TASK_BTN_ICON),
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
                    .width(Length::Fixed(TASK_BTN_W))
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
fn tray_cell<'a>(w: f32, msg: Message) -> Element<'a, Message> {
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
fn tray_text_cell<'a>(w: f32, s: &str, msg: Message) -> Element<'a, Message> {
    let t = text(s.to_string())
        .size(12)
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
            v.push(IconItem::new(it.icon, c.color, cx, cy, DESK_ICON));
        }
    }

    /* ---- 任务栏 ----
     * 托盘从右往左依次是：电池%(可选) → 电池图标 → 时间 → 语言 → 网络 → 音量。
     * 每格宽度引用 theme.rs 的 TRAY_W_* 常量，与 build_taskbar 的布局完全一致；
     * 改动时只改常量表，不要在这里另写数字。 */
    let bar_h = app.bar_h();
    let bar_cy = vh - bar_h / 2.0;
    let gap = BAR_GAP;

    // 开始按钮：平时只画强调色「田」、**不铺底**（否则「不被点击的时候还有背景色」——
    // 图标层一定渲染，铺了就一直在）。菜单打开时才加一块强调色圆角底，田转白色。
    let mut start = IconItem::new(
        Icon::Start,
        if app.start_open { Color::WHITE } else { c.color },
        BAR_PAD_X + START_W / 2.0,
        bar_cy,
        START_W,
    );
    if app.start_open {
        start = start.tile(c.color);
    }
    v.push(start);

    /* ---- 运行中程序的按钮图标（纯图标按钮，无标题文字） ----
     * 横向起点与 taskbar_wins() 完全一致：开始按钮右边缘 + BAR_GAP。
     * 纵向：按钮高 Fill（= 任务栏高），故中心就是 bar_cy。 */
    if !app.wins.is_empty() {
        let mut wx = BAR_PAD_X + START_W + BAR_GAP;
        for (i, _w) in app.wins.iter().enumerate() {
            // ★ 只有「拿不到真实 exe 图标」的程序才在这里画自绘的 Icon::AppWin
            //   （兜底）；有真实图标的由 taskbar_wins() 里的 image 控件显示。
            //   两种占位尺寸/居中方式一致，所以图标中心都 = wx + TASK_BTN_W/2。
            if app.win_icons.get(i).and_then(|x| x.as_ref()).is_none() {
                v.push(IconItem::new(
                    Icon::AppWin,
                    c.color,
                    wx + TASK_BTN_W / 2.0,
                    bar_cy,
                    TASK_BTN_ICON,
                ));
            }
            wx += TASK_BTN_W + TASK_BTN_GAP;
        }
    }

    let bat = crate::sys::battery();
    // 从任务栏右边缘开始向左累加
    let mut x = vw - BAR_PAD_X;
    if bat.present {
        x -= TRAY_W_BATTXT;
    }
    x -= gap;
    let x_bat = x - TRAY_W_ICON / 2.0; // 电池图标中心
    x -= TRAY_W_ICON + gap;
    x -= TRAY_W_TIME + gap;
    x -= TRAY_W_LANG + gap;
    let x_net = x - TRAY_W_ICON / 2.0; // 网络图标中心
    x -= TRAY_W_ICON + gap;
    let x_vol = x - TRAY_W_ICON / 2.0; // 音量图标中心

    // 音量（读 App 缓存：Tick 每秒同步一次，避免每帧都做 COM 调用）
    let muted = app.muted;
    v.push(IconItem::new(
        if muted { Icon::VolumeMute } else { Icon::Volume },
        c.color,
        x_vol,
        bar_cy,
        TRAY_ICON,
    ));
    // 网络（同上，读 Tick 缓存）
    let net_ok = app.net_ok;
    v.push(IconItem::new(
        if net_ok { Icon::Net } else { Icon::NetOff },
        c.color,
        x_net,
        bar_cy,
        TRAY_ICON,
    ));
    // 电池
    v.push(IconItem::new(
        if bat.present && bat.percent <= 20 { Icon::BatteryLow } else { Icon::Battery },
        c.color,
        x_bat,
        bar_cy,
        TRAY_ICON,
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
    if !app.start_open {
        return v; // 主题菜单的色块是普通 container，不走 canvas
    }
    let c = accent(app);
    let (_, vh) = app.view_size();
    let bar_h = app.bar_h();
    let items = tools::start_items();
    let n = items.len() as f32;

    let card_x = MENU_OVERLAY_PAD + 12.0 + 8.0 + 2.0 + MENU_ICON / 2.0;
    // 卡片高：上下 padding 各 8 → 16；头部 MENU_HEAD_H；n 行 MENU_ROW_H；
    // 列内 spacing = 2，n+1 个子项之间只有 **n** 个间隔（之前写成 n+1，多算 2px）。
    let card_h = 16.0 + MENU_HEAD_H + n * MENU_ROW_H + n * 2.0;
    let card_bottom = vh - (bar_h + 6.0) - 10.0;
    let first_cy = card_bottom - card_h + (8.0 + MENU_HEAD_H + 2.0) + MENU_ROW_H / 2.0;

    for (i, (icon, _, _)) in items.iter().enumerate() {
        v.push(IconItem::new(
            *icon,
            c.color,
            card_x,
            first_cy + i as f32 * (MENU_ROW_H + 2.0),
            MENU_ICON,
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
    if app.start_open {
        r = r.push(start_menu_panel(app));
    }
    if app.theme_menu_open {
        r = r.push(theme_menu_panel(app));
    }
    r.into()
}

fn start_menu_panel(app: &App) -> Element<'_, Message> {
    let mut col = column![]
        .spacing(2.0)
        .padding(8.0)
        .width(Length::Fixed((MENU_W)));

    let head = container(
        column![
            text("竹影清风PE")
                .size(16)
                .font(yahei(iced::font::Weight::Bold))
                .style(|_| TxStyle { color: Some(accent(app).color), ..Default::default() }),
            text("FirTeam出品")
                .size(11)
                .style(|_| TxStyle { color: Some(C_SUB), ..Default::default() }),
        ]
        .spacing(2.0),
    )
    .width(Length::Fill)
    .height(Length::Fixed((MENU_HEAD_H)))
    .padding([(6.0), (10.0)])
    .align_y(Alignment::Center);
    col = col.push(head);

    for &(_, name, action) in tools::start_items() {
        // 图标位置留空，由图标层画；这里用等宽占位保持文字左对齐
        let slot = Space::new(Length::Fixed((MENU_ICON)), Length::Fixed((MENU_ICON)));
        let content = row![
            container(slot)
                .width(Length::Fixed((MENU_ICON)))
                .height(Length::Fixed((MENU_ICON))),
            text(name)
                .size(13)
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        ]
        .spacing((10.0))
        .align_y(Alignment::Center)
        .padding([0.0, (2.0)]);

        let btn = button(content)
            .on_press(Message::Launch(action))
            .width(Length::Fill)
            .height(Length::Fixed((MENU_ROW_H)))
            .padding(0)
            .style(menu_btn());
        col = col.push(btn);
    }

    container(col).style(card_style()).into()
}

fn theme_menu_panel(app: &App) -> Element<'_, Message> {
    let sw = (THEME_SWATCH);
    let mut col = column![]
        .spacing(2.0)
        .padding(8.0)
        .width(Length::Fixed((THEME_MENU_W)));

    col = col.push(
        container(
            text("主题颜色")
                .size(13)
                .font(yahei(iced::font::Weight::Bold))
                .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() }),
        )
        .width(Length::Fill)
        .height(Length::Fixed(MENU_HEAD_H - 12.0))
        .padding([0.0, (2.0)])
        .align_y(Alignment::Center),
    );

    for (i, a) in ACCENTS.iter().enumerate() {
        // 色块是纯色 container（不是 canvas），不受坐标系问题影响
        let swatch = container(Space::new(Length::Fixed(sw), Length::Fixed(sw)))
            .width(Length::Fixed(sw))
            .height(Length::Fixed(sw))
            .style(move |_| CtStyle {
                background: Some(a.color.into()),
                border: Border { radius: (4.0).into(), ..Default::default() },
                ..Default::default()
            });

        let name = text(a.name)
            .size(13)
            .style(|_| TxStyle { color: Some(C_TEXT), ..Default::default() });
        let content = row![
            container(swatch)
                .width(Length::Fixed(sw))
                .height(Length::Fixed(sw)),
            text(" ").size(13),
            name,
        ]
        .spacing(0)
        .align_y(Alignment::Center)
        .padding([0.0, (2.0)]);

        let sel = app.accent % ACCENTS.len() == i;
        let btn = button(content)
            .on_press(Message::ThemePick(i))
            .width(Length::Fill)
            .height(Length::Fixed((THEME_ROW_H)))
            .padding(0)
            .style(menu_btn_sel(sel));
        col = col.push(btn);
    }

    container(col).style(card_style()).into()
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
    rows.push(head(Icon::Cpu, cpu, 0.0));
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

fn bar_style(c: &Acc) -> impl Fn(&Theme) -> CtStyle {
    let bg = tint(c.color, 0.16);
    let line = tint(c.color, 0.34);
    move |_t| CtStyle {
        background: Some(bg.into()),
        border: Border { color: line, width: 1.0, radius: 0.0.into(), ..Default::default() },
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

fn menu_btn_sel(sel: bool) -> impl Fn(&Theme, button::Status) -> BtnStyle {
    move |_t, s| {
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

/// 音量条档位按钮：纯点击区，视觉由里面的 container 画
fn vol_btn() -> impl Fn(&Theme, button::Status) -> BtnStyle {
    move |_t, s| {
        let bg = match s {
            button::Status::Hovered => Some(C_SEL.into()),
            button::Status::Pressed => Some(C_HOVER.into()),
            _ => None,
        };
        BtnStyle { background: bg, border: Border::default(), ..Default::default() }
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
