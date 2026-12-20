// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  boot.rs - 启动加载界面
 *
 *  深灰底 + 类似 EasyU 的纵向步骤列表：
 *      · 显示 Boot.ini 的全部步骤，逐项打勾（完成 = 绿色对勾，失败 = 红色叉）
 *      · 当前执行项标题高亮，其下固定一行高度纵向滚动显示当前命令
 *      · 步骤过多/分辨率较矮时，整个列表上下滚动并自动跟随当前步骤
 *      · 屏幕底部显示版权信息
 ******************************************************************************/

use iced::alignment::Alignment;
use iced::widget::canvas::{self, Canvas, Frame};
use iced::widget::text::Style as TxStyle;
use iced::widget::{column, container, text, Space};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::fonts;
use crate::tools::{BootStepUi, CmdState, StepState};
use crate::ui::slide_box;
use crate::App;
use crate::Message;

/// 与参考启动界面一致的深灰底、标题/命令/版权配色
const BOOT_BG: Color = Color::from_rgb(0.1686, 0.1725, 0.1843); // #2B2C2F
const BOOT_TITLE_DONE: Color = Color::from_rgb(0.7725, 0.7804, 0.7961); // #C5C7CB
const BOOT_TITLE_RUN: Color = Color::from_rgb(0.9020, 0.9098, 0.9216); // #E6E8EB
const BOOT_TITLE_PEND: Color = Color::from_rgb(0.4510, 0.4627, 0.4824); // #73767B
const BOOT_CMD: Color = Color::from_rgb(0.7216, 0.7294, 0.7451); // #B8BABE
const BOOT_DIM: Color = Color::from_rgb(0.5176, 0.5255, 0.5412); // #84868A
const BOOT_FOOT: Color = Color::from_rgb(0.5882, 0.5961, 0.6118); // #96989C
const BOOT_LINE: Color = Color::from_rgb(0.2588, 0.2667, 0.2824); // #424448
const BOOT_FAIL: Color = Color::from_rgb(0.8784, 0.3255, 0.3255); // #E05353
const BOOT_OK: Color = Color::from_rgb(0.2471, 0.7961, 0.3451); // #3FCB58

const COPYRIGHT: &str = "Copyright © 2026 竹影清风 (FirTeam). All Rights Reserved.";

struct BootLayout {
    s: f32,
    block_w: f32,
    block_x: f32,
    indent: f32,
    content_w: f32,
    title_h: f32,
    status_h: f32,
    item_h: f32,
    stride: f32,
    viewport_h: f32,
    list_top: f32,
    scroll_max: f32,
    foot_size: f32,
}

fn layout_of(app: &App) -> BootLayout {
    let s = app.scale.clamp(0.72, 1.6);
    let (vw, vh) = app.view_size();
    let n = app.boot_steps.len().max(1) as f32;

    let block_w = (560.0 * s).min((vw - 56.0 * s).max(80.0));
    let block_x = (vw - block_w) / 2.0;
    let indent = 30.0 * s;
    let content_w = (block_w - indent).max(40.0);

    let title_h = 30.0 * s;
    let status_h = 22.0 * s;
    let under = 12.0 * s;
    let after = 12.0 * s;
    let item_h = title_h + status_h + under;
    let stride = item_h + 1.0 + after;
    let total_h = (n * stride - (after + 1.0)).max(0.0);

    let foot_size = fit_size(COPYRIGHT, 12.5 * s, 9.0 * s, (vw - 36.0 * s).max(80.0));
    let foot_block = foot_size * 1.25 + 16.0 * s;
    let top_pad = 20.0 * s;
    let max_h = (vh - top_pad - foot_block - 10.0 * s).max(stride);
    let viewport_h = total_h.min(max_h);
    let list_top = top_pad + ((max_h - viewport_h) * 0.5).max(0.0);
    let scroll_max = (total_h - viewport_h).max(0.0);

    BootLayout {
        s,
        block_w,
        block_x,
        indent,
        content_w,
        title_h,
        status_h,
        item_h,
        stride,
        viewport_h,
        list_top,
        scroll_max,
        foot_size,
    }
}

