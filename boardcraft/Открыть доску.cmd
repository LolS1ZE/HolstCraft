@echo off
set "BOARDCRAFT_BOARD=1"
set "BOARDCRAFT_PROJECT=%~dp0projects\my-board"
set "PHOTOCRAFT_CONFIG_DIR=%~dp0.local\config"
start "" /D "%~dp0" "%~dp0vendor\photocraft\target\debug\boardcraft.exe" --new-instance
