param([ValidateSet('dev', 'build', 'package', 'compile', 'test', 'check')][string]$Action = 'dev')
$ErrorActionPreference = 'Stop'
$ripletRoot = Split-Path -Parent $PSScriptRoot
$ripletVswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (!(Test-Path -LiteralPath $ripletVswhere)) { throw 'Install the Visual Studio C++ build tools first.' }
$ripletVs = & $ripletVswhere -latest -products '*' -property installationPath
if (!$ripletVs) { throw 'Visual Studio could not be found.' }
$ripletMsvc = Get-ChildItem -LiteralPath (Join-Path $ripletVs 'VC\Tools\MSVC') -Directory |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
$ripletKits = Join-Path ${env:ProgramFiles(x86)} 'Windows Kits\10'
$ripletSdk = Get-ChildItem -LiteralPath (Join-Path $ripletKits 'Lib') -Directory |
    Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'um\x64\dbghelp.lib') } |
    Sort-Object { [version]$_.Name } -Descending | Select-Object -First 1
if (!$ripletMsvc -or !$ripletSdk) { throw 'Install the MSVC x64 tools and Windows SDK in Visual Studio Installer.' }
$ripletCompiler = Join-Path $ripletMsvc.FullName 'bin\Hostx64\x64'
$ripletSdkBin = Join-Path $ripletKits ('bin\' + $ripletSdk.Name + '\x64')
$ripletCargo = Join-Path $env:USERPROFILE '.cargo\bin'
$env:PATH = "$ripletCargo;$ripletCompiler;$ripletSdkBin;$env:PATH"
$env:LIB = @((Join-Path $ripletMsvc.FullName 'lib\x64'), (Join-Path $ripletSdk.FullName 'um\x64'), (Join-Path $ripletSdk.FullName 'ucrt\x64')) -join ';'
$ripletHeaders = Join-Path $ripletKits ('Include\' + $ripletSdk.Name)
$env:INCLUDE = @((Join-Path $ripletMsvc.FullName 'include'), (Join-Path $ripletHeaders 'ucrt'), (Join-Path $ripletHeaders 'shared'), (Join-Path $ripletHeaders 'um'), (Join-Path $ripletHeaders 'winrt')) -join ';'
Push-Location $ripletRoot
try {
    switch ($Action) {
        'test' { & cargo test --manifest-path src-tauri/Cargo.toml }
        'check' { & cargo check --manifest-path src-tauri/Cargo.toml }
        'compile' { & cargo build --manifest-path src-tauri/Cargo.toml }
        'package' { & npm.cmd run tauri -- build --ci }
        'build' { & npm.cmd run tauri -- build --no-bundle }
        'dev' { & npm.cmd run tauri -- dev }
    }
    if ($LASTEXITCODE -ne 0) { throw "Native $Action failed with exit code $LASTEXITCODE." }
} finally { Pop-Location }
