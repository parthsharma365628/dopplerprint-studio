@echo off
setlocal
title Dopplerprint
set "URL=http://127.0.0.1:8737/"

rem A second copy would share the first one's recordings, so reuse the one that is running.
curl.exe -s -f -m 3 -o NUL "%URL%api/info"
if not errorlevel 1 (
  echo Dopplerprint is already running. Opening it in your browser.
  start "" "%URL%"
  exit /b 0
)

echo.
echo  Dopplerprint
echo  ------------
echo  Finding where a recording was made needs flight logs. With a rough place, a new date downloads
echo  about 0.1 to 0.6 GB, more near big cities. Without one it is about 3.5 GB. They are kept in the
echo  "data" folder next to this file.
echo  Seeing and fixing curves needs no download.
echo.
set "ANSWER="
set /p "ANSWER=Allow flight log downloads this time? Type Y or N, then Enter [N]: "
set "ALLOW=false"
if /i "%ANSWER:~0,1%"=="Y" set "ALLOW=true"

echo.
echo  Downloads allowed: %ALLOW%. To change this, close this window and start again.
echo  Your browser will open. Keep this window open while you use Dopplerprint; close it to stop.
echo.
"%~dp0dopplerprint.exe" serve --open --cache "%~dp0data" --allow-download %ALLOW%

echo.
echo  Dopplerprint stopped. If you didn't stop it, the reason is above.
pause
