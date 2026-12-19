// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  icons.rs - 自绘矢量图标（iced canvas）
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  风格严格对齐设计稿「图标.html」：
 *      · 24 x 24 逻辑坐标系（viewBox 0 0 24 24）
 *      · 纯描边（fill = none），stroke-width = 1.5
 *      · 圆角矩形 rx=1.5~2，线端 / 拐角都是圆头
 *
 *  ============================ 重要：为什么全界面只有一个 Canvas ============================
 *  不能「一个图标一个 Canvas」。原因在 iced 0.13 + tiny-skia 后端的一个坐标系缺陷：
 *
 *      Canvas::draw 内部是
 *          renderer.with_translation(bounds.x, bounds.y, |r| program.draw(..))
 *      即渲染器已经被平移到图标所在位置；但我们用
 *          Frame::new(renderer, bounds.size())
 *      创建的 Frame，其 clip_bounds 永远是 Rectangle::with_size(size)，
 *      也就是**固定原点 (0,0)**，不含 bounds.x / bounds.y。
 *
 *      tiny-skia 后面把这个 (0,0,w,h) 当成绝对坐标用，导致两处出错：
 *        1) adjust_clip_mask 把裁剪蒙版设到窗口左上角 (0,0,w,h)
 *           → 图标被裁掉一部分（显示器少了底座线、四格缺了两格）
 *        2) Layer::damage 里 physical_bounds.intersection(group_bounds)
 *           里 group_bounds=(0,0,w,h) → damage 区域落到错误位置
 *           → 图标与文字错位、逐帧残影、排列混乱
 *
 *      这个偏移量随每个图标在窗口中的位置而变，所以越是靠右 / 靠下的图标偏得越厉害，
 *      单靠调布局参数永远修不掉。
 *
 *  修法：把图标合并进**覆盖整个窗口的 Canvas**（每张 canvas 都必须是
 *        (0,0,W,H)，这样它自己的 clip_bounds 才和实际位置自洽）。
 *        代价是图标坐标要自己算（见 ui.rs 的 build_shell_icons / build_menu_icons）。
 *
 *  现在用了**两张**覆盖全窗口的图标 canvas，只为了解决「谁盖谁」：
 *      · build_shell_icons —— 桌面网格图标 + 任务栏图标，垫在开始菜单卡片**下面**
 *      · build_menu_icons  —— 开始菜单行图标，盖在菜单卡片**上面**
 *  两张都覆盖整窗，所以都满足上面的自洽条件；不能用「小 canvas 只画菜单图标」，
 *  那样 clip_bounds 又会退回原点出错。
 ******************************************************************************/

use iced::widget::canvas::{self, Canvas, Frame, LineCap, LineJoin, Path, Stroke};
use iced::{Color, Element, Length, Point, Rectangle, Renderer, Size, Theme, mouse};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /* 桌面 */
    Pc,         // 此电脑（显示器）
    Backup,     // 系统备份还原（四格）
    BootFix,    // 引导修复（工具箱）
    Partition,  // 分区工具（磁盘分区）
    Dism,       // Dism++（层叠镜像）
    Key,        // 密码破解（锁）
    Browser,    // 浏览器（地球）
    Driver,     // 驱动（芯片）
    More,       // 更多工具（立方体）
    Breeze,     // Breeze10（三条风纹，微风掠过）
    /* 面板（右上角硬件 / 属性项） */
    Cpu,        // CPU（处理器）
    Board,      // 主板
    Ram,        // 内存
    Sign,       // 署名 / 品牌（对勾方块）
    /* 任务栏 */
    Start,      // 开始（四个空心圆角方块拼「田」）
    Palette,    // 切换主题（调色盘：盘体 + 拇指孔 + 颜料点）
    Refresh,    // 刷新系统（两段对向圆弧 + 箭头 = 同步）
    Restart,    // 重启（整圈弧 + 一个箭头）
    Module,     // 模块管理（齿轮）
    /* 托盘 */
    Volume,
    VolumeMute,
    Net,
    NetOff,
    Lang,       // 语言栏（键盘）
    Clock,
    Battery,
    BatteryLow,
    /* 其它 */
    Power,
    Info,
    /* 加载界面命令框状态（矢量绘制，不依赖字体字形 —— PE 下特殊符号会变方块） */
    StepPending, // ○ 未开始
    StepRunning, // ● 进行中
    StepDone,    // ✓ 完成
    StepFailed,  // ✗ 失败
    /* 任务栏「运行中程序」通用图标（一个窗口 + 标题栏） */
    AppWin,
    /* 开始菜单分类图标（按分类名动态匹配，见 icon_for_category） */
    Folder,     // 文件工具（文件夹）
    Disk,       // 硬盘工具（硬盘）
    Remote,     // 远程协助（显示器 + 两点连线）
}

