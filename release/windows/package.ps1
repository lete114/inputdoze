# Packages the Windows release artifacts: a per-user installer and a portable
# zip. The executable and the icon come from the workspace build; NSIS is
# installed by the release workflow.
#
#   pwsh release/windows/package.ps1 -Version 0.1.0 -Task stage
#   pwsh release/windows/package.ps1 -Version 0.1.0 -Task portable
#   pwsh release/windows/package.ps1 -Version 0.1.0 -Task installer
param(
    [Parameter(Mandatory)][string]$Version,
    [Parameter(Mandatory)][ValidateSet('stage', 'portable', 'installer')][string]$Task,
    [string]$Target = 'x86_64-pc-windows-msvc'
)

$ErrorActionPreference = 'Stop'

$root = (Resolve-Path "$PSScriptRoot/../..").Path
$stage = Join-Path $root 'target/windows-stage'
$exe = Join-Path $root "target/$Target/release/inputdoze.exe"
$icon = Join-Path $root 'assets/icon.ico'

switch ($Task) {
    'stage' {
        if (-not (Test-Path $exe)) { throw "missing $exe" }
        if (-not (Test-Path $icon)) { throw "missing $icon" }
        Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue
        New-Item -ItemType Directory $stage | Out-Null
        Copy-Item $exe $stage
        Copy-Item $icon $stage
        Copy-Item (Join-Path $root 'LICENSE') $stage
    }
    'portable' {
        $zip = Join-Path $root "target/InputDoze-$Version-portable.zip"
        Remove-Item $zip -Force -ErrorAction SilentlyContinue
        Copy-Item (Join-Path $PSScriptRoot 'portable-readme.txt') (Join-Path $stage 'README.txt') -Force
        # Enumerate every file, so the archive never contains the staging path.
        $items = @('inputdoze.exe', 'LICENSE', 'README.txt') | ForEach-Object { Join-Path $stage $_ }
        Compress-Archive -Path $items -DestinationPath $zip
        Write-Output "built $zip"
    }
    'installer' {
        $makensis = Join-Path ${env:ProgramFiles(x86)} 'NSIS/makensis.exe'
        if (-not (Test-Path $makensis)) { throw 'NSIS is not installed (choco install nsis)' }
        & $makensis "/DVERSION=$Version" "/DSOURCE=$stage" (Join-Path $PSScriptRoot 'installer.nsi')
        if ($LASTEXITCODE -ne 0) { throw "makensis failed with $LASTEXITCODE" }
        $built = Join-Path $stage "InputDoze-$Version-setup.exe"
        Move-Item $built (Join-Path $root "target/InputDoze-$Version-setup.exe") -Force
        Write-Output "built $root/target/InputDoze-$Version-setup.exe"
    }
}
