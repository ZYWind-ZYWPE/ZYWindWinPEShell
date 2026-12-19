// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  calendar.rs - 中国农历 / 二十四节气 / 节日 + 月历网格（纯计算，无 Win32、无 UI）
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  为什么自己算：
 *    PE 里没有 explorer、没有 WinRT，也没有 .NET —— 想要 Win10 那种「点击时钟
 *    弹日历、每格下面带农历和节气」的效果，只能自带一套算法。
 *
 *  数据来源：
 *    · 农历月长/闰月：lunar_table.rs（由脚本用系统 ChineseLunisolarCalendar
 *      逐日反查生成，可自证，不是网上抄的位表）。
 *    · 二十四节气：按太阳视黄经实时算（Meeus 低精度公式），不查表 —— 表一抄错
 *      就是某年差一天，而公式可以拿已知年份反测。
 *
 *  所有对外坐标都用「公历年月日」，内部一律换成「距 1970-01-01 的天数」，
 *  这样跨月/跨年/闰年都不用单独处理。
 ******************************************************************************/

use crate::lunar_table::{EPOCH_D, EPOCH_M, EPOCH_Y, FIRST_YEAR, LUNAR};

/* ============================ 日期 <-> 天序号 ============================ */
/* Howard Hinnant 的 civil_from_days / days_from_civil：对 1970 前后都成立，
 * 不依赖任何时区、闰年表。 */

pub fn days_from_civil(y: i32, m: u32, d: u32) -> i32 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400; // [0, 399]
    let mp = (m as i32 + 9) % 12; // 3 月 = 0
    let doy = (153 * mp + 2) / 5 + d as i32 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(z: i32) -> (i32, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// 星期：0 = 星期一 … 6 = 星期日（中国习惯周一起）
pub fn weekday_mon0(y: i32, m: u32, d: u32) -> u32 {
    // 1970-01-01 是星期四 → 相对 0 是「周五」，换算成周一为 0
    let n = days_from_civil(y, m, d);
    ((n + 3).rem_euclid(7)) as u32
}

pub fn days_in_month(y: i32, m: u32) -> u32 {
    let a = days_from_civil(y, m, 1);
    let (ny, nm) = if m == 12 { (y + 1, 1) } else { (y, m + 1) };
    (days_from_civil(ny, nm, 1) - a) as u32
}

/* ============================ 农历 ============================ */
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lunar {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub leap: bool,
}

/// 公历 → 农历；超出 1901–2100 返回 None（表只覆盖这段）。
pub fn lunar_of(y: i32, m: u32, d: u32) -> Option<Lunar> {
    let epoch = days_from_civil(EPOCH_Y, EPOCH_M, EPOCH_D);
    let n = days_from_civil(y, m, d) - epoch;
    if n < 0 {
        return None;
    }
    // 二分找「正月初一 <= n」的最后一年
    let mut lo = 0usize;
    let mut hi = LUNAR.len() - 1;
    if n < LUNAR[0].0 {
        return None;
    }
    while lo < hi {
        let mid = (lo + hi + 1) / 2;
        if LUNAR[mid].0 <= n {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    let (off, leap, mask) = LUNAR[lo];
    let mut rest = n - off;
    let slots = if leap == 0 { 12usize } else { 13usize };
    let mut month = 0u32;
    for s in 0..slots {
        let bit = (mask >> (slots - 1 - s)) & 1;
        let len = 29 + bit as i32;
        let is_leap = leap != 0 && s + 1 == leap as usize;
        if !is_leap {
            month += 1;
        }
        if rest < len {
            return Some(Lunar {
                year: FIRST_YEAR + lo as i32,
                month,
                day: (rest + 1) as u32,
                leap: is_leap,
            });
        }
        rest -= len;
    }
    None
}

pub const LUNAR_MONTHS: [&str; 12] = [
    "正月", "二月", "三月", "四月", "五月", "六月",
    "七月", "八月", "九月", "十月", "冬月", "腊月",
];

const DIGITS: [&str; 10] = ["一", "二", "三", "四", "五", "六", "七", "八", "九", "十"];

/// 农历日名：初一…初十、十一…十九、二十、廿一…廿九、三十
pub fn lunar_day_name(d: u32) -> String {
    match d {
        1..=10 => format!("初{}", DIGITS[(d - 1) as usize]),
        11..=19 => format!("十{}", DIGITS[(d - 11) as usize]),
        20 => "二十".into(),
        21..=29 => format!("廿{}", DIGITS[(d - 21) as usize]),
        30 => "三十".into(),
        _ => String::new(),
    }
}

pub fn lunar_month_name(m: u32) -> &'static str {
    LUNAR_MONTHS[((m.max(1) - 1) % 12) as usize]
}

/* ============================ 二十四节气 ============================ */
pub const TERMS: [&str; 24] = [
    "小寒", "大寒", "立春", "雨水", "惊蛰", "春分",
    "清明", "谷雨", "立夏", "小满", "芒种", "夏至",
    "小暑", "大暑", "立秋", "处暑", "白露", "秋分",
    "寒露", "霜降", "立冬", "小雪", "大雪", "冬至",
];

/// 太阳视黄经（度，0..360）。Meeus《Astronomical Algorithms》低精度式，
/// 1900–2100 内误差约 0.01°（≈15 分钟），足够判定节气落在哪一天。
fn sun_lon(jd: f64) -> f64 {
    let t = (jd - 2451545.0) / 36525.0;
    let l0 = 280.46646 + 36000.76983 * t + 0.0003032 * t * t;
    let m = (357.52911 + 35999.05029 * t - 0.0001537 * t * t).to_radians();
    let c = (1.914602 - 0.004817 * t - 0.000014 * t * t) * m.sin()
        + (0.019993 - 0.000101 * t) * (2.0 * m).sin()
        + 0.000289 * (3.0 * m).sin();
    let omega = (125.04 - 1934.136 * t).to_radians();
    let apparent = l0 + c - 0.00569 - 0.00478 * omega.sin();
    apparent.rem_euclid(360.0)
}

/// 公历 y 年 m 月 d 日 → 儒略日（该日 00:00 UT）
fn jd_of(y: i32, m: u32, d: u32) -> f64 {
    days_from_civil(y, m, d) as f64 + 2440587.5
}

/// 该日（**北京时间**）是否是某个节气；是则返回名字。
/// 做法：取当地 0 点与 24 点的太阳黄经，看目标角度是否落在这一天的区间里。
/// 每个节气相隔 15°、太阳每天走约 0.985°，所以一天最多命中一个。
pub fn solar_term_of(y: i32, m: u32, d: u32) -> Option<&'static str> {
    // 北京时间 00:00 = UTC 前一日 16:00
    let t0 = jd_of(y, m, d) - 8.0 / 24.0;
    let l0 = sun_lon(t0);
    let l1 = sun_lon(t0 + 1.0);
    let travel = (l1 - l0).rem_euclid(360.0);
    for (k, name) in TERMS.iter().enumerate() {
        // 小寒 = 285°，之后每 15° 一个
        let target = (285.0 + 15.0 * k as f64).rem_euclid(360.0);
        let delta = (target - l0).rem_euclid(360.0);
        if delta <= travel {
            return Some(name);
        }
    }
    None
}

/* ============================ 节日 ============================ */
/// 公历固定节日
pub fn solar_festival(m: u32, d: u32) -> Option<&'static str> {
    Some(match (m, d) {
        (1, 1) => "元旦",
        (2, 14) => "情人节",
        (3, 8) => "妇女节",
        (4, 1) => "愚人节",
        (5, 1) => "劳动节",
        (5, 4) => "青年节",
        (6, 1) => "儿童节",
        (7, 1) => "建党节",
        (8, 1) => "建军节",
        (9, 10) => "教师节",
        (10, 1) => "国庆节",
        (12, 24) => "平安夜",
        (12, 25) => "圣诞节",
        _ => return None,
    })
}

