@echo off
setlocal
cd /d "%~dp0"

echo === [1/3] cargo build --release ===
cargo build --release
if errorlevel 1 goto :fail

set "EXE=target\release\ritro-launcher.exe"
if not exist "%EXE%" (
  echo ERROR: %EXE% not found.
  goto :fail
)
echo Built: %EXE%

echo === [2/3] Inno Setup ===
set "ISCC="
if exist "%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles(x86)%\Inno Setup 6\ISCC.exe"
if exist "%ProgramFiles%\Inno Setup 6\ISCC.exe" set "ISCC=%ProgramFiles%\Inno Setup 6\ISCC.exe"
if "%ISCC%"=="" (
  echo Inno Setup 6 not found.
  echo Install it from https://jrsoftware.org/isdl.php and run this file again.
  echo The single exe is ready at %EXE%
  exit /b 0
)

echo === [3/3] building dist\RitroLauncher-Setup.exe ===
"%ISCC%" installer\installer.iss
if errorlevel 1 goto :fail
echo Done: dist\RitroLauncher-Setup.exe
exit /b 0

:fail
echo Build failed.
exit /b 1
