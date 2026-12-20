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
 *  核心思想：**网格按分辨率生成，图标放进格子里**。
 *  1. 以 900 逻辑屏高为基准，按 `view_h / 900` 等比放大格子、图标、字号与间距
 *     （纯逻辑像素，DPI 由 iced/winit 折算，这里不再乘 DPI）。
 *  2. 网格从左上角按**固定格距**铺开，格数由可用空间除以格距算出，而不是把
 *     9 个图标的行距拉伸到整屏 —— 这样不会出现间距过大、比例失衡。
 *  3. 图标按**列优先**填格：高分辨率一列有足够行数，9 个图标全部竖排一列；
 *     低分辨率单列行数不够时自然换到第二列。
 ******************************************************************************/

use crate::theme::*;

/// 网格计算结果：格尺寸、网格行列数、图标/文字尺寸、格子坐标与格间距。
#[derive(Debug, Clone, Copy)]
pub struct DeskGrid {
    /// 网格总列数 / 总行数（由可用空间与格距算出，不是图标数）
    pub cols: usize,
    pub rows: usize,
    /// 单格宽 / 高（随分辨率缩放）
    pub cell_w: f32,
    pub cell_h: f32,
    /// 横向 / 纵向格间距（随分辨率缩放）
    pub h_gap: f32,
    pub v_gap: f32,
    /// 网格左上角外边距（随分辨率缩放）
    pub pad_x: f32,
    pub pad_y: f32,
    /// 图标边长、名称字号、图标与名称间距（均已按分辨率取整）
    pub icon: f32,
    pub font: f32,
    pub icon_gap: f32,
    /// 名称行高（固定占位，用来在格内垂直居中）
    pub label_h: f32,
    /// 格内顶部留白：图标 + 间距 + 名称在格子内垂直居中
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
    // 高于基准屏高时整体等比放大；低于基准保持基准尺寸，
    // 这样低分辨率单列装不下时会自然换成两列。
    let scale = (view_h / DESK_REF_H).clamp(1.0, 3.0);
    let cell_w = (DESK_ITEM_W * scale).round();
    let cell_h = (DESK_ITEM_H * scale).round();
    let h_gap = (DESK_SPACING * scale).round();
    let v_gap = h_gap;
    let pad_x = (DESK_PAD_X * scale).round();
    let pad_y = (DESK_PAD_Y * scale).round();
    let icon = (DESK_ICON * scale).round();
    let font = (DESK_FONT * scale).round();
    let icon_gap = (DESK_LABEL_GAP * scale).round();
    let label_h = (font * 1.4).round();
    let content_h = icon + icon_gap + label_h;
    let pad_top = ((cell_h - content_h) / 2.0).max(0.0);

    // 网格铺满可用区域（按固定格距），行列数由空间反算
    let avail_w = (view_w - pad_x * 2.0).max(1.0);
    // 纵向可用高 = 客户区高 - 任务栏高 - 上下外边距
    let avail_h = (view_h - bar_h - pad_y * 2.0).max(1.0);
    let fit_cols = (((avail_w + h_gap) / (cell_w + h_gap)).floor().max(1.0) as usize).clamp(1, 64);
    let fit_rows = (((avail_h + v_gap) / (cell_h + v_gap)).floor().max(1.0) as usize).clamp(1, 64);

    // 列数策略：高分辨率（≥ 基准屏高）一列竖排；低分辨率两列竖排，
    // 两列仍放不下（极矮屏）时再继续加列。行数按图标数均分，各列尽量均衡。
    let mut cols = if count <= 1 {
        1
    } else if view_h >= DESK_REF_H {
        1
    } else {
        2
    };
    let mut rows = if count > 0 {
        (count + cols - 1) / cols
    } else {
        1
    };
    let max_cols = count.max(1).min(fit_cols);
    while rows > fit_rows && cols < max_cols {
        cols += 1;
        rows = (count + cols - 1) / cols;
    }
    cols = cols.min(max_cols.max(1));

    // 列优先填充：第 col 列的第 row 行 -> 下标 col*rows + row
    let mut cells = [(0.0f32, 0.0f32); 64];
    for col in 0..cols {
        for row in 0..rows {
            let i = col * rows + row;
            if i >= 64 {
                break;
            }
            cells[i] = (
                pad_x + col as f32 * (cell_w + h_gap),
                pad_y + row as f32 * (cell_h + v_gap),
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

/// 网格能放下的图标总数（含列优先展开后的全部格子）
pub fn grid_capacity(grid: &DeskGrid) -> usize {
    grid.cols * grid.rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn high_res_is_single_column_and_scales_up() {
        let g900 = desk_grid(1440.0, 900.0, 48.0, 9);
        assert_eq!((g900.cols, g900.rows), (1, 9), "900 逻辑高一列排 9 个");
        assert_eq!((g900.icon, g900.font), (36.0, 11.0));

        let g1080 = desk_grid(1920.0, 1080.0, 48.0, 9);
        assert_eq!((g1080.cols, g1080.rows), (1, 9), "1080 逻辑高仍是一列 9 行");
        assert!(g1080.cell_w > g900.cell_w && g1080.cell_h > g900.cell_h);
        assert!(g1080.icon > g900.icon && g1080.font > g900.font);

        let g4k = desk_grid(3840.0, 2160.0, 72.0, 9);
        assert_eq!((g4k.cols, g4k.rows), (1, 9), "4K 100% 仍是一列");
        assert!(g4k.cell_w >= g1080.cell_w * 1.9, "格子随分辨率放大");
        assert!(g4k.cell_h >= g1080.cell_h * 1.9);
        assert!(g4k.icon >= g1080.icon * 1.9, "图标随格子放大");
        assert!(g4k.font >= g1080.font * 1.9, "字号随格子放大");
    }

    #[test]
    fn low_res_wraps_to_two_columns() {
        for (w, h, want_cols, want_rows) in [
            (1366.0, 768.0, 2usize, 5usize),
            (1280.0, 720.0, 2, 5),
            (1024.0, 768.0, 2, 5),
            (800.0, 600.0, 2, 5),
            (640.0, 480.0, 2, 5),
            (640.0, 360.0, 3, 3),
        ] {
            let g = desk_grid(w, h, 48.0, 9);
            assert_eq!((g.cols, g.rows), (want_cols, want_rows), "{w}x{h} 网格行列");
            assert!(grid_capacity(&g) >= 9);
            // 第 want_rows+1 个图标（索引 want_rows）应换到第二列
            let (x0, _) = g.cells[0];
            let (x1, _) = g.cells[want_rows];
            assert!(x1 > x0 + g.cell_w, "{w}x{h} 应换列排布");
        }
    }

    #[test]
    fn cells_stay_inside_available_area_and_icons_centered() {
        for (w, h, bar) in [
            (3840.0, 2160.0, 72.0),
            (2560.0, 1440.0, 56.0),
            (1920.0, 1080.0, 48.0),
            (1440.0, 900.0, 48.0),
            (1366.0, 768.0, 48.0),
            (800.0, 600.0, 48.0),
        ] {
            let g = desk_grid(w, h, bar, 9);
            assert!(g.pad_top >= 0.0);
            assert!(g.v_gap > 0.0);
            let (gw, gh) = grid_extent(&g);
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