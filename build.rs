// build.rs —— 把图标与版本信息编译进 exe；找不到 rc.exe 时静默跳过（不阻断构建）
use std::path::{Path, PathBuf};
use std::process::Command;

fn find_rc() -> Option<(PathBuf, PathBuf, PathBuf)> {
    let kits = Path::new("C:\\Program Files (x86)\\Windows Kits\\10");
    let bin = kits.join("bin");
    let inc = kits.join("Include");

    let mut vers: Vec<String> = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&bin) {
        for e in rd.flatten() {
            let n = e.file_name().to_string_lossy().to_string();
            if n.starts_with("10.") && e.path().is_dir() {
                vers.push(n);
            }
        }
    }
    vers.sort();
    vers.reverse();

    for v in &vers {
        let rc = bin.join(v).join("x64").join("rc.exe");
        let um = inc.join(v).join("um");
        let shared = inc.join(v).join("shared");
        if rc.exists() {
            return Some((rc, um, shared));
        }
    }
    None
}

/// 内嵌字体缺失时提前给出人话错误（否则只会在 fonts.rs 报 include_bytes 找不到文件）。
/// 仓库不收录字体文件（微软雅黑子集，授权原因），构建前必须自行放入。
fn check_fonts() {
    println!("cargo:rerun-if-changed=res/font/zhw.ttf");
    println!("cargo:rerun-if-changed=res/font/zhw_bold.ttf");

    let need = ["res/font/zhw.ttf", "res/font/zhw_bold.ttf"];
    let missing: Vec<&str> = need
        .iter()
        .copied()
        .filter(|p| !Path::new(p).exists())
        .collect();

    if missing.is_empty() {
        return;
    }

    panic!(
        "\n\n\
         ============================================================\n\
         缺少内嵌字体文件：{}\n\
         ------------------------------------------------------------\n\
         本仓库不收录字体（Microsoft YaHei 子集，授权原因）。\n\
         构建前请把两套字体放到下面路径（缺一不可）：\n\
           res/font/zhw.ttf        Regular，family 名必须是 ZYWUI\n\
           res/font/zhw_bold.ttf   Bold，family 名必须同为 ZYWUI，weight=700\n\
         要求与生成方法见 res/font/README.md。\n\
         ============================================================\n",
        missing.join("、")
    );
}

fn main() {
    check_fonts();

    println!("cargo:rerun-if-changed=res/app.rc");
    println!("cargo:rerun-if-changed=res/app.ico");
    println!("cargo:rerun-if-changed=res/app.manifest");

    let out = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    let res = out.join("zywboot.res");

    let (rc, um, shared) = match find_rc() {
        Some(v) => v,
        None => {
            println!("cargo:warning=rc.exe not found, skipping icon resource");
            return;
        }
    };

    let res_dir = Path::new("res")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("res"));
    let rc_file = Path::new("res/app.rc")
        .canonicalize()
        .unwrap_or_else(|_| PathBuf::from("res/app.rc"));

    let out_res = match Command::new(&rc)
        .arg("/nologo")
        .arg(format!("/fo{}", res.display()))
        .arg(format!("/i{}", um.display()))
        .arg(format!("/i{}", shared.display()))
        .arg(format!("/i{}", res_dir.display()))
        .arg(&rc_file)
        .output()
    {
        Ok(o) => o,
        Err(e) => {
            println!("cargo:warning=rc.exe spawn failed: {}", e);
            return;
        }
    };

    if out_res.status.success() && res.exists() {
        println!("cargo:rustc-link-arg={}", res.display());
    } else {
        let err = String::from_utf8_lossy(&out_res.stderr);
        let o = String::from_utf8_lossy(&out_res.stdout);
        println!("cargo:warning=rc failed: {}{}", o.trim(), err.trim());
    }
}
