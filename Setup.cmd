@echo off
chcp 65001 >nul
cd /d "%~dp0"
set "PATH=%USERPROFILE%\.cargo\bin;%PATH%"

where cargo >nul 2>nul
if errorlevel 1 (
  echo 未找到 Rust。请先安装 Rust，并安装 Visual Studio C++ 生成工具。
  echo https://rustup.rs/
  echo https://visualstudio.microsoft.com/visual-cpp-build-tools/
  pause
  exit /b 1
)

echo 正在编译 AI Plan 用量...
cargo build --locked --release
if errorlevel 1 (
  echo 编译失败。如果提示找不到 link.exe，请安装 Visual Studio C++ 生成工具，并勾选“使用 C++ 的桌面开发”。
  pause
  exit /b 1
)
