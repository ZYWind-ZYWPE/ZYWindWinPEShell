// SPDX-License-Identifier: MulanPSL-2.0
// Copyright (c) 2026 竹影清风 (FirTeam) <1192147891@qq.com>
/******************************************************************************
 *  tool_list.rs - 开始菜单「所有工具」动态列表
 *
 *  数据不在启动核心里另写一套扫描规则，而是调用 ZYWToolBox 已预留的
 *  export:<JSON路径> 接口。这样工具名称、分类、主程序选择与图标提取结果
 *  始终和工具箱本体一致。
 *
 *  开发机：只使用「竹影清风PE工具箱源码」的新编译产物；资源\Tools 中的
 *          旧版工具箱不支持 export:，绝不作为开发机回退。
 *  真实 PE：通过 sys::pe_path("Tools") 使用「挂载盘符:\Tools」，不写死盘符。
 ******************************************************************************/

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use base64::Engine;
use iced::widget::image;
use serde::Deserialize;

use crate::sys;

const DEV_TOOLBOX_SOURCE: &str = r"D:\竹影清风PE\竹影清风PE工具箱源码";
const EXPORT_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone)]
pub struct ToolApp {
    pub name: String,
    pub path: String,
    pub icon: Option<image::Handle>,
}

/// 一个分类及其下的工具。开始菜单按「分类列 → 右侧工具列」展开显示。
pub struct ToolGroup {
    pub name: String,
    pub apps: Vec<ToolApp>,
}

pub struct ToolList {
    pub groups: Vec<ToolGroup>,
    pub total: usize,
}

#[derive(Deserialize)]
struct ExportFile {
    schema: String,
    #[serde(default)]
    categories: Vec<ExportCat>,
    #[serde(default)]
    apps: Vec<ExportApp>,
}

#[derive(Deserialize)]
struct ExportCat {
    #[serde(default)]
    index: usize,
    name: String,
}

#[derive(Deserialize)]
struct ExportApp {
    name: String,
    path: String,
    #[serde(default)]
    category_index: usize,
    #[serde(default)]
    icon: Option<String>,
    #[serde(default)]
    icon_base64: Option<String>,
}

/// 后台执行一次完整导出并读取结果。调用方负责把它放进独立线程。
pub fn load() -> Result<ToolList, String> {
    let exe = toolbox_exe().ok_or_else(|| {
        "未找到竹影清风PE工具合集.exe（开发源码目录或 PE 的 Tools 目录）".to_string()
    })?;
    let root = tools_root().ok_or_else(|| "未找到 Tools 工具目录".to_string())?;

    // 在工具箱自身目录旁建专用缓存。实测部分系统策略允许工具箱写自身目录，
    // 却拒绝它写其他程序的临时目录；真实 PE 中这里位于「挂载盘符:\Tools」旁。
    let exe_dir = exe.parent().unwrap_or_else(|| Path::new("."));
    let work = exe_dir.join(".zywboot");
    let out = work.join("apps.json");
    std::fs::create_dir_all(work.join("icons"))
        .map_err(|e| format!("无法创建工具图标临时目录：{}", e))?;
    // 先由调用方建立空清单；在限制新文件创建的环境里，工具箱只需覆盖它。
    std::fs::write(&out, []).map_err(|e| format!("无法准备工具清单临时文件：{}", e))?;

    let result = run_export(&exe, &root, &out).and_then(|_| read_export(&out));
    let _ = std::fs::remove_dir_all(&work);
    result
}

fn tools_root() -> Option<PathBuf> {
    if let Ok(v) = std::env::var("ZYWPECORE_TOOLS") {
        let p = PathBuf::from(v);
        if p.is_dir() {
            return Some(p);
        }
    }

    // sys::pe_root 在开发机解析到「资源」，在真实 PE 解析到实际挂载盘根。
    let pe_tools = sys::pe_path("Tools");
    if pe_tools.is_dir() {
        return Some(pe_tools);
    }

    let source_tools = Path::new(DEV_TOOLBOX_SOURCE).join("Tools");
    if source_tools.is_dir() {
        return Some(source_tools);
    }
    None
}

