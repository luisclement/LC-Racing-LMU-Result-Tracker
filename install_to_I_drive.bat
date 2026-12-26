@echo off
setlocal
cd /d "%~dp0"

set "TARGET_DIR=I:\1_LC_Racing_Apps\LC-Racing-LMU-Result-Tracker"

if /i "%~dp0"=="%TARGET_DIR%\" (
    echo Already inside %TARGET_DIR%.
    pause
    exit /b 0
)

echo Installing update into %TARGET_DIR%...
if not exist "%TARGET_DIR%" mkdir "%TARGET_DIR%"

robocopy "%~dp0." "%TARGET_DIR%" /E /XD .git target /R:2 /W:1 >nul
if %ERRORLEVEL% GEQ 8 (
    echo Copy failed with error %ERRORLEVEL%.
    pause
    exit /b 1
)

echo.
echo Files updated cleanly in %TARGET_DIR% (existing .git and target folders preserved).
echo You can now run build_and_run.bat or push_to_github.bat from %TARGET_DIR%.
pause
