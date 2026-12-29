# Собирает готовый подарок: папку target\Подарок\Cooplex на двоих и такой же zip-архив.
# Запуск из корня проекта:  powershell -ExecutionPolicy Bypass -File gift.ps1
$ErrorActionPreference = 'Stop'
$root = $PSScriptRoot
Push-Location $root
try {
    $ErrorActionPreference = 'Continue'  # cargo пишет ход сборки в поток ошибок, это нормально
    cargo build --release -p cooplex
    if ($LASTEXITCODE -ne 0) { throw 'Сборка не удалась' }
} finally { Pop-Location; $ErrorActionPreference = 'Stop' }

$out = Join-Path $root 'target\Подарок'
$dir = Join-Path $out 'Cooplex на двоих'
$assets = Join-Path $root 'crates\cooplex\assets'
New-Item -ItemType Directory -Force (Join-Path $dir 'Уровни'), (Join-Path $dir 'Лицензии шрифтов') | Out-Null
Copy-Item (Join-Path $root 'target\release\cooplex.exe') (Join-Path $dir 'Cooplex на двоих.exe') -Force
# Письмо не затираем: в нём могут быть уже написаны свои слова.
$letter = Join-Path $dir 'письмо.txt'
if (-not (Test-Path $letter)) { Copy-Item (Join-Path $assets 'письмо.txt') $letter }
Copy-Item (Join-Path $assets 'пример.txt') (Join-Path $dir 'Уровни\Пример.txt') -Force
Copy-Item (Join-Path $assets 'fonts\*-OFL.txt') (Join-Path $dir 'Лицензии шрифтов') -Force
Compress-Archive -Path $dir -DestinationPath (Join-Path $out 'Cooplex на двоих.zip') -Force
Get-ChildItem $out -Recurse -File | ForEach-Object { '{0,8:N1} МБ  {1}' -f ($_.Length / 1MB), $_.FullName.Substring($out.Length + 1) }