fn toolbox_exe() -> Option<PathBuf> {
    let mut candidates = Vec::new();
    if let Ok(v) = std::env::var("ZYW_TOOLBOX_EXE") {
        candidates.push(PathBuf::from(v));
    }

    // 用户指定的开发源码目录。兼容 build_toolbox.bat 与手动 cargo build 的产物。
    let src = Path::new(DEV_TOOLBOX_SOURCE);
    candidates.extend([
        src.join("dist").join("竹影清风PE工具合集.exe"),
        src.join("target")
            .join("x86_64-pc-windows-msvc")
            .join("release")
            .join("ZYWToolBox.exe"),
        src.join("target").join("release").join("ZYWToolBox.exe"),
        src.join("ZYWToolBox.exe"),
    ]);

    // 仅真实 PE 使用挂载盘 Tools 内的工具箱。开发机的「资源\Tools」里可能
    // 是不支持 export: 的旧版，不能因为它返回 0 就误以为已经生成清单。
    if sys::in_pe() {
        let tools = sys::pe_path("Tools");
        candidates.extend([
            tools.join("竹影清风PE工具合集.exe"),
            tools.join("ZYWToolBox.exe"),
        ]);
    }

    candidates.into_iter().find(|p| p.is_file())
}

#[cfg(windows)]
fn run_export(exe: &Path, root: &Path, out: &Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    // 参数由 Command 直接传递，不经过 cmd，中文和空格路径不需要手工拼引号。
    let mut child = Command::new(exe)
        .arg(format!("export:{}", out.display()))
        .current_dir(exe.parent().unwrap_or_else(|| Path::new(".")))
        .env("ZYWPECORE_TOOLS", root)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .creation_flags(CREATE_NO_WINDOW)
        .spawn()
        .map_err(|e| format!("无法调用工具箱导出接口：{}", e))?;

    let mut waited = Duration::ZERO;
    while waited < EXPORT_TIMEOUT {
        match child.try_wait() {
            Ok(Some(status)) if status.success() => return Ok(()),
            Ok(Some(status)) => {
                return Err(format!("工具箱导出失败，退出码：{}", status));
            }
            Ok(None) => {
                std::thread::sleep(Duration::from_millis(100));
                waited += Duration::from_millis(100);
            }
            Err(e) => return Err(format!("读取工具箱导出状态失败：{}", e)),
        }
    }

    let _ = child.kill();
    let _ = child.wait();
    Err("工具箱导出超时（30 秒）".to_string())
}

#[cfg(not(windows))]
fn run_export(_exe: &Path, _root: &Path, _out: &Path) -> Result<(), String> {
    Err("工具列表仅支持 Windows / WinPE".to_string())
}

