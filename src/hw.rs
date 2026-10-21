// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  hw.rs - 硬件属性探测（桌面右上角「硬件属性」面板用）
 *  竹影清风PE启动核心 (ZYWBoot)   竹影清风制作  FirTeam出品
 *
 *  全部走 Win32，不依赖 WMI（PE 里 WMI 常常没启）：
 *    · CPU     —— 注册表 HKLM\HARDWARE\DESCRIPTION\System\CentralProcessor\0
 *    · 主板/BIOS —— 注册表 HKLM\HARDWARE\DESCRIPTION\System\BIOS
 *    · 启动模式 —— GetFirmwareType()（UEFI / BIOS）
 *    · 内存    —— GlobalMemoryStatusEx 取总量 + SMBIOS(Type 17) 取每条容量/类型/频率
 *    · 硬盘    —— \\.\PhysicalDriveN + DeviceIoControl 取 型号/容量/分区表/总线类型
 *
 *  PE 环境什么接口都可能缺，所以每一步都「拿不到就降级成空串 / 0」，
 *  绝不 panic，界面自己再兜底显示「—」。
 ******************************************************************************/

use std::ffi::c_void;

use windows_sys::Win32::Foundation::{CloseHandle, GENERIC_READ, HANDLE, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, FILE_ATTRIBUTE_NORMAL, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
};
use windows_sys::Win32::System::IO::DeviceIoControl;
use windows_sys::Win32::System::Ioctl::{
    PropertyStandardQuery, StorageDeviceProperty, IOCTL_DISK_GET_DRIVE_LAYOUT_EX,
    IOCTL_DISK_GET_LENGTH_INFO, IOCTL_STORAGE_QUERY_PROPERTY, STORAGE_DEVICE_DESCRIPTOR,
    STORAGE_PROPERTY_QUERY,
};
use windows_sys::Win32::System::Registry::{
    RegCloseKey, RegOpenKeyExW, RegQueryValueExW, HKEY, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_64KEY,
};
use windows_sys::Win32::System::SystemInformation::{
    GetFirmwareType, GetSystemFirmwareTable, GetSystemInfo, GlobalMemoryStatusEx, FIRMWARE_TYPE,
    MEMORYSTATUSEX, RSMB, SYSTEM_INFO,
};

use crate::sys;

/* ============================ 数据结构 ============================ */
#[derive(Debug, Clone, Default)]
pub struct MemModule {
    pub locator: String, // RAM slot #0 / DIMM 0
    pub size_mb: u64,    // 容量（MB）
    pub kind: String,    // DDR4 / DDR5 / DRAM …
    pub speed: u32,      // MT/s
}

#[derive(Debug, Clone, Default)]
pub struct DiskInfo {
    pub model: String,  // 型号
    pub vendor: String, // 厂商
    pub bus: String,    // NVMe / SATA / USB …
    pub size: u64,      // 字节
    pub style: String,  // MBR / GPT
}

#[derive(Debug, Clone, Default)]
pub struct HwInfo {
    pub cpu_name: String,
    pub cpu_cores: u32,

    pub board_product: String,
    pub board_vendor: String,
    pub bios_vendor: String,
    pub bios_version: String,
    pub bios_date: String,
    pub boot_mode: String, // UEFI / BIOS

    pub mem_total: u64, // 字节
    pub mem_modules: Vec<MemModule>,

    pub disks: Vec<DiskInfo>,
}

/* ============================ 注册表读字符串 ============================ */
fn reg_str(root: HKEY, subkey: &str, value: &str) -> Option<String> {
    unsafe {
        let mut hk: HKEY = std::ptr::null_mut();
        let sk = sys::wide(subkey);
        let r = RegOpenKeyExW(root, sk.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut hk);
        if r != 0 || hk.is_null() {
            return None;
        }
        let val = sys::wide(value);
        let mut ty: u32 = 0;
        let mut buf = vec![0u8; 2048];
        let mut cb = buf.len() as u32;
        let r2 = RegQueryValueExW(
            hk,
            val.as_ptr(),
            std::ptr::null(),
            &mut ty,
            buf.as_mut_ptr(),
            &mut cb,
        );
        RegCloseKey(hk);
        if r2 != 0 {
            return None;
        }
        let s = decode_utf16_bytes(&buf[..cb as usize]);
        let s = s.trim().to_string();
        if s.is_empty() {
            None
        } else {
            Some(s)
        }
    }
}

