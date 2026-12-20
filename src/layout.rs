// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  layout.rs - 桌面图标网格布局计算
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  为什么单独一个文件：
 *  桌面图标占位、图标层坐标两处都要用同一套「格尺寸 / 格数 / 坐标」算法，
 *  必须共用同一个实现，否则改了一处另一处就错位（之前就踩过这个坑）。
 *
 *  核心思想：**复刻 Windows 桌面网格**。
 *  1. 格宽 76、垂直节距 98.67、字号 12 与图标中心/文字起点全部是逻辑像素常量，
 *     不随窗口分辨率缩放 —— Windows 桌面图标大小/网格在不同分辨率下
 *     同样只跟系统 DPI 走（iced 已把逻辑像素折算成物理像素）。
 *     矢量图标按反馈收紧到 44（Windows 48 画布自带内边距，项目描边图标会画满）。
 *  2. 网格从左上角按 Windows 实测偏移铺开，并额外在四边保留 DESK_PAD_X/Y 安全边距
 *     （选中灰框画满整个格子，不能贴屏幕边缘被裁切）；每列优先向下填满，
 *     真的放不下才向右开新列；若只差一点就放满一列，纵向节距可在
 *     [DESK_MIN_ROW_STEP, DESK_ITEM_H] 内略压缩以多放一行。
 *  3. 图标按**列优先**从上往下填格：先把第一列填到最满，再填下一列（接近 Windows
 *     桌面自动排列，避免下方还有空间就提前排到第二列）。
 ******************************************************************************/

use crate::theme::*;

/// 网格计算结果：格尺寸、网格行列数、图标/文字尺寸、格子坐标与格间距。
#[derive(Debug, Clone, Copy)]
pub struct DeskGrid {
    /// 网格实际占用的列数 / 每列格数（由可用空间与图标数算出）
    pub cols: usize,
    pub rows: usize,
    /// 单格宽 / 高（= Windows 水平/垂直节距，固定逻辑像素）
    pub cell_w: f32,
    pub cell_h: f32,
    /// 横向 / 纵向格间距（Windows 网格节距已含间距，恒为 0）
    pub h_gap: f32,
    pub v_gap: f32,
    /// 网格左上角外边距（Windows 实测首项偏移）
    pub pad_x: f32,
    pub pad_y: f32,
    /// 图标边长、名称字号、图标与名称间距
    pub icon: f32,
    pub font: f32,
    pub icon_gap: f32,
    /// 名称占位（固定两行高，单行也顶对齐，与 Windows 一致）
    pub label_h: f32,
    /// 格顶到图标顶的留白（让 44 图标的中心落在 Windows 图标矩形中心 25.33 logical）
    pub pad_top: f32,
    /// 每格左上角（客户区坐标），按列优先展开；最多存 64 格（够桌面图标用）
    pub cells: [(f32, f32); 64],
}

/// 客户区逻辑尺寸。
///
/// iced 的 `window::resize_events()` / `window::get_size()` 返回的就是**逻辑像素**
/// （winit 已按 scale factor 折算），所以这里直接原样返回，**不要再除 DPI** ——
/// 早期版本多除了一次，导致高 DPI 下界面被缩小、图标与文字分离。
pub fn logical_size(w: u32, h: u32, _scale: f32) -> (f32, f32) {
    (w as f32, h as f32)
}

/// 计算桌面网格。view_w/view_h 为客户区逻辑尺寸，bar_h 为任务栏高，
/// count 为桌面图标总数（只用于把网格横向列数钳到实际需要的列数）。
pub fn desk_grid(view_w: f32, view_h: f32, bar_h: f32, count: usize) -> DeskGrid {
    // 列优先填满：每列尽量向下塞到紧凑下限；真的放不下才开新列。
    // 高分辨率通过「一列放更多行」自然重排，见下方 rows / cols 计算。
    let _ = view_w;
    // 全部为 Windows 实测逻辑常量，不随分辨率缩放（DPI 由 iced 统一折算）。
    let cell_w = DESK_ITEM_W;
    let h_gap = 0.0;
    let v_gap = 0.0;
    let pad_x = DESK_PAD_X;
    let pad_y = DESK_PAD_Y;
    let icon = DESK_ICON;
    let font = DESK_FONT;
    let icon_gap = DESK_LABEL_GAP;
    let label_h = DESK_LABEL_H;
    let pad_top = DESK_ICON_TOP;

    // 可用高：扣掉任务栏与上下顶距；横向按 Windows 网格节距从左贴边铺开。
    let avail_h = (view_h - bar_h - pad_y * 2.0).max(1.0);
    // 优先向下填满：先按紧凑下限算出最多能放几行；只有当可用高足够时，
    // 才从标准节距 98.67 轻微压缩到 94~98.67 之间来多塞一行，避免「下面还有
    // 空隙却提前换到第二列」。减到 94 以下就不硬塞，保证图标与文字不贴撞。
    let wanted_rows = (avail_h / DESK_MIN_ROW_STEP).floor().max(1.0) as usize;
    let rows = wanted_rows.min(count.max(1)).clamp(1, 64);
    let cols = if count == 0 {
        1
    } else {
        ((count + rows - 1) / rows).clamp(1, 64)
    };
    let cell_h = (avail_h / rows as f32).min(DESK_ITEM_H).max(DESK_MIN_ROW_STEP);

    let mut cells = [(0.0f32, 0.0f32); 64];
    for i in 0..count.min(64) {
        let col = i / rows;
        let row = i % rows;
        cells[i] = (
            pad_x + col as f32 * cell_w,
            pad_y + row as f32 * cell_h,
        );
    }

    DeskGrid {
        cols,
        rows,
        cell_w,
        cell_h,
        h_gap,
        v_gap,
        pad_x,
        pad_y,
        icon,
        font,
        icon_gap,
        label_h,
        pad_top,
        cells,
    }
}

