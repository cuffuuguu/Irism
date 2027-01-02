@echo off
setlocal
pushd "%~dp0"
wsl.exe -d Ubuntu-24.04 --exec /bin/sh ./start.sh --lang=zh-TW
if errorlevel 1 pause
popd
endlocal