/// 农历固定节日（只认非闰月）
pub fn lunar_festival(l: &Lunar) -> Option<&'static str> {
    if l.leap {
        return None;
    }
    Some(match (l.month, l.day) {
        (1, 1) => "春节",
        (1, 15) => "元宵节",
        (2, 2) => "龙抬头",
        (5, 5) => "端午节",
        (7, 7) => "七夕",
        (7, 15) => "中元节",
        (8, 15) => "中秋节",
        (9, 9) => "重阳节",
        (12, 8) => "腊八节",
        _ => return None,
    })
}

/// 日历格子里显示的「副标题」，优先级：节气 > 农历节日 > 公历节日 >
/// 初一（显示月名）> 农历日。
pub fn cell_label(y: i32, m: u32, d: u32) -> String {
    if let Some(t) = solar_term_of(y, m, d) {
        return t.to_string();
    }
    let l = lunar_of(y, m, d);
    if let Some(l) = &l {
        if let Some(f) = lunar_festival(l) {
            return f.to_string();
        }
    }
    if let Some(f) = solar_festival(m, d) {
        return f.to_string();
    }
    match l {
        Some(l) if l.day == 1 => {
            // 初一显示月名（Win10 也是这样，方便一眼看出换月）
            if l.leap {
                format!("闰{}", lunar_month_name(l.month))
            } else {
                lunar_month_name(l.month).to_string()
            }
        }
        Some(l) => lunar_day_name(l.day),
        None => String::new(),
    }
}