/// 第 n 个图标在网格里的图标中心（格内水平居中 + 整体垂直居中），
/// 与 build_desktop 的格内布局严格同源；返回 None 表示超出已存格子范围。
pub fn cell_center(grid: &DeskGrid, idx: usize) -> Option<(f32, f32)> {
    let (x, y) = *grid.cells.get(idx)?;
    Some((
        x + grid.cell_w / 2.0,
        y + grid.pad_top + grid.icon / 2.0,
    ))
}

/// 网格实际占用的宽 / 高（从左上角首格到右下角末格，不含外边距）
pub fn grid_extent(grid: &DeskGrid) -> (f32, f32) {
    let w = grid.cols as f32 * grid.cell_w
        + (grid.cols.saturating_sub(1)) as f32 * grid.h_gap;
    let h = grid.rows as f32 * grid.cell_h
        + (grid.rows.saturating_sub(1)) as f32 * grid.v_gap;
    (w, h)
}

/// 桌面图标名称拆行：最多两行、每行不超过 `max_chars` 个字符。
/// 超出一行但不超过两行容量时左右均分（8 字 → 4+4），超过两行容量时第二行末尾省略。
/// UI 逐行渲染为独立 Text 并水平居中，避免 iced 折行段落第二行贴左的问题。
pub fn desktop_label_lines(name: &str, max_chars: usize) -> (String, Option<String>) {
    let cap = max_chars.max(2);
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= cap {
        return (name.to_string(), None);
    }
    if chars.len() <= cap * 2 {
        let first = (chars.len() + 1) / 2;
        (
            chars[..first].iter().collect(),
            Some(chars[first..].iter().collect()),
        )
    } else {
        let mut second: String = chars[cap..cap * 2 - 1].iter().collect();
        second.push('…');
        (chars[..cap].iter().collect(), Some(second))
    }
}