/// 按分类名里的关键词动态匹配开始菜单分类图标。
/// 命中规则按「具体 → 宽泛」排序；都不命中的分类给一个通用方块图标（Icon::More），
/// 新增分类（改工具箱导出名）时不需要改代码。
pub fn icon_for_category(name: &str) -> Icon {
    let n = name.trim();
    if n.is_empty() {
        return Icon::More;
    }
    let rules: [(&[&str], Icon); 9] = [
        (&["备份", "还原", "恢复", "镜像"], Icon::Backup),
        (&["文件", "文档", "资源", "目录"], Icon::Folder),
        (&["硬盘", "磁盘", "分区", "Disk"], Icon::Disk),
        // 网络要排在硬件前面：「网络检测」不能被「检测」误判成硬件。
        (&["网络", "上网", "无线", "WiFi", "wifi", "网卡", "宽带", "浏览器"], Icon::Net),
        (&["远程", "协助", "远控"], Icon::Remote),
        (&["硬件", "检测", "驱动", "CPU", "主板", "内存"], Icon::Cpu),
        (&["系统", "维护", "优化", "清理", "修复", "引导", "启动"], Icon::Module),
        (&["安全", "杀毒", "密码", "破解"], Icon::Key),
        (&["未分类", "其他", "其它", "杂项"], Icon::More),
    ];
    for (keys, icon) in rules {
        if keys.iter().any(|k| n.contains(k)) {
            return icon;
        }
    }
    Icon::More
}

/// 一枚待绘制的图标：左上角绝对坐标 + 边长 + 可选底色。
#[derive(Debug, Clone, Copy)]
pub struct IconItem {
    pub icon: Icon,
    pub color: Color,
    pub x: f32,
    pub y: f32,
    pub size: f32,
    /// 可选底色块（铺满 size x size 的圆角方块）。
    /// 只给开始按钮的「田」用：打开态 = 强调色底 + 白字，悬停态 = 淡底 + 强调色字，
    /// 平时为 None（**不画底**，否则按钮一直顶着一块背景色）。
    pub tile: Option<Color>,
}

impl IconItem {
    pub fn new(icon: Icon, color: Color, cx: f32, cy: f32, size: f32) -> Self {
        Self { icon, color, x: cx - size / 2.0, y: cy - size / 2.0, size, tile: None }
    }

    /// 加一块底色（铺满整格）。
    pub fn tile(mut self, color: Color) -> Self {
        self.tile = Some(color);
        self
    }
}

/* ============================ 对外：整层图标控件 ============================ */
pub fn layer<'a, Message: 'a>(items: Vec<IconItem>) -> Element<'a, Message> {
    Canvas::new(IconLayer { items })
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

#[derive(Debug, Clone)]
pub struct IconLayer {
    pub items: Vec<IconItem>,
}

impl<Message> canvas::Program<Message> for IconLayer {
    type State = ();

    fn draw(
        &self,
        _state: &(),
        renderer: &Renderer,
        _theme: &Theme,
        bounds: Rectangle,
        _cursor: mouse::Cursor,
    ) -> Vec<canvas::Geometry> {
        let mut frame = Frame::new(renderer, bounds.size());
        for it in &self.items {
            let m = Map { s: it.size / 24.0, ox: it.x, oy: it.y };
            // 可选底板（只给开始按钮用，且只在菜单打开时才有值）：
            // 略微内缩成「方形按钮」，不要顶满整条任务栏高度。
            if let Some(bg) = it.tile {
                let tile = m.rr(2.0, 2.0, 20.0, 20.0, 4.0);
                frame.fill(&tile, bg);
            }
            draw_icon(&mut frame, &m, it.icon, it.color);
        }
        vec![frame.into_geometry()]
    }
}

/* ============================ 坐标映射 ============================ */
/// 把 24x24 设计稿坐标映射到实际控件像素。
/// ox / oy 为图形左上角的**绝对像素坐标**。
#[derive(Clone, Copy)]
struct Map {
    s: f32,
    ox: f32,
    oy: f32,
}

