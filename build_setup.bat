@echo off
rem Tests and builds the program, then makes dist\LCRacing-LMU-Result-Tracker-Setup-v*.exe (needs Rust and Inno Setup).
cd /d "%~dp0"
cargo test --release || goto :failed
cargo build --release || goto :failed
set "ISCC=C:\Program Files\Inno Setup 7\ISCC.exe"
if not exist "%ISCC%" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
"%ISCC%" /Qp setup.iss || goto :failed
echo Done: see the dist folder.
if not defined NOPAUSE pause
exit /b 0

:failed
echo Build failed.
if not defined NOPAUSE pause
exit /b 1