fn reg_u32(root: HKEY, subkey: &str, value: &str) -> Option<u32> {
    unsafe {
        let mut hk: HKEY = std::ptr::null_mut();
        let sk = sys::wide(subkey);
        let r = RegOpenKeyExW(root, sk.as_ptr(), 0, KEY_READ | KEY_WOW64_64KEY, &mut hk);
        if r != 0 || hk.is_null() {
            return None;
        }
        let val = sys::wide(value);
        let mut ty: u32 = 0;
        let mut d: u32 = 0;
        let mut cb = 4u32;
        let r2 = RegQueryValueExW(
            hk,
            val.as_ptr(),
            std::ptr::null(),
            &mut ty,
            &mut d as *mut u32 as *mut u8,
            &mut cb,
        );
        RegCloseKey(hk);
        if r2 != 0 {
            None
        } else {
            Some(d)
        }
    }
}

/// UTF-16LE 字节流 → String（去掉结尾 NUL）
fn decode_utf16_bytes(b: &[u8]) -> String {
    let mut v: Vec<u16> = Vec::with_capacity(b.len() / 2);
    let mut i = 0;
    while i + 1 < b.len() {
        v.push(u16::from_le_bytes([b[i], b[i + 1]]));
        i += 2;
    }
    while v.last() == Some(&0) {
        v.pop();
    }
    String::from_utf16_lossy(&v)
}

/* ============================ 启动模式 ============================ */
fn boot_mode() -> String {
    let mut ft: FIRMWARE_TYPE = 0;
    let ok = unsafe { GetFirmwareType(&mut ft) };
    if ok == 0 {
        return "—".into();
    }
    match ft {
        2 => "UEFI".into(),
        1 => "BIOS".into(),
        _ => "未知".into(),
    }
}

/* ============================ CPU ============================ */
fn cpu_info() -> (String, u32) {
    let name = reg_str(
        HKEY_LOCAL_MACHINE,
        r"HARDWARE\DESCRIPTION\System\CentralProcessor\0",
        "ProcessorNameString",
    )
    .unwrap_or_default();
    let mut si: SYSTEM_INFO = unsafe { std::mem::zeroed() };
    unsafe { GetSystemInfo(&mut si) };
    let cores = si.dwNumberOfProcessors;
    (name, cores)
}

/* ============================ 主板 / BIOS ============================ */
fn board_info() -> (String, String, String, String, String) {
    const K: &str = r"HARDWARE\DESCRIPTION\System\BIOS";
    let prod = reg_str(HKEY_LOCAL_MACHINE, K, "BaseBoardProduct").unwrap_or_default();
    let vend = reg_str(HKEY_LOCAL_MACHINE, K, "BaseBoardManufacturer").unwrap_or_default();
    let bvend = reg_str(HKEY_LOCAL_MACHINE, K, "BIOSVendor").unwrap_or_default();
    let bver = reg_str(HKEY_LOCAL_MACHINE, K, "BIOSVersion").unwrap_or_default();
    let bdate = reg_str(HKEY_LOCAL_MACHINE, K, "BIOSReleaseDate").unwrap_or_default();
    (prod, vend, bvend, bver, bdate)
}

/* ============================ 内存 ============================ */
fn mem_total() -> u64 {
    let mut ms: MEMORYSTATUSEX = unsafe { std::mem::zeroed() };
    ms.dwLength = std::mem::size_of::<MEMORYSTATUSEX>() as u32;
    let ok = unsafe { GlobalMemoryStatusEx(&mut ms) };
    if ok != 0 {
        ms.ullTotalPhys
    } else {
        0
    }
}

/// 取 SMBIOS 原始表（RSMB），失败返回空
fn smbios_table() -> Vec<u8> {
    unsafe {
        let size = GetSystemFirmwareTable(RSMB, 0, std::ptr::null_mut(), 0);
        if size == 0 || size > 1024 * 1024 {
            return Vec::new();
        }
        let mut buf = vec![0u8; size as usize];
        let got = GetSystemFirmwareTable(RSMB, 0, buf.as_mut_ptr(), size);
        if got == 0 || got > size {
            return Vec::new();
        }
        buf.truncate(got as usize);
        buf
    }
}

fn mem_kind_name(t: u8) -> &'static str {
    match t {
        1 => "Other",
        3 => "DRAM",
        4 => "EDRAM",
        5 => "VRAM",
        6 => "SRAM",
        7 => "RAM",
        8 => "ROM",
        18 => "DDR",
        19 => "DDR2",
        24 => "DDR3",
        26 => "DDR4",
        27 => "LPDDR",
        28 => "LPDDR2",
        29 => "LPDDR3",
        30 => "LPDDR4",
        34 => "DDR5",
        35 => "LPDDR5",
        _ => "DRAM",
    }
}