impl Map {
    fn pt(&self, x: f32, y: f32) -> Point {
        Point::new(self.ox + x * self.s, self.oy + y * self.s)
    }
    /// 圆角矩形
    fn rr(&self, x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
        Path::rounded_rectangle(
            self.pt(x, y),
            Size::new(w * self.s, h * self.s),
            (r * self.s).into(),
        )
    }
    /// 直线
    fn ln(&self, x1: f32, y1: f32, x2: f32, y2: f32) -> Path {
        Path::line(self.pt(x1, y1), self.pt(x2, y2))
    }
    /// 粗线段：用**闭合四边形填充**表示一条有宽度的线段（替代 Path::line + Stroke）。
    ///
    /// 为什么不能用描边：iced 0.13 + tiny-skia 下，描边之前会拿 **未描边的路径包围盒**
    /// 和图层做相交裁剪：
    ///     let Some(clip) = layer_bounds.intersection(&path.bounds()) else { return };
    /// 而 `Rectangle::intersection` 在任意一边为 0 时直接返回 None。水平 / 垂直直线的
    /// 包围盒高或宽恰好为 0 → **整条线被静默丢弃**。于是「此电脑的支架底座」
    /// 「芯片的 12 根引脚」「工具箱的十字」「地球的赤道」「立方体竖棱」「齿轮的
    /// 上下左右四根辐条」这类轴对齐直线全都不显示；斜线（有非零宽高）和圆弧正常。
    /// 改成填充四边形后包围盒非退化，裁剪判定通过，线条正常画出（两端由 line() 补圆点）。
    fn seg(&self, x1: f32, y1: f32, x2: f32, y2: f32) -> Path {
        let p1 = self.pt(x1, y1);
        let p2 = self.pt(x2, y2);
        let t = SW * self.s * 0.5;
        let (dx, dy) = (p2.x - p1.x, p2.y - p1.y);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 1e-3 {
            // 退化成一个点：直接画圆点
            return Path::circle(p1, t);
        }
        let (nx, ny) = (-dy / len * t, dx / len * t);
        Path::new(|b| {
            b.move_to(Point::new(p1.x + nx, p1.y + ny));
            b.line_to(Point::new(p2.x + nx, p2.y + ny));
            b.line_to(Point::new(p2.x - nx, p2.y - ny));
            b.line_to(Point::new(p1.x - nx, p1.y - ny));
            b.close();
        })
    }
    /// 折线（可选闭合）
    fn poly(&self, pts: &[(f32, f32)], close: bool) -> Path {
        let p = self;
        Path::new(|b| {
            b.move_to(p.pt(pts[0].0, pts[0].1));
            for q in &pts[1..] {
                b.line_to(p.pt(q.0, q.1));
            }
            if close {
                b.close();
            }
        })
    }
    fn circle(&self, cx: f32, cy: f32, r: f32) -> Path {
        Path::circle(self.pt(cx, cy), r * self.s)
    }
    /// 圆点（实心）
    fn dot(&self, cx: f32, cy: f32, r: f32) -> Path {
        Path::circle(self.pt(cx, cy), r * self.s)
    }
}

/// 圆弧采样成折线。角度单位弧度，0 = 正右方，y 轴向下，所以 -PI/2 是正上方。
fn arc_pts(cx: f32, cy: f32, r: f32, a0: f32, a1: f32, n: usize) -> Vec<(f32, f32)> {
    let mut v = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let a = a0 + (a1 - a0) * t;
        v.push((cx + r * a.cos(), cy + r * a.sin()));
    }
    v
}

/// 椭圆弧采样（用来画地球的经线）
fn ell_pts(cx: f32, cy: f32, rx: f32, ry: f32, a0: f32, a1: f32, n: usize) -> Vec<(f32, f32)> {
    let mut v = Vec::with_capacity(n + 1);
    for i in 0..=n {
        let t = i as f32 / n as f32;
        let a = a0 + (a1 - a0) * t;
        v.push((cx + rx * a.sin(), cy - ry * a.cos()));
    }
    v
}

/* ============================ 绘制 ============================ */
const SW: f32 = 1.5; // 设计稿描边宽度

