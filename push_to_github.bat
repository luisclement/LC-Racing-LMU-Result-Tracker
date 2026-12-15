@echo off
cd /d "%~dp0"

echo Initializing Git repository...
git init
git branch -M main
git add .
git commit -m "Update: LC Racing LMU Result Tracker v3 (Ref Times, Purple Sectors, Track Filter, Modern UI)"

echo.
echo Pushing to GitHub...
git remote remove origin 2>nul
git remote add origin https://github.com/luisclement/LC-Racing-LMU-Result-Tracker.git
git push -u origin main

pause
