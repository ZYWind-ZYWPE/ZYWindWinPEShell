// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  layout.rs - 网格布局计算
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  为什么单独一个文件：
 *  桌面图标、图标层坐标、开始菜单浮层三处都要用同一套「格数 / 坐标」算法，
 *  必须共用同一个实现，否则改了一处另一处就错位（之前就踩过这个坑）。
 *
 *  核心思想：**格数不写死，由可用空间反算**。
 *      行数 = (可用高 - 上边距*2 + 间距) / (格高 + 间距)
 *      列数 = (可用宽 - 左边距*2 + 间距) / (格宽 + 间距)
 *  填充顺序用**列优先**（先往下填满一列再换列），跟 Windows 桌面 / PE 的
 *  肌肉记忆一致；行优先看着别扭。
 *
 *  DPI：所有尺寸按 96dpi 基准给出（iced/winit 已把逻辑像素渲染到物理像素，
 *  这里**不再乘 DPI**，否则高 DPI 下格子会被算大、装不下）。
 *  桌面图标尺寸固定；只有右上角「硬件属性」面板会按分辨率自动缩放
 *  （见 ui.rs 的 app.px()）。
 ******************************************************************************/

use crate::theme::*;

/// 网格计算结果：格数 + 每格左上角坐标 + 纵向间距。
#[derive(Debug, Clone, Copy)]
pub struct DeskGrid {
    pub cols: usize,
    pub rows: usize,
    /// 纵向均匀间距（上边距 / 行间距 / 下边距 三者一致），用于消除
    /// 「底部图标到任务栏间距更大」的观感。横向间距仍用 DESK_SPACING。
    pub v_gap: f32,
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

/// 反算桌面网格。view_w/view_h 为客户区逻辑尺寸，bar_h 为任务栏高，
/// count 为桌面图标总数（用于把行数上限钳到图标数，避免底部空出整行）。
///
/// 布局常量（DESK_ITEM_W 等）本身就是逻辑像素，**不再乘 DPI**：
/// iced/winit 已经把整个界面渲染到物理像素了，这里再乘一次会导致
/// 高 DPI 下格子算得过大、装不下。**桌面图标尺寸固定**，不随分辨率缩放。
pub fn desk_grid(view_w: f32, view_h: f32, bar_h: f32, count: usize) -> DeskGrid {
    let iw = DESK_ITEM_W;
    let ih = DESK_ITEM_H;
    let sp = DESK_SPACING;
    let px = DESK_PAD_X;

    let avail_w = (view_w - px * 2.0).max(1.0);
    // 纵向可用高 = 客户区高 - 任务栏高。上下边距统一交给 v_gap 分配，
    // 不再额外扣 DESK_PAD_Y，否则上下边距会比行间距多出一截、再次出现不对称。
    let avail_h = (view_h - bar_h).max(1.0);

    // 列数：横向能放几列
    let cols = ((avail_w + sp) / (iw + sp)).floor().max(1.0) as usize;
    let cols = cols.clamp(1, 8);

    // 行数：先按可用高度能放几行；再与图标数取小（列优先填充时，最深的列
    // 最多只有 count 个图标，多算的行全是空白 → 底部出现大间距）。
    let mut rows = ((avail_h + sp) / (ih + sp)).floor().max(1.0) as usize;
    rows = rows.clamp(1, 16);
    if count > 0 {
        rows = rows.min(count);
    }

    // 纵向均匀分配：上边距 / 行间距 / 下边距 完全一致。
    // v_gap = (可用高 - 行数*格高) / (行数+1) —— 顶部、行间、底部都是 v_gap，
    // 不会再出现「底部图标到任务栏间距更大」的观感。
    let v_gap = if rows > 0 {
        ((avail_h - rows as f32 * ih) / (rows as f32 + 1.0)).max(2.0)
    } else {
        2.0
    };

    // 列优先填充：第 col 列的第 row 行 -> 下标 col*rows + row
    let mut cells = [(0.0f32, 0.0f32); 64];
    for col in 0..cols {
        for row in 0..rows {
            let i = col * rows + row;
            if i >= 64 {
                break;
            }
            cells[i] = (
                px + col as f32 * (iw + sp),
                // 首行之前留一个 v_gap 作为上边距，之后每行间隔 v_gap
                v_gap + row as f32 * (ih + v_gap),
            );
        }
    }

    DeskGrid { cols, rows, v_gap, cells }
}

/// 第 n 个图标在网格里的格中心（图标在格内顶部居中，与 build_desktop 的
/// 顶部对齐按钮内容严格同源），返回 None 表示超出网格容量。
pub fn cell_center(grid: &DeskGrid, idx: usize) -> Option<(f32, f32)> {
    let (x, y) = *grid.cells.get(idx)?;
    // 图标在格内顶部、水平居中：中心 = 格左上 + (格宽/2, 图标边长/2)
    Some((x + DESK_ITEM_W / 2.0, y + DESK_ICON / 2.0))
}

/// 网格实际占用的宽 / 高（用于判断是否会溢出窗口）
pub fn grid_extent(grid: &DeskGrid) -> (f32, f32) {
    let w = grid.cols as f32 * DESK_ITEM_W
        + (grid.cols.saturating_sub(1)) as f32 * DESK_SPACING;
    let h = grid.rows as f32 * DESK_ITEM_H
        + (grid.rows.saturating_sub(1)) as f32 * grid.v_gap;
    (w, h)
}

/// 一维竖排时的格数（保底 1），给「图标数量比网格容量多」时兜底：
/// 超出容量的图标会被丢弃，这里返回网格实际能放几个。
pub fn grid_capacity(grid: &DeskGrid) -> usize {
    grid.cols * grid.rows
}