fn draw_icon(frame: &mut Frame, m: &Map, icon: Icon, color: Color) {
    let stroke = |f: &mut Frame, p: &Path| {
        f.stroke(
            p,
            Stroke::default()
                .with_color(color)
                .with_width(SW * m.s)
                .with_line_cap(LineCap::Round)
                .with_line_join(LineJoin::Round),
        );
    };
    let fill = |f: &mut Frame, p: &Path| f.fill(p, color);
    let s = |f: &mut Frame, pts: &[(f32, f32)]| stroke(f, &m.poly(pts, false));
    // 所有直线统一走「填充四边形 + 两端圆点」，绕开轴对齐直线包围盒退化被丢弃的 bug
    let line = |f: &mut Frame, x1: f32, y1: f32, x2: f32, y2: f32| {
        f.fill(&m.seg(x1, y1, x2, y2), color);
        let r = SW * 0.5; // 圆头半径（设计稿单位，dot 内部会乘 m.s）
        f.fill(&m.dot(x1, y1, r), color);
        f.fill(&m.dot(x2, y2, r), color);
    };
    // 箭头（V 形 + 圆头）：`dir` = 箭头**指向**的角度（弧度，y 向下）。
    let arrow = |f: &mut Frame, x: f32, y: f32, dir: f32| {
        let len = 3.3;
        let spread = 0.62;
        let p1 = (x - len * (dir - spread).cos(), y - len * (dir - spread).sin());
        let p2 = (x - len * (dir + spread).cos(), y - len * (dir + spread).sin());
        line(f, x, y, p1.0, p1.1);
        line(f, x, y, p2.0, p2.1);
    };

    match icon {
        /* ---------- 此电脑：显示器 ---------- */
        Icon::Pc => {
            stroke(frame, &m.rr(3.0, 4.0, 18.0, 12.0, 2.0));
            line(frame, 12.0, 16.0, 12.0, 20.0);
            line(frame, 8.0, 20.0, 16.0, 20.0);
        }

        /* ---------- 四格：备份还原（跟随主色描边，对齐设计稿） ---------- */
        Icon::Backup => {
            stroke(frame, &m.rr(3.0, 3.0, 8.0, 8.0, 1.5));
            stroke(frame, &m.rr(13.0, 3.0, 8.0, 8.0, 1.5));
            stroke(frame, &m.rr(3.0, 13.0, 8.0, 8.0, 1.5));
            stroke(frame, &m.rr(13.0, 13.0, 8.0, 8.0, 1.5));
        }

        /* ---------- 开始按钮：可选强调色底 tile + 「田」 ---------- */
        Icon::Start => {
            // 底板由 IconItem.tile 在外层循环里铺（**只有菜单打开时才铺**）。
            // 这里只画「田」，颜色 = IconItem.color：
            //   菜单打开 → 白字（压在强调色 tile 上）
            //   平时     → 强调色字（直接画在任务栏上，不再有背景色）
            // 「田」占整格 55%，跟随任务栏高度自动缩放（高分屏栏变高，田不会还那么小）
            let full = m.s * 24.0;
            let g = full * 0.55;
            let s2 = g / 24.0;
            let q = Map {
                s: s2,
                ox: m.ox + (full - g) / 2.0,
                oy: m.oy + (full - g) / 2.0,
            };
            let w = |f: &mut Frame, p: &Path| {
                f.stroke(
                    p,
                    Stroke::default()
                        .with_color(color)
                        .with_width(SW * s2)
                        .with_line_cap(LineCap::Round)
                        .with_line_join(LineJoin::Round),
                )
            };
            w(frame, &q.rr(3.0, 3.0, 8.0, 8.0, 1.5));
            w(frame, &q.rr(13.0, 3.0, 8.0, 8.0, 1.5));
            w(frame, &q.rr(3.0, 13.0, 8.0, 8.0, 1.5));
            w(frame, &q.rr(13.0, 13.0, 8.0, 8.0, 1.5));
        }

        /* ---------- 密码破解：锁（对齐设计稿：右侧立腿 + 顶部半圆提手，左端止于 (8,9)） ---------- */
        Icon::Key => {
            stroke(frame, &m.rr(6.0, 13.0, 12.0, 7.0, 2.0));
            let mut pts = vec![(14.0, 13.0), (14.0, 9.0)];
            pts.extend(arc_pts(11.0, 9.0, 3.0, 0.0, -std::f32::consts::PI, 18));
            // 设计稿路径在 (8,9) 结束，不再向下连回锁体（与 图标.html 一致）
            s(frame, &pts);
        }

        /* ---------- 驱动：芯片 ---------- */
        Icon::Driver => {
            stroke(frame, &m.rr(6.0, 6.0, 12.0, 12.0, 1.5));
            let ticks: [(f32, f32, f32, f32); 12] = [
                (12.0, 2.0, 12.0, 4.0),
                (12.0, 20.0, 12.0, 22.0),
                (2.0, 12.0, 4.0, 12.0),
                (20.0, 12.0, 22.0, 12.0),
                (8.0, 2.0, 8.0, 4.0),
                (16.0, 2.0, 16.0, 4.0),
                (8.0, 20.0, 8.0, 22.0),
                (16.0, 20.0, 16.0, 22.0),
                (2.0, 8.0, 4.0, 8.0),
                (2.0, 16.0, 4.0, 16.0),
                (20.0, 8.0, 22.0, 8.0),
                (20.0, 16.0, 22.0, 16.0),
            ];
            for t in ticks {
                line(frame, t.0, t.1, t.2, t.3);
            }
        }

        /* ---------- CPU：处理器（面板） ---------- */
        Icon::Cpu => {
            stroke(frame, &m.rr(5.0, 5.0, 14.0, 14.0, 2.0));
            stroke(frame, &m.rr(9.0, 9.0, 6.0, 6.0, 1.0));
            let pins: [(f32, f32, f32, f32); 4] = [
                (12.0, 2.0, 12.0, 4.0),
                (12.0, 20.0, 12.0, 22.0),
                (2.0, 12.0, 4.0, 12.0),
                (20.0, 12.0, 22.0, 12.0),
            ];
            for p in pins {
                line(frame, p.0, p.1, p.2, p.3);
            }
        }

        /* ---------- 主板（面板） ---------- */
        Icon::Board => {
            stroke(frame, &m.rr(3.0, 5.0, 18.0, 14.0, 1.5));
            fill(frame, &m.rr(6.0, 8.5, 5.0, 5.0, 0.5));
            fill(frame, &m.rr(14.0, 8.5, 5.0, 5.0, 0.5));
            fill(frame, &m.rr(6.0, 16.0, 7.0, 2.5, 0.4));
            fill(frame, &m.dot(19.0, 7.0, 0.8));
            fill(frame, &m.dot(19.0, 17.0, 0.8));
        }

        /* ---------- 内存（面板） ---------- */
        Icon::Ram => {
            stroke(frame, &m.rr(3.0, 6.0, 18.0, 11.0, 1.5));
            fill(frame, &m.rr(10.5, 6.0, 1.5, 2.2, 0.3));
            fill(frame, &m.rr(7.0, 9.0, 9.0, 3.0, 0.5));
            for x in [5.0_f32, 8.0, 11.0, 14.0, 17.0] {
                line(frame, x, 17.0, x, 19.6);
            }
        }

        /* ---------- 署名 / 品牌（面板） ---------- */
        Icon::Sign => {
            stroke(frame, &m.rr(4.0, 4.0, 16.0, 16.0, 3.0));
            line(frame, 8.5, 12.5, 11.0, 15.0);
            line(frame, 11.0, 15.0, 16.0, 9.0);
        }

        /* ---------- 引导修复：工具箱 ---------- */
        Icon::BootFix => {
            stroke(frame, &m.rr(4.0, 9.0, 16.0, 11.0, 1.5));
            let mut pts = vec![(8.0, 9.0), (8.0, 7.0)];
            pts.extend(arc_pts(10.0, 7.0, 2.0, std::f32::consts::PI, 1.5 * std::f32::consts::PI, 10));
            pts.push((14.0, 5.0));
            pts.extend(arc_pts(14.0, 7.0, 2.0, 1.5 * std::f32::consts::PI, 2.0 * std::f32::consts::PI, 10));
            pts.push((16.0, 9.0));
            s(frame, &pts);
            // 箱体正面的十字（轴对齐直线，必须走 line()）
            line(frame, 12.0, 12.5, 12.0, 17.0);
            line(frame, 9.5, 14.5, 14.5, 14.5);
        }

        /* ---------- 分区工具：磁盘 + 分区线 ---------- */
        Icon::Partition => {
            stroke(frame, &m.rr(3.0, 4.0, 18.0, 16.0, 2.0));
            line(frame, 9.5, 4.0, 9.5, 20.0);
            line(frame, 9.5, 12.0, 21.0, 12.0);
        }

        /* ---------- Dism++：层叠镜像 ---------- */
        Icon::Dism => {
            stroke(frame, &m.rr(3.0, 8.0, 13.0, 13.0, 2.0));
            stroke(frame, &m.rr(8.0, 3.0, 13.0, 13.0, 2.0));
        }

        /* ---------- 浏览器：地球 ---------- */
        Icon::Browser => {
            stroke(frame, &m.circle(12.0, 12.0, 8.0));
            line(frame, 4.0, 12.0, 20.0, 12.0); // 赤道（水平线）
            s(frame, &ell_pts(12.0, 12.0, 4.0, 8.0, 0.0, 2.0 * std::f32::consts::PI, 28));
        }

        /* ---------- 更多工具：立方体 ---------- */
        Icon::More => {
            let cube = [
                (12.0, 2.5),
                (20.5, 7.25),
                (20.5, 16.75),
                (12.0, 21.5),
                (3.5, 16.75),
                (3.5, 7.25),
            ];
            stroke(frame, &m.poly(&cube, true));
            // 立方体内部「Y」形棱（等轴测）：中心(12,11.5) 向下到**底顶点**，
            // 再向左右上顶点各一条。竖棱是「中心→底顶点」，不是「顶顶点→中心」——
            // 后者会把顶面菱形劈成两个三角形（用户反馈的「竖线位置错了」就是这个）。
            line(frame, 12.0, 11.5, 12.0, 21.5);
            line(frame, 12.0, 11.5, 20.5, 7.25);
            line(frame, 12.0, 11.5, 3.5, 7.25);
        }

        /* ---------- Breeze10：三条风纹（圆弧收尾的横线，微风掠过） ---------- */
        Icon::Breeze => {
            // 三条由短到长、尾部向上勾的「风」线：用多段折线近似圆弧
            let w1 = [(3.0, 8.0), (13.0, 8.0), (15.5, 6.5)];
            let w2 = [(3.0, 12.0), (18.5, 12.0), (21.0, 10.0)];
            let w3 = [(3.0, 16.0), (11.0, 16.0)];
            stroke(frame, &m.poly(&w1, false));
            stroke(frame, &m.poly(&w2, false));
            stroke(frame, &m.poly(&w3, false));
        }

        /* ---------- 切换主题：调色板 ----------
         * 重画（原来只是「圆 + 4 个点」，20px 下认不出是调色盘）：
         *   盘体 = 微微右倾的椭圆（画家的调色板从来不是正圆），
         *   右下开一个小的拇指孔（空心圆），左上一串 4 个颜料点。
         * 这三样凑齐才一眼能读成「调色板」，比加任何花纹都管用。
         * ⚠️ 只能有**一个** Icon::Palette 分支：之前留了旧分支在上面，
         *    match 先命中旧的，新画的那个成了不可达代码 —— 界面上看到的一直是旧的。 */
        Icon::Palette => {
            use std::f32::consts::PI;
            let (rx, ry, rot) = (8.5f32, 7.3f32, -0.30f32);
            let mut body = Vec::with_capacity(73);
            for i in 0..=72 {
                let t = i as f32 / 72.0 * 2.0 * PI;
                let (ex, ey) = (rx * t.cos(), ry * t.sin());
                body.push((
                    12.0 + ex * rot.cos() - ey * rot.sin(),
                    12.0 + ex * rot.sin() + ey * rot.cos(),
                ));
            }
            s(frame, &body);
            // 拇指孔：完全落在盘体内部，不能碰到轮廓（碰到就成了 "©"）
            stroke(frame, &m.circle(14.4, 13.6, 1.6));
            // 颜料点：沿左上弧线排开
            for k in 0..4 {
                let a = -2.95 + k as f32 * 0.46;
                fill(
                    frame,
                    &m.dot(11.6 + 4.9 * a.cos(), 11.6 + 4.9 * a.sin(), 1.15),
                );
            }
        }

        /* ---------- 刷新系统：两段对向圆弧 + 双箭头（同步符号） ----------
         * 特意和「重启」区分：重启是一整圈只有一个箭头，刷新有两个箭头。 */
        Icon::Refresh => {
            use std::f32::consts::PI;
            let r = 7.4f32;
            let (a0, a1) = (-2.55f32, -0.68f32);
            let (b0, b1) = (a0 + PI, a1 + PI);
            s(frame, &arc_pts(12.0, 12.0, r, a0, a1, 18));
            s(frame, &arc_pts(12.0, 12.0, r, b0, b1, 18));
            arrow(frame, 12.0 + r * a1.cos(), 12.0 + r * a1.sin(), a1 + PI * 0.5);
            arrow(frame, 12.0 + r * b1.cos(), 12.0 + r * b1.sin(), b1 + PI * 0.5);
        }

        /* ---------- 重启：整圈弧（留一小口）+ 一个箭头 ---------- */
        Icon::Restart => {
            use std::f32::consts::PI;
            let r = 7.6f32;
            let gap = 0.25f32; // 开口约 29°，箭头正好落在缺口里
            let a0 = -0.90f32 + gap;
            let a1 = -0.90f32 - gap + 2.0 * PI;
            s(frame, &arc_pts(12.0, 12.0, r, a0, a1, 44));
            arrow(frame, 12.0 + r * a1.cos(), 12.0 + r * a1.sin(), a1 + PI * 0.5);
        }

        /* ---------- 模块管理：齿轮 ---------- */
        Icon::Module => {
            stroke(frame, &m.circle(12.0, 12.0, 5.6));
            stroke(frame, &m.circle(12.0, 12.0, 2.2));
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::PI / 4.0;
                // 8 根辐条里有 4 根是轴对齐的（水平 / 垂直），必须走 line()
                line(
                    frame,
                    12.0 + 5.6 * a.cos(),
                    12.0 + 5.6 * a.sin(),
                    12.0 + 8.6 * a.cos(),
                    12.0 + 8.6 * a.sin(),
                );
            }
        }

        /* ---------- 音量 ---------- */
        Icon::Volume | Icon::VolumeMute => {
            let spk = [
                (4.0, 9.5),
                (8.0, 9.5),
                (12.0, 5.0),
                (12.0, 19.0),
                (8.0, 14.5),
                (4.0, 14.5),
            ];
            stroke(frame, &m.poly(&spk, true));
            if icon == Icon::Volume {
                s(frame, &arc_pts(11.5, 12.0, 5.5, -0.72, 0.72, 12));
                s(frame, &arc_pts(11.5, 12.0, 8.6, -0.72, 0.72, 14));
            } else {
                line(frame, 16.0, 9.5, 21.0, 14.5);
                line(frame, 21.0, 9.5, 16.0, 14.5);
            }
        }

        /* ---------- 网络 ---------- */
        Icon::Net | Icon::NetOff => {
            s(frame, &arc_pts(12.0, 18.6, 4.2, -2.36, -0.78, 12));
            s(frame, &arc_pts(12.0, 18.6, 8.4, -2.36, -0.78, 16));
            s(frame, &arc_pts(12.0, 18.6, 12.6, -2.36, -0.78, 20));
            fill(frame, &m.dot(12.0, 18.6, 1.35));
            if icon == Icon::NetOff {
                line(frame, 4.0, 4.0, 20.0, 20.0);
            }
        }

        /* ---------- 语言栏：键盘 ---------- */
        Icon::Lang => {
            stroke(frame, &m.rr(2.0, 6.0, 20.0, 12.0, 2.0));
            let keys: [(f32, f32, f32, f32); 4] = [
                (5.0, 9.0, 2.0, 2.0),
                (9.0, 9.0, 2.0, 2.0),
                (13.0, 9.0, 2.0, 2.0),
                (17.0, 9.0, 2.0, 2.0),
            ];
            for k in keys {
                fill(frame, &m.rr(k.0, k.1, k.2, k.3, 0.5));
            }
            fill(frame, &m.rr(5.0, 13.0, 5.0, 2.0, 0.5));
            fill(frame, &m.rr(12.0, 13.0, 7.0, 2.0, 0.5));
        }

        /* ---------- 时钟 ---------- */
        Icon::Clock => {
            stroke(frame, &m.circle(12.0, 12.0, 8.5));
            line(frame, 12.0, 6.8, 12.0, 12.0);
            line(frame, 12.0, 12.0, 15.6, 13.6);
        }

        /* ---------- 电池 ---------- */
        Icon::Battery | Icon::BatteryLow => {
            stroke(frame, &m.rr(2.0, 7.0, 17.0, 10.0, 2.0));
            fill(frame, &m.rr(20.0, 10.5, 2.0, 3.0, 0.6));
            if icon == Icon::Battery {
                fill(frame, &m.rr(4.0, 9.0, 9.0, 6.0, 1.0));
            } else {
                fill(frame, &m.rr(4.0, 9.0, 3.0, 6.0, 1.0));
            }
        }

        /* ---------- 电源 ---------- */
        Icon::Power => {
            let pts = arc_pts(12.0, 12.6, 7.5, -1.20, 2.0 * std::f32::consts::PI - 1.94, 30);
            s(frame, &pts);
            line(frame, 12.0, 3.4, 12.0, 11.6);
        }

        /* ---------- 信息 ---------- */
        Icon::Info => {
            stroke(frame, &m.circle(12.0, 12.0, 8.5));
            fill(frame, &m.dot(12.0, 8.0, 1.15));
            line(frame, 12.0, 11.0, 12.0, 16.5);
        }

        /* ---------- 加载界面：命令框状态图形（纯矢量，任何字体缺失都不影响） ---------- */
        Icon::StepPending => {
            // ○ 空心圆
            ring(frame, &m, color, 7.0, 2.0);
        }
        Icon::StepRunning => {
            // ● 细圆环 + 实心圆心（比纯实心圆更容易和「完成」的对勾区分）
            ring(frame, &m, color, 7.0, 2.0);
            fill(frame, &m.dot(12.0, 12.0, 3.2));
        }
        Icon::StepDone => {
            // ✓ 对勾：走「填充四边形 + 圆头」（seg_thick），
            //   绕开 tiny-skia 下细/轴对齐描边包围盒退化被丢弃的坑（见 Map::seg 注释）
            seg_thick(frame, &m, color, 6.2, 12.7, 10.3, 16.6, 2.2);
            seg_thick(frame, &m, color, 10.3, 16.6, 17.8, 7.5, 2.2);
        }
        Icon::StepFailed => {
            // ✗ 叉
            seg_thick(frame, &m, color, 6.8, 6.8, 17.2, 17.2, 2.2);
            seg_thick(frame, &m, color, 17.2, 6.8, 6.8, 17.2, 2.2);
        }

        /* ---------- 任务栏：运行中程序的通用窗口图标 ---------- */
        Icon::AppWin => {
            // 外框（圆角矩形用四条边拼，避免依赖圆角路径 API 的差异）
            let (l, r, t, b) = (4.0, 20.0, 5.5, 18.5);
            seg_thick(frame, &m, color, l, t, r, t, 1.8);      // 上边
            seg_thick(frame, &m, color, l, b, r, b, 1.8);      // 下边
            seg_thick(frame, &m, color, l, t, l, b, 1.8);      // 左边
            seg_thick(frame, &m, color, r, t, r, b, 1.8);      // 右边
            // 标题栏分隔线 + 三个「窗口按钮」小点，一眼看出是「一个应用窗口」
            seg_thick(frame, &m, color, l + 1.0, t + 3.6, r - 1.0, t + 3.6, 1.2);
            for i in 0..3 {
                let cx = l + 3.0 + i as f32 * 3.6;
                fill(frame, &m.dot(cx, t + 1.8, 0.85));
            }
        }

        /* ---------- 文件工具：文件夹 ---------- */
        Icon::Folder => {
            // 顶部标签页 + 圆角文件夹体（同 Pc 用圆角矩形描边，避开轴对齐细线问题）
            stroke(frame, &m.rr(4.5, 4.5, 8.0, 3.5, 1.0));
            stroke(frame, &m.rr(3.5, 7.0, 17.0, 12.5, 2.0));
        }

        /* ---------- 硬盘工具：硬盘盒 ---------- */
        Icon::Disk => {
            // 下半部机身
            stroke(frame, &m.rr(3.5, 11.5, 17.0, 7.5, 1.8));
            // 上半部斜顶（梯形）
            stroke(frame, &m.poly(&[(5.5, 4.5), (18.5, 4.5), (20.5, 11.5), (3.5, 11.5)], true));
            // 状态灯
            fill(frame, &m.dot(7.0, 15.2, 0.95));
            fill(frame, &m.dot(10.0, 15.2, 0.95));
        }

        /* ---------- 远程协助：显示器 + 两端点连线 ---------- */
        Icon::Remote => {
            stroke(frame, &m.rr(3.0, 4.5, 18.0, 11.5, 2.0));
            line(frame, 12.0, 16.0, 12.0, 19.0);
            line(frame, 8.0, 19.5, 16.0, 19.5);
            // 屏幕里两个点连起来 = 远程连接
            line(frame, 8.3, 10.4, 15.7, 10.4);
            fill(frame, &m.dot(8.3, 10.4, 1.5));
            fill(frame, &m.dot(15.7, 10.4, 1.5));
        }
    }
}

