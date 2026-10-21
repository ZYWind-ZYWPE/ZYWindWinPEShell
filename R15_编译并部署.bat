@echo off
chcp 936 >nul
setlocal enabledelayedexpansion
rem ================================================================
rem  ZYWBoot（竹影清风PE启动核心）R15 一键编译 + 部署
rem  用法：双击本文件即可
rem
rem  R15 修复的五件事：
rem    1) 点语言栏里的搜狗输入法没反应   -> TSF vtable 权威下标 + STA 线程
rem    2) 桌面环境下搜狗输入法不显示      -> 三级来源（TSF活动 / 前台HKL / 上次选择）
rem    3) 语言栏里没有默认英语            -> 列表强制补「英语(美国)」，语言格显示 EN
rem    4) 任务栏图标不是真实程序图标      -> ExtractIconExW 取 exe 图标，无则自绘兜底
rem    5) 网络列表刷新失败「提示缺 dll」  -> 真相是位置权限；讲清原因 + 打开设置 + 已保存网络
rem ================================================================

cd /d "%~dp0"
echo ================================================================
echo  竹影清风PE启动核心  ZYWBoot  R15  编译 + 部署
echo ================================================================
echo.

echo [1/4] 清理可能损坏的构建缓存...
if exist "target\release\deps" (
    del /q "target\release\deps\zune_inflate-*" 2>nul
    del /q "target\release\deps\image-*" 2>nul
    del /q "target\release\deps\gif-*" 2>nul
)
if exist "target\.rustc_info.json" del /q "target\.rustc_info.json" 2>nul
echo      完成
echo.

echo [2/4] 编译（cargo build --release --target x86_64-pc-windows-msvc）...
echo      首次编译 image 系列依赖需要几分钟，请耐心等待。
cargo build --release --target x86_64-pc-windows-msvc
if errorlevel 1 (
    echo.
    echo ================================================================
    echo  [失败] 编译出错。
    echo  如果是 zune-inflate / core 相关的报错，请执行一次彻底清理后重试：
    echo      cargo clean
    echo      cargo build --release --target x86_64-pc-windows-msvc
    echo ================================================================
    pause
    exit /b 1
)
echo.
echo [3/4] 复制 std-*.dll 到产物目录...
for /f "tokens=*" %%r in ('rustc --print sysroot') do set SYSROOT=%%r
set LIBDIR=%SYSROOT%\lib\rustlib\x86_64-pc-windows-msvc\lib
set OUTDIR=target\x86_64-pc-windows-msvc\release
if not exist "%OUTDIR%" set OUTDIR=target\release
if exist "%LIBDIR%\std-*.dll" (
    for %%f in ("%LIBDIR%\std-*.dll") do (
        copy /y "%%f" "%OUTDIR%\" >nul
        echo      附带 %%~nxf
    )
) else (
    echo      未发现 std-*.dll（可能为静态链接，可忽略）
)
echo.

echo [4/4] 部署到两个 PE 根目录 + 交付目录...
set OUTDIR_FULL=%CD%\%OUTDIR%
call :deploy "%OUTDIR_FULL%"
echo.
echo ================================================================
echo  [完成] 产物目录：%OUTDIR%
echo         已部署到两个 PE 的 Windows\System32\ 与 20261004final\
echo ================================================================
pause
exit /b 0

:deploy
set SRC=%~1
set PE1=D:\BaiduNetdiskDownload\PE启动盘制作\11PEX64\Windows\System32
set PE2=D:\竹影清风PE\WIN11PE64一键制作通用版2025分享版\WIN11PE64\zh-CN\zh-CN-25H2\Windows\System32
set FIN=D:\竹影清风PE\20261004final

for %%D in ("%PE1%" "%PE2%" "%FIN%") do (
    if exist "%%~D" (
        copy /y "%SRC%\ZYWBoot.exe" "%%~D\ZYWBoot.exe" >nul 2>nul
        if exist "%%~D\ZYWBoot.exe" echo      部署 ZYWBoot.exe -^> %%~D
        for %%f in ("%SRC%\std-*.dll") do (
            if exist "%%f" copy /y "%%f" "%%~D\" >nul 2>nul
        )
    ) else (
        echo      跳过（目录不存在）：%%~D
    )
)
exit /b 0
