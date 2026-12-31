@echo off
setlocal
if not exist "%~dp0Irism.exe" goto missing
start "" /wait "%~dp0Irism.exe" --unregister-irsp
if errorlevel 1 goto failed
echo Removed this Irism installation's Explorer integration.
pause
exit /b 0
:missing
echo Run this file from the folder containing Irism.exe.
pause
exit /b 2
:failed
echo Cannot unregister. Check whether another copy of Irism manages .irsp.
pause
exit /b 1