/// 加粗线段：填充四边形 + 两端圆点（与 Map::seg 同一手法，只是线宽可指定）。
/// 轴对齐直线用描边会被 tiny-skia 的包围盒裁剪丢掉，所以统一走填充。
fn seg_thick(
    frame: &mut Frame,
    m: &Map,
    color: Color,
    x1: f32,
    y1: f32,
    x2: f32,
    y2: f32,
    w: f32,
) {
    let p1 = m.pt(x1, y1);
    let p2 = m.pt(x2, y2);
    let t = w * m.s * 0.5;
    let (dx, dy) = (p2.x - p1.x, p2.y - p1.y);
    let len = (dx * dx + dy * dy).sqrt();
    if len < 1e-3 {
        frame.fill(&Path::circle(p1, t), color);
        return;
    }
    let (nx, ny) = (-dy / len * t, dx / len * t);
    let path = Path::new(|b| {
        b.move_to(Point::new(p1.x + nx, p1.y + ny));
        b.line_to(Point::new(p2.x + nx, p2.y + ny));
        b.line_to(Point::new(p2.x - nx, p2.y - ny));
        b.line_to(Point::new(p1.x - nx, p1.y - ny));
        b.close();
    });
    frame.fill(&path, color);
    frame.fill(&Path::circle(p1, t), color);
    frame.fill(&Path::circle(p2, t), color);
}