/// 当前需要跟随的步骤下标（正在执行优先，其次最近完成/失败项）
fn active_index(app: &App) -> usize {
    if let Some(i) = app
        .boot_steps
        .iter()
        .position(|r| r.state == StepState::Running)
    {
        return i;
    }
    app.boot_steps
        .iter()
        .rposition(|r| matches!(r.state, StepState::Done | StepState::Failed))
        .unwrap_or(0)
}

/// 启动列表自动上下滚动的目标偏移（供 AnimTick 平滑跟随）
pub(crate) fn scroll_target(app: &App) -> f32 {
    if app.boot_steps.is_empty() {
        return 0.0;
    }
    let l = layout_of(app);
    if l.scroll_max <= 0.0 {
        return 0.0;
    }
    let idx = active_index(app) as f32;
    let anchor = idx * l.stride + (l.title_h + l.status_h) * 0.5;
    (anchor - l.viewport_h * 0.45).clamp(0.0, l.scroll_max)
}

pub fn view(app: &App) -> Element<'_, Message> {
    let l = layout_of(app);
    let s = l.s;
    let scroll_off = app.boot_scroll_y.clamp(0.0, l.scroll_max);
    let n = app.boot_steps.len();

    let mut list = column![].spacing(0.0).width(Length::Fixed(l.block_w));
    for (i, r) in app.boot_steps.iter().enumerate() {
        let (t_color, c_color, status) = match r.state {
            StepState::Running => (BOOT_TITLE_RUN, BOOT_CMD, None),
            StepState::Done => (BOOT_TITLE_DONE, BOOT_DIM, Some("完成".to_string())),
            StepState::Failed => (BOOT_FAIL, BOOT_FAIL, Some("执行失败".to_string())),
            StepState::Pending => (BOOT_TITLE_PEND, BOOT_TITLE_PEND, Some("等待执行".to_string())),
        };

        let title_size = fit_size(&r.name, 24.0 * s, 13.0 * s, l.content_w - 4.0 * s);
        let title_row = container(
            text(r.name.clone())
                .size(title_size)
                .font(fonts::regular())
                .style(move |_| TxStyle { color: Some(t_color), ..Default::default() }),
        )
        .width(Length::Fill)
        .height(Length::Fixed(l.title_h))
        .align_y(Alignment::Center)
        .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: l.indent });

        let status_row: Element<'_, Message> = if let Some(st) = status {
            let size = 15.5 * s;
            container(
                text(st)
                    .size(size)
                    .font(fonts::regular())
                    .style(move |_| TxStyle { color: Some(c_color), ..Default::default() }),
            )
            .width(Length::Fill)
            .height(Length::Fixed(l.status_h))
            .align_y(Alignment::Center)
            .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: l.indent })
            .into()
        } else {
            // 正在执行：固定一行高度；命令成功变绿、失败变红；
            // 切换命令时旧命令向上滑出、新命令从下方滑入；长命令折行后逐行上下滚动
            let body = running_cmd_line(app, r, &l, s);
            container(body)
                .width(Length::Fill)
                .height(Length::Fixed(l.status_h))
                .align_x(Alignment::Start)
                .align_y(Alignment::Center)
                .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: l.indent })
                .into()
        };

        let item = column![title_row, status_row, Space::new(Length::Fill, Length::Fixed(12.0 * s))]
            .spacing(0.0)
            .width(Length::Fixed(l.block_w))
            .height(Length::Fixed(l.item_h));
        list = list.push(item);
        if i + 1 < n {
            list = list.push(Space::new(
                Length::Fill,
                Length::Fixed(1.0 + 12.0 * s),
            ));
        }
    }

    let list_slide: Element<'_, Message> =
        slide_box(l.block_w, l.viewport_h, 0.0, -scroll_off, true, list).into();

    let footer = container(
        text(COPYRIGHT)
            .size(l.foot_size)
            .font(fonts::regular())
            .style(|_| TxStyle { color: Some(BOOT_FOOT), ..Default::default() }),
    )
    .width(Length::Fill)
    .align_x(Alignment::Center)
    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 16.0 * s, left: 0.0 });

    let page = column![
        Space::new(Length::Fill, Length::Fixed(l.list_top)),
        container(list_slide).width(Length::Fill).align_x(Alignment::Center),
        Space::new(Length::Fill, Length::Fill),
        footer,
    ]
    .spacing(0.0)
    .width(Length::Fill)
    .height(Length::Fill);

    // 覆盖整窗的装饰层：背景 + 每个完成项的对勾 / 失败叉 + 分隔线
    let mut checks: Vec<(f32, bool)> = Vec::new();
    let mut seps: Vec<f32> = Vec::new();
    for (i, r) in app.boot_steps.iter().enumerate() {
        let item_y = l.list_top + i as f32 * l.stride - scroll_off;
        let cy = item_y + l.title_h * 0.5;
        let visible = cy > l.list_top - l.title_h && cy < l.list_top + l.viewport_h + l.title_h;
        if visible && matches!(r.state, StepState::Done | StepState::Failed) {
            checks.push((cy, r.state == StepState::Failed));
        }
        if i + 1 < n {
            let sy = item_y + l.item_h;
            if sy > l.list_top && sy < l.list_top + l.viewport_h {
                seps.push(sy);
            }
        }
    }
    let decor = BootDecor {
        s,
        block_x: l.block_x,
        block_w: l.block_w,
        checks,
        seps,
    };
    let bg = Canvas::new(decor).width(Length::Fill).height(Length::Fill);

    iced::widget::stack![bg, page].width(Length::Fill).height(Length::Fill).into()
}

