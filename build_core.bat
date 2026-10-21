@echo off
chcp 936 >nul
setlocal

rem ============================================================
rem  竹影清风PE启动核心 (ZYWBoot) 编译脚本
rem  竹影清风制作  FirTeam出品
rem
rem  用法：build_core.bat [x64|x86] [release|debug]
rem        不带参数 = x64 release
rem
rem  产物：target\<目标>\<配置>\ZYWBoot.exe
rem ============================================================

cd /d "%~dp0"

set ARCH=%1
if "%ARCH%"=="" set ARCH=x64
set MODE=%2
if "%MODE%"=="" set MODE=release

if /i "%ARCH%"=="x64" (
    set TARGET=x86_64-pc-windows-msvc
    set OUTDIR=x64
) else if /i "%ARCH%"=="x86" (
    set TARGET=i686-pc-windows-msvc
    set OUTDIR=x86
) else (
    echo [错误] 架构只能是 x64 或 x86
    exit /b 1
)

echo ============================================================
echo  竹影清风PE启动核心  编译  %ARCH% / %MODE%
echo  目标三元组：%TARGET%
echo ============================================================
echo.

if /i "%MODE%"=="debug" (
    cargo build --target %TARGET%
) else (
    cargo build --release --target %TARGET%
)

if errorlevel 1 (
    echo.
    echo [失败] 编译出错，请看上面的错误信息。
    exit /b 1
)

echo.
echo [完成] 产物：
if /i "%MODE%"=="debug" (
    set OUTDIR=target\%TARGET%\debug
    echo   target\%TARGET%\debug\ZYWBoot.exe
) else (
    set OUTDIR=target\%TARGET%\release
    echo   target\%TARGET%\release\ZYWBoot.exe
)
echo.

rem ============================================================
rem  本工具链的 std 是 DLL（std-*.dll），必须随 exe 一起发布，
rem  否则 PE 里双击会报“缺少 std-xxxx.dll”。这里自动从工具链里复制。
rem ============================================================
for /f "tokens=*" %%r in ('rustc --print sysroot') do set SYSROOT=%%r
set LIBDIR=%SYSROOT%\lib\rustlib\%TARGET%\lib
if exist "%LIBDIR%\std-*.dll" (
    for %%f in ("%LIBDIR%\std-*.dll") do (
        copy /y "%%f" "%OUTDIR%\" >nul
        echo [附带] 已复制运行库 %%~nxf
    )
) else (
    echo [提示] 未发现 std-*.dll，可能 std 为静态链接，可忽略。
)

echo.
endlocal

