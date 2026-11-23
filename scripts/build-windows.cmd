@echo off
setlocal
echo ===============================================================================
echo  ToolsOnDesk - Compilacao Windows Nativa (MSVC x64)
echo ===============================================================================
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0build-windows.ps1" %*
endlocal
