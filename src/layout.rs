// SPDX-License-Identifier: Apache-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  layout.rs - 网格布局计算
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  为什么单独一个文件：
 *  桌面图标占位、图标层坐标两处都要用同一套「格尺寸 / 格数 / 坐标」算法，
 *  必须共用同一个实现，否则改了一处另一处就错位（之前就踩过这个坑）。
 *
 *  核心思想：**格尺寸和格数都按分辨率算，图标放进格子里**。
 *  1. 以 1080 逻辑屏高为基准：更高的分辨率按比例放大格子、图标、字号和间距，
 *     保证高分屏上图标不会小而散、格间距不会拉得离谱。
 *  2. 低于基准不缩格子，而是按可用高度算单列能放几行；一列放不下就自动
 *     增加列数（高分辨率一列竖排，低分辨率两列竖排）。
 *  3. 填充顺序**列优先**（先往下填满一列再换列），符合 Windows 桌面习惯。
 *
 *  DPI：所有尺寸按逻辑像素计算（iced/winit 已把逻辑像素渲染到物理像素，
 *  这里**不再乘 DPI**，否则高 DPI 下格子会被算大、装不下）。
 ******************************************************************************/

use crate::theme::*;

/// 网格计算结果：格尺寸、格数、图标/文字尺寸、每格左上角坐标与纵向间距。
#[derive(Debug, Clone, Copy)]
pub struct DeskGrid {
    pub cols: usize,
    pub rows: usize,
    /// 单格宽 / 高（随分辨率缩放）
    pub cell_w: f32,
    pub cell_h: f32,
    /// 横向列间距（随分辨率缩放）
    pub h_gap: f32,
    /// 纵向均匀间距（上边距 / 行间距 / 下边距 三者一致），
    /// 消除「底部图标到任务栏间距更大」的观感。
    pub v_gap: f32,
    /// 图标边长、名称字号、图标与名称间距（均已按屏高缩放并取整）
    pub icon: f32,
    pub font: f32,
    pub icon_gap: f32,
    /// 名称行高（固定占位，用来在格内垂直居中）
    pub label_h: f32,
    /// 格内顶部留白：图标+间距+名称整体在格内垂直居中
    pub pad_top: f32,
    /// 每格左上角（客户区坐标），按列优先展开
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
/// count 为桌面图标总数。
pub fn desk_grid(view_w: f32, view_h: f32, bar_h: f32, count: usize) -> DeskGrid {
    let avail_w = (view_w - DESK_PAD_X * 2.0).max(1.0);
    // 纵向可用高 = 客户区高 - 任务栏高。上下边距统一交给 v_gap 分配。
    let avail_h = (view_h - bar_h).max(1.0);

    // 高分辨率（高于 1080 逻辑高）等比放大；低于基准保持基准尺寸，
    // 通过增加列数来排下（高分辨率一排、低分辨率两排）。
    let scale = (view_h / DESK_REF_H).clamp(1.0, 2.75);
    let cell_w = (DESK_ITEM_W * scale).round();
    let cell_h = (DESK_ITEM_H * scale).round();
    let h_gap = (DESK_SPACING * scale).round();
    let icon = (DESK_ICON * scale).round();
    let font = (DESK_FONT * scale).round();
    let icon_gap = (DESK_LABEL_GAP * scale).round();
    let label_h = (font * 1.4).round();
    let content_h = icon + icon_gap + label_h;
    let pad_top = ((cell_h - content_h) / 2.0).max(0.0);

    // 一列最多能排几行（至少 1）；放不下全部图标时按需增加列数
    let max_rows = (avail_h / cell_h).floor().max(1.0) as usize;
    let cols_needed = if count > 0 {
        let rows_fit = max_rows.min(count).max(1);
        (count + rows_fit - 1) / rows_fit
    } else {
        1
    };
    // 横向也别超出可用宽：列数再受宽度限制
    let max_cols = ((avail_w + h_gap) / (cell_w + h_gap)).floor().max(1.0) as usize;
    let cols = cols_needed.min(max_cols).clamp(1, 8);
    let rows = if count > 0 {
        ((count + cols - 1) / cols).min(max_rows).clamp(1, 16)
    } else {
        1
    };

    // 纵向均匀分配：上边距 / 行间距 / 下边距 完全一致。
    let v_gap = ((avail_h - rows as f32 * cell_h) / (rows as f32 + 1.0)).max(0.0);

    // 列优先填充：第 col 列的第 row 行 -> 下标 col*rows + row
    let mut cells = [(0.0f32, 0.0f32); 64];
    for col in 0..cols {
        for row in 0..rows {
            let i = col * rows + row;
            if i >= 64 {
                break;
            }
            cells[i] = (
                DESK_PAD_X + col as f32 * (cell_w + h_gap),
                v_gap + row as f32 * (cell_h + v_gap),
            );
        }
    }

    DeskGrid {
        cols,
        rows,
        cell_w,
        cell_h,
        h_gap,
        v_gap,
        icon,
        font,
        icon_gap,
        label_h,
        pad_top,
        cells,
    }
}

/// 第 n 个图标在网格里的图标中心（格内水平居中 + 整体垂直居中），
/// 与 build_desktop 的格内布局严格同源；返回 None 表示超出网格容量。
pub fn cell_center(grid: &DeskGrid, idx: usize) -> Option<(f32, f32)> {
    let (x, y) = *grid.cells.get(idx)?;
    Some((
        x + grid.cell_w / 2.0,
        y + grid.pad_top + grid.icon / 2.0,
    ))
}

/// 网格实际占用的宽 / 高（首格左上到末格右下，不含外圈 v_gap）
pub fn grid_extent(grid: &DeskGrid) -> (f32, f32) {
    let w = grid.cols as f32 * grid.cell_w
        + (grid.cols.saturating_sub(1)) as f32 * grid.h_gap;
    let h = grid.rows as f32 * grid.cell_h
        + (grid.rows.saturating_sub(1)) as f32 * grid.v_gap;
    (w, h)
}

/// 网格能放下的图标总数：超出容量的图标会被丢弃。
pub fn grid_capacity(grid: &DeskGrid) -> usize {
    grid.cols * grid.rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_res_is_single_column_and_scales_up() {
        let g1080 = desk_grid(1920.0, 1080.0, 48.0, 9);
        assert_eq!((g1080.cols, g1080.rows), (1, 9), "1080 逻辑高应一列排 9 个");
        assert_eq!((g1080.icon, g1080.font), (40.0, 12.0));

        let g4k = desk_grid(3840.0, 2160.0, 72.0, 9);
        assert_eq!((g4k.cols, g4k.rows), (1, 9), "4K 100% 仍是一列");
        assert!(g4k.cell_w >= g1080.cell_w * 1.9, "格子随分辨率放大");
        assert!(g4k.cell_h >= g1080.cell_h * 1.9);
        assert!(g4k.icon >= g1080.icon * 1.9, "图标随格子放大");
        assert!(g4k.font >= g1080.font * 1.9, "字号随格子放大");
    }

    #[test]
    fn low_res_splits_into_two_columns() {
        for (w, h) in [(1366.0, 768.0), (1280.0, 720.0), (1024.0, 768.0), (800.0, 600.0)] {
            let g = desk_grid(w, h, 48.0, 9);
            assert_eq!(g.cols, 2, "{w}x{h} 应两列");
            assert_eq!(g.rows, 5, "{w}x{h} 两列应各 5 行");
            assert!(grid_capacity(&g) >= 9);
        }
    }

    #[test]
    fn cells_stay_inside_available_area_and_icons_centered() {
        for (w, h, bar) in [
            (3840.0, 2160.0, 72.0),
            (2560.0, 1440.0, 56.0),
            (1920.0, 1080.0, 48.0),
            (1366.0, 768.0, 48.0),
            (800.0, 600.0, 48.0),
        ] {
            let g = desk_grid(w, h, bar, 9);
            assert!(g.pad_top >= 0.0);
            assert!(g.v_gap >= 0.0);
            let (gw, gh) = grid_extent(&g);
            assert!(gw <= w - DESK_PAD_X * 2.0 + 0.01, "{w}x{h} 横向溢出");
            assert!(g.v_gap + gh <= (h - bar) + 0.01, "{w}x{h} 纵向溢出");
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