# Builds the Windows release and packs it into dist\Chromalens-GC-MS-Windows.zip
# Run from the app folder:  powershell -ExecutionPolicy Bypass -File packaging\windows\package.ps1
$ErrorActionPreference = 'Stop'
$app = Split-Path -Parent (Split-Path -Parent $PSScriptRoot)
Set-Location $app

cargo build --release
if ($LASTEXITCODE -ne 0) { throw 'cargo build --release failed' }

$dist = Join-Path $app 'dist'
$folder = Join-Path $dist 'Chromalens-GC-MS-Windows'
if (Test-Path $folder) { Remove-Item -Recurse -Force $folder }
New-Item -ItemType Directory -Force $folder | Out-Null

Copy-Item (Join-Path $app 'target\release\chromalens-gcms.exe') (Join-Path $folder 'Chromalens GC-MS.exe')
& (Join-Path $app 'target\release\chromalens-gcms.exe') --write-ico (Join-Path $folder 'chromalens.ico') | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'README.txt') (Join-Path $folder 'README.txt')
foreach ($file in @('install.ps1', 'uninstall.ps1', 'Install Chromalens.bat')) {
    Copy-Item (Join-Path $PSScriptRoot $file) (Join-Path $folder $file)
}

# ThermoRawFileParser converts Orbitrap .raw files, so every package must include it.
# On this computer the copy in the inbox folder is used. Anywhere else (for example GitHub's
# build machines, which only have the app folder) the official Windows build is downloaded.
$parserSource = Join-Path (Split-Path -Parent $app) 'inbox\ThermoRawFileParser-v.2.0.0-dev-win'
if (-not (Test-Path (Join-Path $parserSource 'ThermoRawFileParser.exe'))) {
    $parserUrl = 'https://github.com/CompOmics/ThermoRawFileParser/releases/download/v.2.0.0-dev/ThermoRawFileParser-v.2.0.0-dev-win.zip'
    $work = Join-Path ([IO.Path]::GetTempPath()) ('trfp-' + [guid]::NewGuid().ToString('N'))
    New-Item -ItemType Directory -Force $work | Out-Null
    $zipFile = Join-Path $work 'ThermoRawFileParser-win.zip'
    Write-Output "Downloading ThermoRawFileParser from $parserUrl"
    Invoke-WebRequest -Uri $parserUrl -OutFile $zipFile -UseBasicParsing
    $unpacked = Join-Path $work 'unpacked'
    Expand-Archive -LiteralPath $zipFile -DestinationPath $unpacked
    $exe = Get-ChildItem -LiteralPath $unpacked -Recurse -Filter 'ThermoRawFileParser.exe' | Select-Object -First 1
    if (-not $exe) { throw 'The downloaded ThermoRawFileParser zip does not contain ThermoRawFileParser.exe.' }
    $parserSource = $exe.DirectoryName
}
if (-not (Test-Path (Join-Path $parserSource 'ThermoRawFileParser.exe'))) {
    throw 'ThermoRawFileParser.exe was not found. The package would not convert Orbitrap .raw files.'
}
Copy-Item -Recurse -LiteralPath $parserSource (Join-Path $folder 'ThermoRawFileParser')
if (-not (Test-Path (Join-Path $folder 'ThermoRawFileParser\ThermoRawFileParser.exe'))) {
    throw 'ThermoRawFileParser was not copied into the package.'
}
Write-Output 'Included ThermoRawFileParser.'

$zip = Join-Path $dist 'Chromalens-GC-MS-Windows.zip'
if (Test-Path $zip) { Remove-Item -Force $zip }
Compress-Archive -Path "$folder\*" -DestinationPath $zip
Write-Output "Done: $zip"

