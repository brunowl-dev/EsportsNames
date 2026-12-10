@echo off
rem Compila o mod (Rust) e o editor (C#) e instala em <jogo>\mods\tfm2_esports_names\.
rem Uso: install.bat ["C:\caminho\do\Teamfight Manager2"]
setlocal
set GAME=%~1
if "%GAME%"=="" set GAME=C:\Program Files (x86)\Steam\steamapps\common\Teamfight Manager2
if not exist "%GAME%\TeamfightManager2.exe" (
  echo Nao achei o jogo em "%GAME%". Passe a pasta do jogo como argumento.
  exit /b 1
)
cd /d "%~dp0"

if not exist "mod\mod-api-stable" (
  echo Copiando o SDK do jogo para mod\mod-api-stable...
  xcopy /e /i /q /y "%GAME%\mod-sdk-stable\mod-api-stable" "mod\mod-api-stable" >nul || exit /b 1
)

pushd mod\tfm2_esports_names
cargo test --quiet || (popd & exit /b 1)
cargo build --release || (popd & exit /b 1)
popd

call editor\build.bat || exit /b 1

set DEST=%GAME%\mods\tfm2_esports_names
if not exist "%DEST%" mkdir "%DEST%"
copy /y "mod\tfm2_esports_names\target\release\tfm2_esports_names.dll" "%DEST%\" >nul || exit /b 1
copy /y "mod\tfm2_esports_names\mod.mod_info" "%DEST%\" >nul || exit /b 1
copy /y "mod\tfm2_esports_names\TFM2NamesEditor.exe" "%DEST%\" >nul || exit /b 1
copy /y "mod\tfm2_esports_names\preview.png" "%DEST%\" >nul || exit /b 1
echo Instalado em "%DEST%".
