// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  fonts.rs - 内嵌 Noto Sans SC 字体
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
 *  任何系统字体。** 所以 `Family::Name("Noto Sans SC")` 在字体库里压根不存在，
 *  cosmic-text 找不到字形就退回 `.notdef` —— 渲染出来就是「豆腐块 □□□」。
 *
 *  这与「PE 里有没有装字体」**完全无关**：装没装都一样是方块。
 *
 *  ============================ 做法 ============================
 *  把一份 Noto Sans SC 的字节 **include 进 exe**，启动时用
 *  `iced::application(..).font(bytes)` 注册进 cosmic-text 的字体库，
 *  再把 `default_font` 指向它。这样彻底不依赖 PE / 系统装了任何字体。
 *
 *  字体由 Noto Sans SC 可变字体实例化为两份静态 TrueType（glyf 轮廓）：
 *    res/font/NotoSansSC-Regular.ttf（weight 400）
 *    res/font/NotoSansSC-Bold.ttf   （weight 700）
 *  两个文件 family 名都是 "Noto Sans SC"，fontdb 按「family + weight」选面。
 ******************************************************************************/

/// 内嵌字体字节（res/font/NotoSansSC-Regular.ttf，Noto Sans SC Regular）
pub const NOTO_REGULAR: &[u8] = include_bytes!("../res/font/NotoSansSC-Regular.ttf");

/// 内嵌**加粗**字体字节（res/font/NotoSansSC-Bold.ttf，Noto Sans SC Bold）。
/// 同 family "Noto Sans SC"、OS/2 weight=700 —— fontdb 按「family + weight」选中它。
pub const NOTO_BOLD: &[u8] = include_bytes!("../res/font/NotoSansSC-Bold.ttf");

/// 内嵌字体的 family 名。必须与字体文件里的 nameID=1 完全一致，
/// 否则 cosmic-text 按 family 找不到它，就又会变方块。
pub const FAMILY: &str = "Noto Sans SC";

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
/// ⚠️ 必须配合 main 里额外注册的 NOTO_BOLD（真 Bold 面）。实测
/// iced 0.13 / cosmic-text 对「请求 Bold 但库里只有 Regular」**不做合成加粗**，
/// 而是回退到 Iced-Icons.ttf（无汉字）→ 标题全变方块（面板标题/开始菜单标题）。
/// 两个面同名 "Noto Sans SC"、字重 400/700，cosmic-text 按请求字重选中对应面。
pub fn bold() -> Font {
    Font {
        family: Family::Name(FAMILY.into()),
        weight: Weight::Bold,
        ..Font::DEFAULT
    }
}