// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  fonts.rs - 内嵌 CJK 字体
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  ============================ 为什么必须内嵌 ============================
 *  iced 0.13 的**文字渲染**走 cosmic-text，而它的字体库在启动时是这么装的：
 *
 *      FontSystem {
 *          raw: cosmic_text::FontSystem::new_with_fonts([
 *              Source::Binary(include_bytes!("../fonts/Iced-Icons.ttf")),  // 只有图标字体
 *          ]),
 *          ...
 *      }
 *
 *  **整个 iced 家族里唯一调用 `fontdb.load_system_fonts()` 的地方是
 *  `iced_tiny_skia/src/vector.rs`（渲染 SVG 图片用的），文字这条路径根本不加载
 *  任何系统字体。** 所以 `Family::Name("Microsoft YaHei")` 在字体库里压根不存在，
 *  cosmic-text 找不到字形就退回 `.notdef` —— 渲染出来就是「豆腐块 □□□」。
 *
 *  这与「PE 里有没有装字体」**完全无关**：装没装都一样是方块。之前误以为是
 *  PE 缺 msyh.ttc，实测 PE 里有 msyh.ttc 且含 11210 个汉字，照样全方块。
 *  现象上「Breeze10 那行不方块」也是一致的：它是纯 ASCII，Iced-Icons.ttf
 *  恰好带了拉丁字形，而汉字字形一个都没有。
 *
 *  ============================ 做法 ============================
 *  把一份中文字体的字节 **include 进 exe**，启动时用
 *  `iced::application(..).font(bytes)` 注册进 cosmic-text 的字体库，
 *  再把 `default_font` 指向它。这样彻底不依赖 PE / 系统装了任何字体。
 *
 *  字体是 Microsoft YaHei 的**子集**（用 fontTools 生成，见项目内说明）：
 *  GB2312 全部 6763 个汉字 + ASCII + 通用标点 + 界面实际用字，
 *  去掉 hinting 后约 1.7 MB，family 已改名为 ZYWUI 与系统字体区分。
 ******************************************************************************/

/// 内嵌字体字节（res/font/zhw.ttf，子集化后的 Microsoft YaHei Regular）
pub const ZYWUI_TTF: &[u8] = include_bytes!("../res/font/zhw.ttf");

/// 内嵌**加粗**字体字节（res/font/zhw_bold.ttf，子集化后的 Microsoft YaHei Bold）。
/// 同 family "ZYWUI"、OS/2 weight=700 —— fontdb 按「family + weight」选中它。
pub const ZYWUI_BOLD_TTF: &[u8] = include_bytes!("../res/font/zhw_bold.ttf");

/// 内嵌字体的 family 名。必须与 res/font/zhw.ttf 里的 nameID=1 完全一致，
/// 否则 cosmic-text 按 family 找不到它，就又会变方块。
pub const FAMILY: &str = "ZYWUI";

use iced::font::{Family, Font, Weight};

/// 界面默认字体（Regular）。所有 `text(..)` 不指定字体时用它。
pub fn regular() -> Font {
    Font {
        family: Family::Name(FAMILY.into()),
        weight: Weight::Normal,
        ..Font::DEFAULT
    }
}

/// 加粗字体。用于标题类文字。
///
/// ⚠️ 必须配合 main 里额外注册的 ZYWUI_BOLD_TTF（真 Bold 面）。实测
/// iced 0.13 / cosmic-text 对「请求 Bold 但库里只有 Regular」**不做合成加粗**，
/// 而是回退到 Iced-Icons.ttf（无汉字）→ 标题全变方块（面板标题/开始菜单标题）。
/// 两个面同名 "ZYWUI"、字重 400/700，cosmic-text 按请求字重选中对应面。
pub fn bold() -> Font {
    Font {
        family: Family::Name(FAMILY.into()),
        weight: Weight::Bold,
        ..Font::DEFAULT
    }
}