/// 网格能放下的图标总数（含列优先展开后的全部格子）
pub fn grid_capacity(grid: &DeskGrid) -> usize {
    grid.cols * grid.rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_metrics_are_fixed_across_resolutions() {
        // Windows 桌面网格只随系统 DPI（由逻辑像素折算），不随分辨率缩放缓动
        for (w, h, bar) in [
            (3840.0, 2160.0, 64.0),
            (2560.0, 1440.0, 48.0),
            (1920.0, 1080.0, 40.0),
            (1706.0, 1066.0, 40.0),
            (1366.0, 768.0, 40.0),
            (800.0, 600.0, 40.0),
        ] {
            let g = desk_grid(w, h, bar, 9);
            assert_eq!((g.icon, g.font), (40.0, 11.5), "{w}x{h} 图标/字号");
            assert_eq!((g.cell_w, g.cell_h), (76.0, 296.0 / 3.0), "{w}x{h} 网格节距");
            assert_eq!((g.h_gap, g.v_gap), (0.0, 0.0));
            assert_eq!((g.pad_x, g.pad_y), (DESK_PAD_X, DESK_PAD_Y));
            assert_eq!((g.pad_x, g.pad_y), (8.0, 8.0));
            assert_eq!(g.label_h, 36.0);
        }
    }

    #[test]
    fn windows_column_first_flow() {
        for (w, h, want_cols, want_rows) in [
            (1706.0, 1066.0, 1usize, 9usize), // 全屏高：9 个一列
            (1366.0, 768.0, 2, 7),             // 一列能放 7 个：7 + 2
            (1280.0, 720.0, 2, 6),             // 任务栏 60 高时一列 6 个：6 + 3
            (1024.0, 768.0, 2, 7),
            (800.0, 600.0, 2, 5),              // 一列 5 个：5 + 4
            (640.0, 480.0, 3, 4),              // 一列 4 个：4 + 4 + 1
            (640.0, 360.0, 3, 3),              // 节距略压到 97.78：3 列各 3 个，避免差 2px 就只剩 2 行
        ] {
            let g = desk_grid(w, h, 60.0, 9);
            assert_eq!((g.cols, g.rows), (want_cols, want_rows), "{w}x{h} 列优先行列");
            assert!(grid_capacity(&g) >= 9);
            // 列优先：若发生换列，第 want_rows 个图标（第二列首项）换到 x=76 且回到顶部
            let (x0, y0) = g.cells[0];
            assert_eq!((x0, y0), (DESK_PAD_X, DESK_PAD_Y));
            if want_cols > 1 {
                let (x1, y1) = g.cells[want_rows];
                assert_eq!(x1, DESK_PAD_X + g.cell_w, "{w}x{h} 第二列 x");
                assert!((y1 - y0).abs() < 0.001, "{w}x{h} 第二列首项回到顶部");
            }
        }
    }

    #[test]
    fn grid_uses_live_taskbar_height_and_reflows_for_five_resolutions() {
        // 使用当前任务栏动态高度（不是固定 bar 值）回归五种常见分辨率：
        // 高分辨率一列放下更多，低分辨率自动换列，每格都不得溢出可用区域。
        for (w, h, want_cols, want_rows) in [
            (640.0, 480.0, 3usize, 4usize), // 4 + 4 + 1，第一列先向下填满
            (800.0, 600.0, 2, 5),           // 5 + 4
            (1280.0, 720.0, 2, 7),          // 轻微压缩节距，7 + 2（不再差一点就 6 + 3）
            (1366.0, 768.0, 2, 7),          // 7 + 2
            (1706.0, 1066.0, 1, 9),
        ] {
            let bar = bar_h_for(h);
            let g = desk_grid(w, h, bar, 9);
            assert_eq!((g.cols, g.rows), (want_cols, want_rows), "{w}x{h} 动态重排");
            assert!(grid_capacity(&g) >= 9);
            let gh = g.rows as f32 * g.cell_h + g.pad_y * 2.0;
            assert!(gh <= h - bar + 0.01, "{w}x{h} 不得被任务栏遮挡");
            let gw = g.cols as f32 * g.cell_w + g.pad_x * 2.0;
            assert!(gw <= w + 0.01, "{w}x{h} 不得横向溢出");
        }
        // 图标数量增加时，高分辨率仍按列优先自然扩列（网格不是写死 9 格）。
        let high = desk_grid(1706.0, 1066.0, bar_h_for(1066.0), 20);
        assert!(high.cols >= 2 && high.rows >= 9 && grid_capacity(&high) >= 20);
        // 接近放满时允许压缩节距，但不得低于紧凑下限
        let tight = desk_grid(1280.0, 720.0, bar_h_for(720.0), 9);
        assert_eq!(tight.rows, 7);
        assert!(tight.cell_h < DESK_ITEM_H && tight.cell_h >= DESK_MIN_ROW_STEP);
    }

    #[test]
    fn desktop_labels_split_evenly_into_two_centered_lines() {
        assert_eq!(desktop_label_lines("我的电脑", 6), ("我的电脑".into(), None));
        assert_eq!(
            desktop_label_lines("竹影清风备份还原", 6),
            ("竹影清风".into(), Some("备份还原".into()))
        );
        assert_eq!(
            desktop_label_lines("驱动总裁网卡版", 6),
            ("驱动总裁".into(), Some("网卡版".into()))
        );
        let (l1, l2) = desktop_label_lines("一二三四五六七八九十十一十二", 6);
        assert_eq!(l1.chars().count(), 6);
        let l2 = l2.unwrap();
        assert!(l2.chars().count() <= 6 && l2.ends_with('…'));
    }

    #[test]
    fn cells_stay_inside_available_area_and_icons_centered() {
        for (w, h, bar) in [
            (3840.0, 2160.0, 64.0),
            (2560.0, 1440.0, 48.0),
            (1920.0, 1080.0, 40.0),
            (1706.0, 1066.0, 40.0),
            (1366.0, 768.0, 40.0),
            (800.0, 600.0, 40.0),
            (640.0, 360.0, 40.0),
        ] {
            let g = desk_grid(w, h, bar, 9);
            assert!(g.pad_top >= 0.0);
            // 只检查网格实际占用（cols × rows 的包围盒）
            let gw = g.cols as f32 * g.cell_w;
            let gh = g.rows as f32 * g.cell_h;
            assert!(g.pad_x * 2.0 + gw <= w + 0.01, "{w}x{h} 横向溢出");
            assert!(g.pad_y * 2.0 + gh <= (h - bar) + 0.01, "{w}x{h} 纵向溢出");
            // 图标中心落在所属格子内部且水平居中
            for i in 0..9 {
                let (cx, cy) = cell_center(&g, i).unwrap();
                let (x, y) = g.cells[i];
                assert!(cx > x && cx < x + g.cell_w);
                assert!(cy > y && cy + g.icon / 2.0 < y + g.cell_h + 0.01);
            }
        }
    }
}