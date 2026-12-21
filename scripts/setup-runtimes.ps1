param([ValidateSet('auto','cpu')][string]$Backend = 'auto')
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# npm can pass PowerShell 7 module paths to Windows PowerShell 5.1.
$env:PSModulePath = Join-Path $PSHOME 'Modules'
Import-Module Microsoft.PowerShell.Utility
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.IO.Compression.FileSystem
$root = Join-Path $env:LOCALAPPDATA 'app.riplet.desktop\runtimes'
New-Item -ItemType Directory -Path $root -Force | Out-Null

# Pin the exact Windows builds tested together. Never execute an unverified download.
function Install-RipletEngine([string]$url, [string]$hash, [string]$binary, [string]$folder) {
    $archive = Join-Path $root ($hash + '.zip')
    if (!(Test-Path -LiteralPath $archive) -or (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $hash) {
        $part = $archive + '.part'
        Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $part -TimeoutSec 180
        if ((Get-FileHash -LiteralPath $part -Algorithm SHA256).Hash -ne $hash) { throw 'Engine download failed verification.' }
        Move-Item -LiteralPath $part -Destination $archive -Force
    }
    $dir = Join-Path $root $folder
    $base = [IO.Path]::GetFullPath($dir) + '\'
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        $total = 0L
        foreach ($entry in $zip.Entries) {
            $total += $entry.Length
            $path = [IO.Path]::GetFullPath((Join-Path $dir $entry.FullName))
            if ($total -gt 1GB -or !$path.StartsWith($base,[StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid engine archive.' }
            if (!$entry.Name) { continue }
            [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path)) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$path,$true)
        }
    } finally { $zip.Dispose() }
    $exe = Get-ChildItem -LiteralPath $dir -Filter $binary -Recurse -File | Select-Object -First 1
    if (!$exe) { throw "Missing $binary" }
    return $exe.FullName
}

function Install-RipletPair([string]$mode) {
    $gpu = $mode -eq 'vulkan'
    $speechHash = if ($gpu) { '3427c6c73003fbb68faa6ff1c0a71adabf22a1814688da6bde05ed8a144a91ea' } else { '18b422adc6866fcc0778c6505a5ea0bd5d4e10e4916cde6b8687b63ac25ae3c8' }

    $speech = Install-RipletEngine "https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-windows-x86_64-$mode.zip" $speechHash 'nemo-speech.exe' "nemo\0.3.1-$mode"
    $diagnostic = & $speech --json doctor | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or !$diagnostic.features.realtime_websocket) { throw 'Speech engine failed its self-test.' }
    if ($gpu) {
        $device = $diagnostic.devices | Where-Object { $_.type -eq 'gpu' -and $_.name -match '^Vulkan[0-9]+$' -and $_.memory_total -ge 4GB } | Sort-Object memory_total -Descending | Select-Object -First 1
        if (!$device -or !$diagnostic.driver_runtime_compatible) { throw 'No compatible dedicated Vulkan GPU.' }
    }
    $base = 'https://github.com/ggml-org/llama.cpp/releases/download/b13550'
    $manifest = @{speech=$speech; backend=$mode}
    if ($gpu) {
        $manifest.speech_device = 'vulkan:' + $device.name.Substring(6)
        $manifest.gpu = $device.description
        if ($device.description -match 'NVIDIA' -and (Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\nvcuda.dll'))) {
            try {
                $text = Install-RipletEngine "$base/llama-b13550-bin-win-cuda-12.4-x64.zip" 'b3feacb4abdaa00d908875267ec1029fb546c7d6d70a4bebae418ed138d6f8a5' 'llama-server.exe' 'llama\b13550-cuda'
                $null = Install-RipletEngine "$base/cudart-llama-bin-win-cuda-12.4-x64.zip" '8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6' 'cudart64_12.dll' 'llama\b13550-cuda'
                $devices = (& $text --list-devices | Out-String)
                if ($LASTEXITCODE -ne 0 -or $devices -notmatch ('(CUDA[0-9]+):\s+' + [regex]::Escape($device.description))) { throw 'No compatible CUDA device.' }
                $manifest.text_device = $Matches[1]
                $manifest.backend = 'vulkan-cuda'
            } catch { Write-Warning "CUDA unavailable. Using CPU for text. $_" }
        }
    }
    if (!$manifest.text_device) {
        $text = Install-RipletEngine "$base/llama-b13550-bin-win-cpu-x64.zip" 'fe0184fee1711ef5035bc44c5f2d84eb6dbdc9f895d71e5372e10749d66c70ff' 'llama-server.exe' 'llama\b13550-cpu'
    }
    & $text --version | Out-Null
    if ($LASTEXITCODE -ne 0) { throw 'Text engine failed its self-test.' }
    $manifest.text = $text
    return $manifest
}

if ($Backend -eq 'auto' -and (Test-Path -LiteralPath (Join-Path $env:SystemRoot 'System32\vulkan-1.dll'))) {
    try { $installed = Install-RipletPair 'vulkan' }
    catch { Write-Warning "GPU setup unavailable. Trying CPU. $_" }
}
if (!$installed) { $installed = Install-RipletPair 'cpu' }
$path = Join-Path $root 'runtimes.json'
$temp = Join-Path $root ([guid]::NewGuid().ToString() + '.tmp')
[IO.File]::WriteAllText($temp, ($installed | ConvertTo-Json), (New-Object Text.UTF8Encoding($false)))
if ([IO.File]::Exists($path)) { [IO.File]::Replace($temp,$path,($path + '.bak')) }
else { [IO.File]::Move($temp,$path) }
Write-Output ("Verified local engines installed. Backend: " + $installed.backend)
