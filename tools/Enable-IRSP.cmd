@echo off
setlocal
if not exist "%~dp0Irism.exe" goto missing
if not exist "%~dp0irism_thumbnail.dll" goto missing
start "" /wait "%~dp0Irism.exe" --register-irsp
if errorlevel 1 goto failed
echo Irism is registered for .irsp. If Windows asks, choose Irism.exe.
pause
exit /b 0
:missing
echo Extract the full Irism ZIP first.
pause
exit /b 2
:failed
echo Registration failed or .irsp already belongs to another application.
pause
exit /b 1