/// 从字符串区（base 起）取第 idx 个字符串（idx 从 1 开始）
fn smbios_string(buf: &[u8], base: usize, idx: u8) -> String {
    if idx == 0 {
        return String::new();
    }
    let mut n = 1u8;
    let mut i = base;
    while i < buf.len() {
        // 当前字符串起点
        if n == idx {
            let start = i;
            let mut j = i;
            while j < buf.len() && buf[j] != 0 {
                j += 1;
            }
            return String::from_utf8_lossy(&buf[start..j]).trim().to_string();
        }
        // 跳到下一个字符串
        while i < buf.len() && buf[i] != 0 {
            i += 1;
        }
        i += 1;
        if i >= buf.len() || buf[i] == 0 {
            break; // 双 NUL，字符串区结束
        }
        n += 1;
    }
    String::new()
}

fn mem_modules_from_smbios() -> Vec<MemModule> {
    let buf = smbios_table();
    let mut out = Vec::new();
    if buf.len() < 8 {
        return out;
    }
    // RawSMBIOSData 头：0..4 版本等，4..8 是表长度（LE）
    let table_len = u32::from_le_bytes([buf[4], buf[5], buf[6], buf[7]]) as usize;
    let end = (8 + table_len).min(buf.len());
    let mut i = 8usize;
    while i + 4 <= end {
        let ty = buf[i];
        let len = buf[i + 1] as usize;
        if len < 4 || i + len > end {
            break;
        }
        if ty == 17 {
            let s = &buf[i..i + len];
            let mut size_mb = 0u64;
            if s.len() >= 0x10 {
                let sz = u16::from_le_bytes([s[0x0C], s[0x0D]]);
                if sz == 0xFFFF {
                    // 未安装
                    size_mb = 0;
                } else if sz == 0x7FFF && s.len() >= 0x20 {
                    size_mb = u32::from_le_bytes([s[0x1C], s[0x1D], s[0x1E], s[0x1F]]) as u64;
                } else if sz & 0x8000 == 0 {
                    size_mb = sz as u64;
                }
            }
            let loc_idx = if s.len() > 0x10 { s[0x10] } else { 0 };
            let kind = if s.len() > 0x12 { mem_kind_name(s[0x12]) } else { "DRAM" };
            let speed = if s.len() >= 0x17 {
                u16::from_le_bytes([s[0x15], s[0x16]]) as u32
            } else {
                0
            };
            if size_mb > 0 {
                out.push(MemModule {
                    locator: smbios_string(&buf, i + len, loc_idx),
                    size_mb,
                    kind: kind.to_string(),
                    speed,
                });
            }
        }
        // 跳过字符串区，定位下一条结构
        let mut j = i + len;
        while j + 1 < end && !(buf[j] == 0 && buf[j + 1] == 0) {
            j += 1;
        }
        i = j + 2;
    }
    out
}

/* ============================ 硬盘 ============================ */
fn bus_name(t: i32) -> &'static str {
    match t {
        1 => "SCSI",
        2 => "ATAPI",
        3 => "ATA",
        7 => "USB",
        8 => "RAID",
        11 => "SATA",
        12 => "SD",
        13 => "MMC",
        14 | 15 => "虚拟",
        16 => "存储空间",
        17 => "NVMe",
        18 => "SCM",
        19 => "UFS",
        _ => "SATA",
    }
}

