@echo off
rem Compila o editor com o compilador C# que ja vem no Windows (.NET Framework 4).
rem Nao precisa instalar nada.
setlocal
set CSC=%WINDIR%\Microsoft.NET\Framework64\v4.0.30319\csc.exe
if not exist "%CSC%" set CSC=%WINDIR%\Microsoft.NET\Framework\v4.0.30319\csc.exe
if not exist "%CSC%" (
  echo Nao encontrei o csc.exe do .NET Framework 4.
  exit /b 1
)
cd /d "%~dp0"
"%CSC%" /nologo /target:winexe /optimize+ /codepage:65001 /out:TFM2NamesEditor.exe ^
  /r:System.dll /r:System.Core.dll /r:System.Drawing.dll /r:System.Windows.Forms.dll ^
  TFM2NamesEditor.cs
if errorlevel 1 exit /b 1
echo OK: TFM2NamesEditor.exe
copy /y TFM2NamesEditor.exe "..\mod\tfm2_esports_names\" >nul
echo Copiado para a pasta do mod.
