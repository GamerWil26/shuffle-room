@echo off
setlocal
cd /d "%~dp0"
echo Preparing video playback. The first launch downloads verified tools for this Windows user.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Setup-Playback.ps1"
if errorlevel 1 goto fail
echo Preparing YouTube support. If this download fails, local videos can still play.
powershell.exe -NoProfile -ExecutionPolicy Bypass -File "%~dp0Setup-Playback.ps1" -YouTube
if errorlevel 1 echo YouTube tools unavailable. Run this launcher again to retry setup.
"%~dp0shuffle-room.exe" %*
if not errorlevel 1 exit /b 0
:fail
echo Setup or playback could not start. See the error above.
pause
exit /b 1
