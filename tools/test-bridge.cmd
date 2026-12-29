@echo off
setlocal
pushd "%~dp0.."
if not exist target\smoke mkdir target\smoke
for /f "usebackq tokens=*" %%i in (`"%ProgramFiles(x86)%\Microsoft Visual Studio\Installer\vswhere.exe" -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationPath`) do set "VSPATH=%%i"
if not defined VSPATH exit /b 2
call "%VSPATH%\Common7\Tools\VsDevCmd.bat" -arch=x64 -no_logo
cl.exe /nologo /O2 /MT /Fotarget\smoke\test_bridge.obj /Fetarget\smoke\test_bridge.exe tools\test_bridge.c target\release\irism_core.lib ws2_32.lib userenv.lib ntdll.lib bcrypt.lib advapi32.lib kernel32.lib synchronization.lib ole32.lib shell32.lib user32.lib /link /incremental:no
if errorlevel 1 exit /b 1
target\smoke\test_bridge.exe
if errorlevel 1 exit /b 1
popd
