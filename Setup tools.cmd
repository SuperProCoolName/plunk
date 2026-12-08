@echo off
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0setup-tools.ps1"
set "setup_result=%ERRORLEVEL%"
pause
exit /b %setup_result%
