# Removes Chromalens GC-MS installed by install.ps1: the program folder and its shortcuts.
# Your settings and converted files are kept.
$ErrorActionPreference = 'Stop'

$target = Join-Path $env:LOCALAPPDATA 'Programs\Chromalens GC-MS'
$shortcuts = @(
    (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Chromalens GC-MS.lnk'),
    (Join-Path ([Environment]::GetFolderPath('Programs')) 'Chromalens GC-MS.lnk')
)
foreach ($path in $shortcuts) {
    if (Test-Path $path) { Remove-Item -LiteralPath $path -Force }
}
if (Test-Path $target) {
    Remove-Item -LiteralPath $target -Recurse -Force
    Write-Output "Removed $target"
} else {
    Write-Output 'Chromalens GC-MS is not installed in the usual place.'
}
