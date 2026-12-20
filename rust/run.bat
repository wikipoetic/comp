@echo off
rem Run etterna-rs (release), building it first if needed.
rem Any arguments go to the game, e.g.:
rem   run.bat                      menus
rem   run.bat menu --windowed      menus in a window
rem   run.bat play "song name" -r 1.2
rem   run.bat --game-dir C:\Games\comp
rem Set ETTERNA_RS_SCREEN=select|settings|theme|dans|... to open on a screen.
rem Set NOBUILD=1 to skip the build step.
setlocal
cd /d "%~dp0"
if not "%NOBUILD%"=="1" (
    call build.bat release || exit /b 1
)
if not exist target\release\etterna-rs.exe (echo target\release\etterna-rs.exe is missing & exit /b 1)
target\release\etterna-rs.exe %*
