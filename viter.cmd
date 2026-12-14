@echo off
setlocal
cd /d "%~dp0"
rem Local build tools are optional. A standard Developer Command Prompt works without them.
if exist ".tools\trunk.exe" set "PATH=%CD%\.tools;%PATH%"
set "VCROOT=%CD%\.tools\Contents\VC\Tools\MSVC\14.44.35207"
if exist "%VCROOT%\bin\Hostx64\x64\link.exe" call :local_msvc
if /i "%~1"=="dev" goto run
if /i "%~1"=="build" goto run
if /i "%~1"=="verify" goto run
echo Usage: viter.cmd dev ^| build ^| verify
exit /b 2
:run
call npm.cmd run %1
exit /b %errorlevel%
:local_msvc
set "SDK=%ProgramFiles(x86)%\Windows Kits\10"
set "VER=10.0.26100.0"
set "PATH=%VCROOT%\bin\Hostx64\x64;%SDK%\bin\%VER%\x64;%PATH%"
set "INCLUDE=%VCROOT%\include;%SDK%\Include\%VER%\ucrt;%SDK%\Include\%VER%\um;%SDK%\Include\%VER%\shared;%SDK%\Include\%VER%\winrt"
set "LIB=%VCROOT%\lib\x64;%SDK%\Lib\%VER%\ucrt\x64;%SDK%\Lib\%VER%\um\x64"
set "WindowsSdkDir=%SDK%\"
set "WindowsSDKVersion=%VER%\"
set "VCINSTALLDIR=%VCROOT%\"
set "VCToolsInstallDir=%VCROOT%\"
set "VSCMD_ARG_TGT_ARCH=x64"
set "RC=rc.exe"
exit /b 0
