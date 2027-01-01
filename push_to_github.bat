@echo off
setlocal
cd /d "%~dp0"

set "REPO_URL=https://github.com/luisclement/LC-Racing-LMU-Result-Tracker.git"
set "COMMIT_MSG=v5.0.1: LCRacing LMU Result Tracker, new window, icon and setup program"

if not exist ".git" (
    echo Initializing Git repository...
    git init
    git branch -M main
)

git remote get-url origin >nul 2>&1
if errorlevel 1 (
    git remote add origin "%REPO_URL%"
) else (
    git remote set-url origin "%REPO_URL%"
)

echo Fetching latest history from GitHub...
git fetch origin

git rev-parse --verify origin/main >nul 2>&1
if not errorlevel 1 (
    git merge-base --is-ancestor origin/main HEAD >nul 2>&1
    if errorlevel 1 (
        echo Syncing local working tree onto origin/main without losing your changes...
        git reset --soft origin/main
    )
)

git add -A

git diff --cached --quiet
if errorlevel 1 (
    echo Committing: %COMMIT_MSG%
    git commit -m "%COMMIT_MSG%"
) else (
    echo No new file changes to commit.
)

echo Pushing to GitHub...
git push -u origin main
if errorlevel 1 (
    echo.
    echo Push failed. Check the message above.
    pause
    exit /b 1
)

echo.
echo Successfully pushed to GitHub!
pause
