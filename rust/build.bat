@echo off
rem Build etterna-rs. Usage: build.bat [release|debug|check|test|clippy] [jobs]
rem Default: release with 2 jobs (keeps the PC usable while it compiles).
setlocal
cd /d "%~dp0"
set MODE=%~1
if "%MODE%"=="" set MODE=release
set JOBS=%~2
if "%JOBS%"=="" set JOBS=2

where cargo >nul 2>nul || (echo cargo not found: install Rust from https://rustup.rs & exit /b 1)

if /i "%MODE%"=="release" (
    cargo build --release -j %JOBS%
) else if /i "%MODE%"=="debug" (
    cargo build -j %JOBS%
) else if /i "%MODE%"=="check" (
    cargo check --tests -j %JOBS%
) else if /i "%MODE%"=="test" (
    cargo test -j %JOBS% -- --test-threads=%JOBS%
) else if /i "%MODE%"=="clippy" (
    cargo clippy --tests -j %JOBS%
) else (
    echo Unknown mode "%MODE%". Use release, debug, check, test or clippy.
    exit /b 1
)
set ERR=%ERRORLEVEL%
if not "%ERR%"=="0" (echo Build failed. & exit /b %ERR%)
if /i "%MODE%"=="release" echo Built target\release\etterna-rs.exe
exit /b 0