/// 从 STORAGE_DEVICE_DESCRIPTOR 里按偏移取一段以 NUL 结尾的 ASCII
fn ascii_at(buf: &[u8], off: u32) -> String {
    let o = off as usize;
    if off == 0 || o >= buf.len() {
        return String::new();
    }
    let mut j = o;
    while j < buf.len() && buf[j] != 0 {
        j += 1;
    }
    let s = String::from_utf8_lossy(&buf[o..j]);
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn storage_desc(h: HANDLE) -> (String, String) {
    let q = STORAGE_PROPERTY_QUERY {
        PropertyId: StorageDeviceProperty,
        QueryType: PropertyStandardQuery,
        AdditionalParameters: [0],
    };
    let mut buf = vec![0u8; 1024];
    let mut ret: u32 = 0;
    let ok = unsafe {
        DeviceIoControl(
            h,
            IOCTL_STORAGE_QUERY_PROPERTY,
            &q as *const STORAGE_PROPERTY_QUERY as *const c_void,
            std::mem::size_of::<STORAGE_PROPERTY_QUERY>() as u32,
            buf.as_mut_ptr() as *mut c_void,
            buf.len() as u32,
            &mut ret,
            std::ptr::null_mut(),
        )
    };
    if ok == 0 || (ret as usize) < 36 {
        return (String::new(), "SATA".into());
    }
    let d = unsafe { &*(buf.as_ptr() as *const STORAGE_DEVICE_DESCRIPTOR) };
    let bus = bus_name(d.BusType).to_string();
    let model = ascii_at(&buf, d.ProductIdOffset);
    (model, bus)
}

fn disks() -> Vec<DiskInfo> {
    let mut out = Vec::new();
    for n in 0..16u32 {
        let path = format!("\\\\.\\PhysicalDrive{}", n);
        let w = sys::wide(&path);
        let h = unsafe {
            CreateFileW(
                w.as_ptr(),
                GENERIC_READ,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                std::ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                std::ptr::null_mut(),
            )
        };
        if h.is_null() || h == INVALID_HANDLE_VALUE {
            break;
        }

        // 容量
        let mut length: i64 = 0;
        let mut ret: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                h,
                IOCTL_DISK_GET_LENGTH_INFO,
                std::ptr::null(),
                0,
                &mut length as *mut i64 as *mut c_void,
                std::mem::size_of::<i64>() as u32,
                &mut ret,
                std::ptr::null_mut(),
            )
        };
        let size = if ok != 0 { length.max(0) as u64 } else { 0 };

        // 分区表类型：DRIVE_LAYOUT_INFORMATION_EX 第一个字段就是 PartitionStyle
        let mut layout = vec![0u8; 8192];
        let mut ret2: u32 = 0;
        let ok2 = unsafe {
            DeviceIoControl(
                h,
                IOCTL_DISK_GET_DRIVE_LAYOUT_EX,
                std::ptr::null(),
                0,
                layout.as_mut_ptr() as *mut c_void,
                layout.len() as u32,
                &mut ret2,
                std::ptr::null_mut(),
            )
        };
        let style = if ok2 != 0 {
            let ps = u32::from_le_bytes([layout[0], layout[1], layout[2], layout[3]]);
            if ps == 1 { "GPT" } else { "MBR" }.to_string()
        } else {
            "—".to_string()
        };

        let (model, bus) = storage_desc(h);
        unsafe { CloseHandle(h) };

        out.push(DiskInfo {
            model: if model.is_empty() {
                format!("物理磁盘 {}", n)
            } else {
                model
            },
            vendor: String::new(),
            bus,
            size,
            style,
        });
    }
    out
}

/* ============================ 对外入口 ============================ */
pub fn detect() -> HwInfo {
    let (cpu_name, cpu_cores) = cpu_info();
    let (board_product, board_vendor, bios_vendor, bios_version, bios_date) = board_info();
    let mem_total = mem_total();
    let mut mem_modules = mem_modules_from_smbios();
    // SMBIOS 拿不到就按总量给一条占位，界面至少能显示总容量
    if mem_modules.is_empty() && mem_total > 0 {
        mem_modules.push(MemModule {
            locator: "内存".into(),
            size_mb: mem_total / (1024 * 1024),
            kind: "DRAM".into(),
            speed: 0,
        });
    }
    let info = HwInfo {
        cpu_name,
        cpu_cores,
        board_product,
        board_vendor,
        bios_vendor,
        bios_version,
        bios_date,
        boot_mode: boot_mode(),
        mem_total,
        mem_modules,
        disks: disks(),
    };
    let _ = reg_u32; // 保留：以后要读 ~MHz 之类
    sys::log(
        "INFO",
        &format!(
            "硬件探测：CPU={} 核心={} 主板={} 内存={}GB 硬盘={}块 启动={}",
            info.cpu_name,
            info.cpu_cores,
            info.board_product,
            info.mem_total / (1024 * 1024 * 1024),
            info.disks.len(),
            info.boot_mode
        ),
    );
    info
}

/* ============================ 小工具 ============================ */
/// 内存：二进制 GB
pub fn fmt_mem(bytes: u64) -> String {
    if bytes == 0 {
        return "—".into();
    }
    let gb = bytes as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        format!("{:.0} GB", gb)
    } else {
        format!("{:.0} MB", bytes as f64 / (1024.0 * 1024.0))
    }
}

/// 磁盘：十进制 GB（厂商口径）
pub fn fmt_disk(bytes: u64) -> String {
    if bytes == 0 {
        return "—".into();
    }
    let gb = bytes as f64 / 1_000_000_000.0;
    if gb >= 1000.0 {
        format!("{:.1} TB", gb / 1000.0)
    } else if gb >= 1.0 {
        format!("{:.0} GB", gb)
    } else {
        format!("{:.0} MB", bytes as f64 / 1_000_000.0)
    }
}