fn read_export(out: &Path) -> Result<ToolList, String> {
    let bytes = std::fs::read(out).map_err(|e| format!("工具箱没有生成应用清单：{}", e))?;
    let data: ExportFile =
        serde_json::from_slice(&bytes).map_err(|e| format!("工具清单 JSON 解析失败：{}", e))?;
    if data.schema != "zytoolbox.apps.v1" {
        return Err(format!("不支持的工具清单格式：{}", data.schema));
    }

    let icon_root = out.parent().unwrap_or_else(|| Path::new("."));
    let apps: Vec<(usize, ToolApp)> = data
        .apps
        .into_iter()
        .filter(|a| !a.name.trim().is_empty() && !a.path.trim().is_empty())
        .map(|a| {
            let cat = a.category_index;
            // 首选内嵌 PNG：独立图标文件只是可选产物，写盘被限制时也不受影响。
            let embedded = a.icon_base64.as_deref().and_then(|uri| {
                let (_, encoded) = uri.split_once(',')?;
                base64::engine::general_purpose::STANDARD
                    .decode(encoded)
                    .ok()
            });
            let bytes = embedded.or_else(|| {
                a.icon.as_deref().and_then(|rel| {
                    let p = Path::new(rel);
                    let p = if p.is_absolute() {
                        p.to_path_buf()
                    } else {
                        icon_root.join(p)
                    };
                    std::fs::read(p).ok()
                })
            });
            let icon = bytes.map(image::Handle::from_bytes);
            (
                cat,
                ToolApp {
                    name: a.name,
                    path: a.path,
                    icon,
                },
            )
        })
        .collect();
    let total = apps.len();
    if total == 0 {
        return Ok(ToolList {
            groups: Vec::new(),
            total: 0,
        });
    }

    // 按清单里的分类顺序建组，只保留有工具的组；「全部」由下面统一补，避免重复。
    let mut groups: Vec<ToolGroup> = Vec::new();
    for cat in &data.categories {
        if cat.name.trim().is_empty() || cat.name == "全部" {
            continue;
        }
        let items: Vec<ToolApp> = apps
            .iter()
            .filter(|(idx, _)| *idx == cat.index)
            .map(|(_, app)| app.clone())
            .collect();
        if items.is_empty() {
            continue;
        }
        groups.push(ToolGroup {
            name: cat.name.clone(),
            apps: items,
        });
    }

    // 清单缺分类信息时兜底成单组，保证列表不会因结构差异整页空白。
    if groups.is_empty() {
        groups.push(ToolGroup {
            name: "全部".into(),
            apps: apps.iter().map(|(_, app)| app.clone()).collect(),
        });
        return Ok(ToolList { groups, total });
    }

    // 「全部」放最前，打开菜单默认就能看到完整工具。
    groups.insert(
        0,
        ToolGroup {
            name: "全部".into(),
            apps: apps.iter().map(|(_, app)| app.clone()).collect(),
        },
    );
    Ok(ToolList { groups, total })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_reserved_export_schema() {
        let dir = std::env::temp_dir().join(format!("zywboot_export_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = dir.join("apps.json");
        std::fs::write(
            &json,
            r#"{
                "schema":"zytoolbox.apps.v1",
                "categories":[
                    {"index":0,"name":"全部","count":2},
                    {"index":1,"name":"系统工具","count":1},
                    {"index":2,"name":"备份还原","count":1}
                ],
                "apps":[
                    {"name":"记事本","path":"X:\\Tools\\系统工具\\notepad.exe",
                     "category":"系统工具","category_index":1,"desc":"notepad.exe","icon":null},
                    {"name":"DISM++","path":"X:\\Tools\\备份还原\\DISM++.exe",
                     "category":"备份还原","category_index":2,"desc":"DISM++.exe","icon":null}
                ]
            }"#,
        )
        .unwrap();

        let list = read_export(&json).unwrap();
        assert_eq!(list.total, 2);
        // 「全部」在最前，其后按清单分类顺序，且每个分类只含自己的工具。
        assert_eq!(
            list.groups.iter().map(|g| g.name.as_str()).collect::<Vec<_>>(),
            vec!["全部", "系统工具", "备份还原"]
        );
        assert_eq!(list.groups[0].apps.len(), 2);
        assert_eq!(list.groups[1].apps[0].name, "记事本");
        assert_eq!(list.groups[2].apps[0].path, r"X:\Tools\备份还原\DISM++.exe");
        assert!(list.groups[1].apps[0].icon.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn empty_categories_fall_back_to_single_group() {
        let dir = std::env::temp_dir().join(format!("zywboot_nocat_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = dir.join("apps.json");
        std::fs::write(
            &json,
            r#"{
                "schema":"zytoolbox.apps.v1",
                "apps":[{"name":"测试","path":"X:\\Tools\\t.exe","category_index":0}]
            }"#,
        )
        .unwrap();
        let list = read_export(&json).unwrap();
        assert_eq!(list.groups.len(), 1);
        assert_eq!(list.groups[0].name, "全部");
        assert_eq!(list.groups[0].apps.len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reads_embedded_icon_without_png_file() {
        let dir = std::env::temp_dir().join(format!("zywboot_icon_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = dir.join("apps.json");
        std::fs::write(
            &json,
            r#"{
                "schema":"zytoolbox.apps.v1",
                "categories":[{"index":1,"name":"测试","count":1}],
                "apps":[{
                    "name":"测试工具","path":"X:\\Tools\\test.exe",
                    "category":"测试","category_index":1,"desc":"test.exe","icon":null,
                    "icon_base64":"data:image/png;base64,AQID"
                }]
            }"#,
        )
        .unwrap();
        let list = read_export(&json).unwrap();
        assert!(list.groups[1].apps[0].icon.is_some());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn rejects_unknown_schema() {
        let dir = std::env::temp_dir().join(format!("zywboot_schema_test_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let json = dir.join("apps.json");
        std::fs::write(&json, r#"{"schema":"other","apps":[]}"#).unwrap();
        assert!(read_export(&json).is_err());
        let _ = std::fs::remove_dir_all(dir);
    }
}