/// 日历弹窗第二行：「十月廿九 大雪」（农历日 + 节气/节日）。
pub fn lunar_line(y: i32, m: u32, d: u32) -> String {
    let l = lunar_of(y, m, d);
    let mut s = String::new();
    if let Some(l) = &l {
        if l.leap {
            s.push('闰');
        }
        s.push_str(lunar_month_name(l.month));
        s.push_str(&lunar_day_name(l.day));
    }
    let tail = solar_term_of(y, m, d)
        .map(|x| x.to_string())
        .or_else(|| l.as_ref().and_then(|l| lunar_festival(l)).map(|x| x.to_string()))
        .or_else(|| solar_festival(m, d).map(|x| x.to_string()));
    if let Some(t) = tail {
        if !s.is_empty() {
            s.push(' ');
        }
        s.push_str(&t);
    }
    s
}

/* ============================ 月历网格 ============================ *//// 某月的一格
#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub y: i32,
    pub m: u32,
    pub d: u32,
    /// true = 属于当前月；false = 前后月补位（灰显）
    pub in_month: bool,
}

/// 生成 6×7 = 42 格的月历（周一开头）。行数固定 6，避免月份切换时卡片高度跳动。
pub fn month_grid(y: i32, m: u32) -> Vec<Cell> {
    let first = days_from_civil(y, m, 1);
    let lead = weekday_mon0(y, m, 1) as i32; // 1 号前面要补几格
    let start = first - lead;
    let mut v = Vec::with_capacity(42);
    for i in 0..42 {
        let (cy, cm, cd) = civil_from_days(start + i);
        v.push(Cell {
            y: cy,
            m: cm,
            d: cd,
            in_month: cm == m && cy == y,
        });
    }
    v
}

/// 上/下个月
pub fn shift_month(y: i32, m: u32, delta: i32) -> (i32, u32) {
    let idx = y * 12 + (m as i32 - 1) + delta;
    (idx.div_euclid(12), (idx.rem_euclid(12) + 1) as u32)
}

/* ============================ 测试 ============================ */
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn civil_roundtrip() {
        for z in [-40000, -1, 0, 1, 20000, 48000] {
            let (y, m, d) = civil_from_days(z);
            assert_eq!(days_from_civil(y, m, d), z, "z={}", z);
        }
        assert_eq!(days_from_civil(1970, 1, 1), 0);
        // 1970-01-01 → 2026-12-07 共 20794 天（手算：56 年含 14 个闰日 = 20454，
        // 再加 2026 年内到 12-07 的 340 天）
        assert_eq!(days_from_civil(2026, 12, 7), 20794);
    }

    #[test]
    fn weekday_ok() {
        // 2026-12-07 是星期一
        assert_eq!(weekday_mon0(2026, 12, 7), 0);
        // 2026-12-25 是星期五
        assert_eq!(weekday_mon0(2026, 12, 25), 4);
    }

    /// 用用户截图上的真实日期反测：2026-12-07 = 农历十月廿九、当天大雪；
    /// 2026-12-09 = 冬月初一；2026-12-22 = 冬至。
    #[test]
    fn lunar_and_terms_2026() {
        let l = lunar_of(2026, 12, 7).unwrap();
        assert_eq!((l.month, l.day, l.leap), (10, 29, false), "2026-12-07 应为十月廿九");
        let l = lunar_of(2026, 12, 9).unwrap();
        assert_eq!((l.month, l.day), (11, 1), "2026-12-09 应为冬月初一");
        assert_eq!(solar_term_of(2026, 12, 7), Some("大雪"));
        assert_eq!(solar_term_of(2026, 12, 22), Some("冬至"));
        // 2026 春节：2026-02-17
        let l = lunar_of(2026, 2, 17).unwrap();
        assert_eq!((l.month, l.day), (1, 1));
    }

    /// 节气整体自检：一年应正好 24 个，且日期落在常规区间内。
    #[test]
    fn terms_full_year() {
        for y in [2024, 2025, 2026, 2030] {
            let mut got = Vec::new();
            for m in 1..=12 {
                for d in 1..=days_in_month(y, m) {
                    if let Some(t) = solar_term_of(y, m, d) {
                        got.push(t);
                    }
                }
            }
            assert_eq!(got.len(), 24, "{} 年节气数 != 24: {:?}", y, got);
            for (i, t) in got.iter().enumerate() {
                assert_eq!(*t, TERMS[i], "{} 年节气顺序错：{}", y, t);
            }
        }
    }

    #[test]
    fn grid_is_42_and_monday_first() {
        let g = month_grid(2026, 12);
        assert_eq!(g.len(), 42);
        assert_eq!(weekday_mon0(g[0].y, g[0].m, g[0].d), 0);
        // 2026-12-01 是星期二 → 前面补 1 格
        assert_eq!(g[1].d, 1);
        assert!(g[1].in_month);
        assert!(!g[0].in_month);
    }
}
