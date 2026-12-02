# Installs Chromalens GC-MS for the current user (no administrator rights needed).
# It copies the program and the ThermoRawFileParser converter to
#   %LOCALAPPDATA%\Programs\Chromalens GC-MS
# creates Desktop and Start menu shortcuts, and tells Chromalens where the converter is.
# Run it from the unzipped folder:  powershell -ExecutionPolicy Bypass -File install.ps1
$ErrorActionPreference = 'Stop'

$source = $PSScriptRoot
$target = Join-Path $env:LOCALAPPDATA 'Programs\Chromalens GC-MS'
$exeName = 'Chromalens GC-MS.exe'
$parser = Join-Path $target 'ThermoRawFileParser\ThermoRawFileParser.exe'

if (-not (Test-Path (Join-Path $source $exeName))) {
    throw "Could not find '$exeName' next to this script. Unzip the whole folder first."
}

Write-Output "Installing to $target"
New-Item -ItemType Directory -Force $target | Out-Null

# Copy everything except the installer scripts themselves.
Get-ChildItem -LiteralPath $source -Force | Where-Object {
    $_.Name -notin @('install.ps1', 'uninstall.ps1', 'Install Chromalens.bat')
} | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination $target -Recurse -Force
}

# Files downloaded from the internet carry a "blocked" mark; remove it so the converter runs.
Get-ChildItem -LiteralPath $target -Recurse -File | Unblock-File -ErrorAction SilentlyContinue

# Shortcuts on the Desktop and in the Start menu.
$shell = New-Object -ComObject WScript.Shell
$programExe = Join-Path $target $exeName
$shortcuts = @(
    (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Chromalens GC-MS.lnk'),
    (Join-Path ([Environment]::GetFolderPath('Programs')) 'Chromalens GC-MS.lnk')
)
foreach ($path in $shortcuts) {
    $link = $shell.CreateShortcut($path)
    $link.TargetPath = $programExe
    $link.WorkingDirectory = $target
    $link.Description = 'Chromalens GC-MS'
    $icon = Join-Path $target 'chromalens.ico'
    if (Test-Path $icon) { $link.IconLocation = $icon }
    $link.Save()
}

# Point Chromalens at the installed converter (it is also found next to the program by default).
if (Test-Path $parser) {
    $settings = Join-Path $env:APPDATA 'Chromalens GC-MS'
    New-Item -ItemType Directory -Force $settings | Out-Null
    # Written without a byte-order mark, so the app reads the path exactly.
    [IO.File]::WriteAllText((Join-Path $settings 'thermo-parser-location.txt'), $parser)
    Write-Output 'Installed ThermoRawFileParser for Orbitrap .raw files.'
} else {
    Write-Output 'Warning: ThermoRawFileParser was not in this package. RAW files will need ProteoWizard msconvert.'
}

Write-Output ''
Write-Output 'Done. Open "Chromalens GC-MS" from the Desktop or the Start menu.'
Write-Output 'To remove it later, run uninstall.ps1 from the folder you unzipped.'