/// 正在执行步骤的一行命令槽位：
///   · 执行中 = 浅色；成功 = 绿色；失败 = 红色
///   · 切换命令：0.18 秒垂直滚动（旧命令上滑、新命令下进）
///   · 长命令自动折行后逐行上下滚动
fn running_cmd_line<'a>(
    app: &App,
    r: &BootStepUi,
    l: &BootLayout,
    s: f32,
) -> Element<'a, Message> {
    let size = 15.5 * s;
    let line = move |body: String, color: Color| -> Element<'a, Message> {
        container(
            text(body)
                .size(size)
                .font(fonts::regular())
                .style(move |_| TxStyle { color: Some(color), ..Default::default() }),
        )
        .width(Length::Fill)
        .height(Length::Fixed(l.status_h))
        .align_y(Alignment::Center)
        .into()
    };

    if r.cmds.is_empty() {
        return line("正在执行…".to_string(), BOOT_CMD);
    }
    let cur = r.current.min(r.cmds.len() - 1);
    let state = r.results.get(cur).copied().unwrap_or(CmdState::Running);
    let cur_color = match state {
        CmdState::Ok => BOOT_OK,
        CmdState::Failed => BOOT_FAIL,
        _ => BOOT_CMD,
    };
    let pages = wrap_cmd(&r.cmds[cur], size, l.content_w);
    let first = pages.first().cloned().unwrap_or_default();

    const TRANS: f32 = 0.18;
    let t = app.boot_scroll_t.max(0.0);

    // 1) 命令切换过渡
    if cur > 0 && t < TRANS {
        let prev_idx = cur - 1;
        let prev_state = r.results.get(prev_idx).copied().unwrap_or(CmdState::Ok);
        let prev_color = match prev_state {
            CmdState::Failed => BOOT_FAIL,
            CmdState::Ok => BOOT_OK,
            _ => BOOT_CMD,
        };
        let prev_pages = wrap_cmd(&r.cmds[prev_idx], size, l.content_w);
        let prev_last = prev_pages.last().cloned().unwrap_or_default();
        let frac = (t / TRANS).clamp(0.0, 1.0);
        let frac = frac * frac * (3.0 - 2.0 * frac);
        let content = column![line(prev_last, prev_color), line(first, cur_color)]
            .spacing(0.0)
            .width(Length::Fixed(l.content_w));
        return slide_box(l.content_w, l.status_h, 0.0, -frac * l.status_h, true, content).into();
    }

    // 2) 单行命令直接显示
    if pages.len() <= 1 {
        return line(first, cur_color);
    }

    // 3) 折行后的长命令逐行上下滚动
    let page_t = if cur > 0 { (t - TRANS).max(0.0) } else { t };
    let hold = 0.42f32;
    let slide_t = 0.18f32;
    let period = hold + slide_t;
    let count = pages.len();
    let idx = ((page_t / period).floor() as usize) % count;
    let phase = page_t - idx as f32 * period;
    let frac = if phase > hold {
        ((phase - hold) / slide_t).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let frac = frac * frac * (3.0 - 2.0 * frac);
    let mut ticker = column![].spacing(0.0).width(Length::Fixed(l.content_w));
    for ln in pages.iter().chain(pages.first().into_iter()) {
        ticker = ticker.push(line(ln.clone(), cur_color));
    }
    slide_box(
        l.content_w,
        l.status_h,
        0.0,
        -((idx as f32 + frac) * l.status_h),
        true,
        ticker,
    )
    .into()
}

