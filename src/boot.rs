// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  boot.rs - 启动加载界面
 *
 *  深灰底 + 居中单步提示（参考 EasyU 布局）：
 *      · 只显示当前正在执行的步骤标题，完成瞬间显示绿色对勾
 *      · 标题下方固定一行高度，长命令横向循环滚动；短命令直接完整显示
 *      · 屏幕底部显示版权信息
 ******************************************************************************/

use iced::alignment::Alignment;
use iced::widget::canvas::{self, Canvas, Frame};
use iced::widget::text::Style as TxStyle;
use iced::widget::{column, container, row, text, Space};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme};

use crate::fonts;
use crate::tools::StepState;
use crate::ui::slide_box;
use crate::App;
use crate::Message;

/// 与参考启动界面一致的深灰底、标题/命令/版权配色
const BOOT_BG: Color = Color::from_rgb(0.1686, 0.1725, 0.1843); // #2B2C2F
const BOOT_TITLE: Color = Color::from_rgb(0.8157, 0.8235, 0.8392); // #D0D2D6
const BOOT_CMD: Color = Color::from_rgb(0.7216, 0.7294, 0.7451); // #B8BABE
const BOOT_FOOT: Color = Color::from_rgb(0.5882, 0.5961, 0.6118); // #96989C
const BOOT_LINE: Color = Color::from_rgb(0.2588, 0.2667, 0.2824); // #424448
const BOOT_FAIL: Color = Color::from_rgb(0.8784, 0.3255, 0.3255); // #E05353
const BOOT_OK: Color = Color::from_rgb(0.2471, 0.7961, 0.3451); // #3FCB58

const COPYRIGHT: &str = "竹影清风制作 · 竹影清风属于 FirTeam · 最终版权归竹影清风所有";

