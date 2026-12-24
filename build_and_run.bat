@echo off
cd /d "%~dp0"

echo Running unit tests...
cargo test
if errorlevel 1 (
    echo Tests failed!
    pause
    exit /b 1
)

echo Building release executable with LC-Racing icon...
cargo build --release
if errorlevel 1 (
    echo Build failed!
    pause
    exit /b 1
)

echo Launching LC Racing - LMU Result Tracker...
start "" "target\release\lmu-pb.exe"