struct BootDecor {
    s: f32,
    block_x: f32,
    block_w: f32,
    checks: Vec<(f32, bool)>,
    seps: Vec<f32>,
}

impl canvas::Program<Message> for BootDecor {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: iced::mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        frame.fill_rectangle(Point::ORIGIN, bounds.size(), BOOT_BG);

        let cx = self.block_x + 10.0 * self.s;
        for &(cy, failed) in &self.checks {
            if !failed {
                let tick = canvas::Path::new(|p| {
                    p.move_to(Point::new(cx - 8.0 * self.s, cy));
                    p.line_to(Point::new(cx - 2.6 * self.s, cy + 5.4 * self.s));
                    p.line_to(Point::new(cx + 8.2 * self.s, cy - 6.0 * self.s));
                });
                frame.stroke(
                    &tick,
                    canvas::Stroke::default()
                        .with_color(BOOT_OK)
                        .with_width(2.8 * self.s)
                        .with_line_cap(canvas::LineCap::Round)
                        .with_line_join(canvas::LineJoin::Round),
                );
            } else {
                let cross = canvas::Path::new(|p| {
                    p.move_to(Point::new(cx - 6.5 * self.s, cy - 6.5 * self.s));
                    p.line_to(Point::new(cx + 6.5 * self.s, cy + 6.5 * self.s));
                    p.move_to(Point::new(cx + 6.5 * self.s, cy - 6.5 * self.s));
                    p.line_to(Point::new(cx - 6.5 * self.s, cy + 6.5 * self.s));
                });
                frame.stroke(
                    &cross,
                    canvas::Stroke::default()
                        .with_color(BOOT_FAIL)
                        .with_width(2.4 * self.s)
                        .with_line_cap(canvas::LineCap::Round),
                );
            }
        }

        for &sy in &self.seps {
            frame.fill_rectangle(
                Point::new(self.block_x, sy),
                Size::new(self.block_w, 1.0),
                BOOT_LINE,
            );
        }
        vec![frame.into_geometry()]
    }
}

/// 估算单行文本像素宽度：ASCII 约 0.55em，CJK/全角约 1em。
fn est_text_width(s: &str, size: f32) -> f32 {
    let em = |c: char| if (c as u32) < 0x2E80 { 0.55 } else { 1.0 };
    s.chars().map(em).sum::<f32>() * size
}

/// 超长标题/版权时缩小字号，保证在可用宽度内不截断。
fn fit_size(s: &str, want: f32, min: f32, avail: f32) -> f32 {
    let w = est_text_width(s, want);
    if w <= avail || w <= 0.0 {
        want
    } else {
        (want * avail / w).max(min)
    }
}

/// 按可用宽度把长命令折成多行，供单行槽位上下滚动显示。
fn wrap_cmd(s: &str, size: f32, avail: f32) -> Vec<String> {
    if s.is_empty() {
        return vec![String::new()];
    }
    let em = |c: char| if (c as u32) < 0x2E80 { 0.55 } else { 1.0 };
    let max_em = (avail / size).max(1.0);
    let mut lines: Vec<String> = Vec::new();
    let mut cur = String::new();
    let mut w = 0.0f32;
    for c in s.chars() {
        let e = em(c);
        if w + e > max_em && !cur.is_empty() {
            lines.push(std::mem::take(&mut cur));
            w = 0.0;
        }
        cur.push(c);
        w += e;
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}