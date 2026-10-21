@echo off
chcp 65001 >nul 2>nul
setlocal
set "OK=0"
set "MISS=0"
echo ============================================================
echo   竹影清风PE启动核心  -  PE 运行环境自检
echo   （把本文件丢进你的 PE 里双击运行即可）
echo ============================================================
echo.
echo ---- 1) 必需系统 DLL（缺失任一会导致程序加载即崩溃）----
call :chk KERNEL32.dll
call :chk USER32.dll
call :chk advapi32.dll
call :chk gdi32.dll
call :chk ntdll.dll
call :chk ole32.dll
call :chk shell32.dll
call :chk bcryptprimitives.dll
call :chk dwmapi.dll
call :chk imm32.dll
call :chk uxtheme.dll
echo.
echo   [说明] api-ms-win-core-synch-l1-2-0.dll 只是 API 集，由
echo          kernel32 转发，上面 kernel32 存在即自动可用，无需单独检查。
echo.
echo ---- 2) 中文字体（微软雅黑 / Microsoft YaHei）----
if exist "%SystemRoot%\Fonts\msyh.ttc" (
  echo   [OK]   微软雅黑存在：%SystemRoot%\Fonts\msyh.ttc
) else (
  echo   [缺]   未发现 msyh.ttc —— 中文界面可能显示成方框，请向 PE 注入雅黑字体
  set /a MISS+=1
)
echo.
echo ---- 3) 本机架构（必须与 exe 架构一致）----
echo   PROCESSOR_ARCHITECTURE = %PROCESSOR_ARCHITECTURE%
if /i "%PROCESSOR_ARCHITECTURE%"=="AMD64" (
  echo   [OK]   64 位 PE，可运行当前 x86_64 版 ZYWBoot.exe
) else (
  echo   [注意] 非 64 位 PE：当前 exe 为 x86_64，需重新用
  echo          i686-pc-windows-msvc（32 位）或对应架构交叉编译
  set /a MISS+=1
)
echo.
echo ============================================================
if %MISS%==0 (
  echo   结论：依赖与字体基本齐全，本程序可在该 PE 正常运行。
) else (
  echo   结论：发现 %MISS% 项缺失/不匹配，请先补齐再运行 ZYWBoot.exe。
)
echo ============================================================
echo.
pause
goto :eof

:chk
if exist "%SystemRoot%\System32\%~1" (
  echo   [OK]   %~1
  set /a OK+=1
) else (
  echo   [缺]   %~1   （缺失会让程序一启动就崩）
  set /a MISS+=1
)
goto :eof
