@echo off
setlocal
cd /d "%~dp0"
if not exist "target\release\ai-plan-monitor.exe" (
  echo 请先运行 Setup.cmd。
  pause
  exit /b 1
)
start "" "%~dp0target\release\ai-plan-monitor.exe"