/// 指定线宽的圆环（描边圆本身不是轴对齐退化图形，可以安全用 Stroke）
fn ring(frame: &mut Frame, m: &Map, color: Color, r: f32, w: f32) {
    frame.stroke(
        &m.circle(12.0, 12.0, r),
        Stroke::default()
            .with_color(color)
            .with_width(w * m.s)
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn category_icons_match_current_groups() {
        assert_eq!(icon_for_category("备份还原"), Icon::Backup);
        assert_eq!(icon_for_category("文件工具"), Icon::Folder);
        assert_eq!(icon_for_category("硬件检测"), Icon::Cpu);
        assert_eq!(icon_for_category("硬盘工具"), Icon::Disk);
        assert_eq!(icon_for_category("系统维护"), Icon::Module);
        assert_eq!(icon_for_category("网络工具"), Icon::Net);
        assert_eq!(icon_for_category("远程协助"), Icon::Remote);
        assert_eq!(icon_for_category("未分类"), Icon::More);
    }

    #[test]
    fn category_icon_rules_prefer_specific_keys() {
        // 「网络检测」不能被「检测」抢成硬件
        assert_eq!(icon_for_category("网络检测"), Icon::Net);
        assert_eq!(icon_for_category("系统备份还原"), Icon::Backup);
        assert_eq!(icon_for_category("  磁盘分区  "), Icon::Disk);
        // 不认识的分类兜底为通用图标
        assert_eq!(icon_for_category("神秘分类"), Icon::More);
        assert_eq!(icon_for_category(""), Icon::More);
    }
}
