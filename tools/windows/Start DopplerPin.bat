@echo off
setlocal
title DopplerPin
set "URL=http://127.0.0.1:8737/"

rem A second copy would share the first one's recordings, so reuse the one that is running.
curl.exe -s -f -m 3 -o NUL "%URL%api/info"
if not errorlevel 1 (
  echo DopplerPin is already running. Opening it in your browser.
  start "" "%URL%"
  exit /b 0
)

rem Before 26/12/26 the download was a folder called Dopplerprint. Bring its data along.
set "DATA=%~dp0data"
for %%D in ("%~dp0..\Dopplerprint\data" "%~dp0..\..\Dopplerprint\data" "%~dp0..\..\Dopplerprint-Windows\Dopplerprint\data") do call :adopt "%%~fD"

echo.
echo  DopplerPin
echo  ----------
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
echo  Your browser will open. Keep this window open while you use DopplerPin; close it to stop.
echo.
"%~dp0DopplerPin.exe" serve --open --cache "%DATA%" --allow-download %ALLOW%

echo.
echo  DopplerPin stopped. If you didn't stop it, the reason is above.
pause
exit /b

:adopt
if exist "%~dp0data" exit /b
if not "%DATA%"=="%~dp0data" exit /b
if not exist "%~1" exit /b
move "%~1" "%~dp0data" >nul
if errorlevel 1 goto in_place
echo  Moved your recordings, results and flight logs here from "%~1".
exit /b
:in_place
set "DATA=%~1"
echo  Using your recordings, results and flight logs in "%~1".
exit /b