pub fn view(app: &App) -> Element<'_, Message> {
    let s = app.scale.clamp(0.72, 1.6);
    let (vw, vh) = app.view_size();

    // 当前步骤：正在执行优先；步骤间短暂停顿显示刚完成的步骤
    let running = app
        .boot_steps
        .iter()
        .find(|r| r.state == StepState::Running);
    let last = app
        .boot_steps
        .iter()
        .rev()
        .find(|r| matches!(r.state, StepState::Done | StepState::Failed));

    let (title, cmd, check, failed) = if let Some(r) = running {
        (r.name.clone(), current_cmd(r), false, false)
    } else if let Some(r) = last {
        let done = r.state == StepState::Done;
        let failed = r.state == StepState::Failed;
        (r.name.clone(), current_cmd(r), done, failed)
    } else {
        (app.boot_title.clone(), app.boot_label.clone(), false, false)
    };

    // 与参考图一致：内容块约为屏宽 43%，水平居中，整体略高于屏幕中心
    let block_w = (560.0 * s).min((vw - 56.0 * s).max(80.0));
    let block_x = (vw - block_w) / 2.0;
    let indent = 30.0 * s;
    let content_w = (block_w - indent).max(40.0);
    let title_size = fit_size(&title, 25.0 * s, 14.0 * s, content_w);
    let title_h = 34.0 * s;
    let cmd_size = 15.5 * s;
    let cmd_h = 25.0 * s;
    let gap = 4.0 * s;
    let div_gap = 19.0 * s;
    let div_h = 1.0;
    let block_h = title_h + gap + cmd_h + div_gap + div_h;
    let top = ((vh - block_h) * 0.5 - 18.0 * s).max(10.0 * s);
    let div_y = top + title_h + gap + cmd_h + div_gap;

    let title_color = if failed { BOOT_FAIL } else { BOOT_TITLE };
    let cmd_color = if failed { BOOT_FAIL } else { BOOT_CMD };

    let title_line = container(
        text(title)
            .size(title_size)
            .font(fonts::regular())
            .style(move |_| TxStyle { color: Some(title_color), ..Default::default() }),
    )
    .width(Length::Fill)
    .height(Length::Fixed(title_h))
    .align_y(Alignment::Center)
    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: indent });

    let avail_w = content_w.max(20.0);
    let cmd_text = |body: String| {
        text(body)
            .size(cmd_size)
            .font(fonts::regular())
            .style(move |_| TxStyle { color: Some(cmd_color), ..Default::default() })
    };
    let text_w = est_text_width(&cmd, cmd_size);
    let cmd_body: Element<'_, Message> = if text_w <= avail_w {
        slide_box(avail_w, cmd_h, 0.0, 0.0, true, cmd_text(cmd))
    } else {
        let gap_w = 72.0 * s;
        let cycle = text_w + gap_w;
        let off = (app.boot_scroll_t * 38.0 * s) % cycle;
        let pair = row![
            cmd_text(cmd.clone()),
            Space::new(Length::Fixed(gap_w), Length::Fixed(cmd_h)),
            cmd_text(cmd),
        ]
        .spacing(0.0)
        .align_y(Alignment::Center);
        let inner = container(pair)
            .width(Length::Shrink)
            .height(Length::Fixed(cmd_h))
            .align_y(Alignment::Center);
        slide_box(avail_w, cmd_h, -off, 0.0, true, inner)
    };
    let cmd_line = container(cmd_body)
        .width(Length::Fill)
        .height(Length::Fixed(cmd_h))
        .align_x(Alignment::Start)
        .align_y(Alignment::Center)
        .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 0.0, left: indent });

    let divider = container(Space::new(Length::Fill, Length::Fixed(div_h)))
        .width(Length::Fill)
        .height(Length::Fixed(div_h))
        .style(|_| container::Style {
            background: Some(BOOT_LINE.into()),
            ..Default::default()
        });

    let block = column![title_line, Space::new(Length::Fill, Length::Fixed(gap)), cmd_line, Space::new(Length::Fill, Length::Fixed(div_gap)), divider]
        .spacing(0.0)
        .width(Length::Fixed(block_w))
        .height(Length::Fixed(block_h));

    let foot_size = fit_size(COPYRIGHT, 12.5 * s, 9.0 * s, (vw - 36.0 * s).max(80.0));
    let footer = container(
        text(COPYRIGHT)
            .size(foot_size)
            .font(fonts::regular())
            .style(|_| TxStyle { color: Some(BOOT_FOOT), ..Default::default() }),
    )
    .width(Length::Fill)
    .align_x(Alignment::Center)
    .padding(iced::Padding { top: 0.0, right: 0.0, bottom: 20.0 * s, left: 0.0 });

    let page = column![
        Space::new(Length::Fill, Length::Fixed(top)),
        container(block).width(Length::Fill).align_x(Alignment::Center),
        Space::new(Length::Fill, Length::Fill),
        footer,
    ]
    .spacing(0.0)
    .width(Length::Fill)
    .height(Length::Fill);

    let decor = BootDecor {
        s,
        block_x,
        block_w,
        title_mid: top + title_h / 2.0,
        div_y,
        check,
    };
    let bg = Canvas::new(decor)
        .width(Length::Fill)
        .height(Length::Fill);

    iced::widget::stack![bg, page].width(Length::Fill).height(Length::Fill).into()
}

/// 当前正在执行的命令行。exec_step 在每条动作开始前上报下标；
/// 一条命令刚执行完（下标 == 条数）时仍停在最后一条，避免这一行突然变空。
fn current_cmd(r: &crate::tools::BootStepUi) -> String {
    if r.cmds.is_empty() {
        return "正在执行…".to_string();
    }
    let idx = r.done.min(r.cmds.len() - 1);
    r.cmds[idx].clone()
}

struct BootDecor {
    s: f32,
    block_x: f32,
    block_w: f32,
    title_mid: f32,
    div_y: f32,
    check: bool,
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

        if self.check {
            let cx = self.block_x + 10.0 * self.s;
            let cy = self.title_mid;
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
        }

        frame.fill_rectangle(
            Point::new(self.block_x, self.div_y),
            Size::new(self.block_w, 1.0),
            BOOT_LINE,
        );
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