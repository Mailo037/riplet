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
$nemo = 'https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-windows-x86_64'
$llama = 'https://github.com/ggml-org/llama.cpp/releases/download/b13550/llama-b13550-bin-win'
$packages = @{
    vulkan = @(
        @{ url="$nemo-vulkan.zip"; hash='3427c6c73003fbb68faa6ff1c0a71adabf22a1814688da6bde05ed8a144a91ea'; binary='nemo-speech.exe'; folder='nemo\0.3.1-vulkan' },
        @{ url="$llama-vulkan-x64.zip"; hash='7f46ea36f0b6b655b12411c56263c9e06016f33a6bc0d335f3bcf5d4dd74aad2'; binary='llama-server.exe'; folder='llama\b13550-vulkan' }
    )
    cpu = @(
        @{ url="$nemo-cpu.zip"; hash='18b422adc6866fcc0778c6505a5ea0bd5d4e10e4916cde6b8687b63ac25ae3c8'; binary='nemo-speech.exe'; folder='nemo\0.3.1-cpu' },
        @{ url="$llama-cpu-x64.zip"; hash='fe0184fee1711ef5035bc44c5f2d84eb6dbdc9f895d71e5372e10749d66c70ff'; binary='llama-server.exe'; folder='llama\b13550-cpu' }
    )
}

function Find-RipletBinary($package) {
    $dir = Join-Path $root $package.folder
    if (!(Test-Path -LiteralPath $dir)) { return $null }
    $exe = Get-ChildItem -LiteralPath $dir -Filter $package.binary -Recurse -File | Select-Object -First 1
    if ($exe) { return $exe.FullName }
}

function Expand-RipletEngine([string]$archive, $package) {
    $dir = Join-Path $root $package.folder
    $base = [IO.Path]::GetFullPath($dir) + '\'
    $zip = [IO.Compression.ZipFile]::OpenRead($archive)
    try {
        $total = 0L
        foreach ($entry in $zip.Entries) {
            $total += $entry.Length
            $path = [IO.Path]::GetFullPath((Join-Path $dir $entry.FullName))
            if ($total -gt 1GB -or !$path.StartsWith($base,[StringComparison]::OrdinalIgnoreCase)) { throw 'Invalid engine archive.' }
            # Riplet starts one program. Unpacking and scanning the other tools only costs time.
            if (!$entry.Name -or ($entry.Name -like '*.exe' -and $entry.Name -ne $package.binary)) { continue }
            [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($path)) | Out-Null
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entry,$path,$true)
        }
    } finally { $zip.Dispose() }
}

# Returns the program paths in the order of the packages.
function Install-RipletEngines([object[]]$wanted) {
    [Net.ServicePointManager]::DefaultConnectionLimit = 8
    $downloads = @()
    try {
        foreach ($package in $wanted) {
            # The marker is written last, so a stopped setup is never mistaken for a finished one.
            $marker = Join-Path $root "$($package.folder)\installed.txt"
            if ((Test-Path -LiteralPath $marker) -and [IO.File]::ReadAllText($marker) -eq $package.hash -and (Find-RipletBinary $package)) { continue }
            $archive = Join-Path $root ($package.hash + '.zip')
            $download = @{ package=$package; archive=$archive; marker=$marker }
            # Earlier versions kept their archives. Use one that is still intact.
            if (!(Test-Path -LiteralPath $archive) -or (Get-FileHash -LiteralPath $archive -Algorithm SHA256).Hash -ne $package.hash) {
                $download.part = $archive + '.part'
                $download.client = New-Object Net.WebClient
                $download.task = $download.client.DownloadFileTaskAsync($package.url, $download.part)
            }
            $downloads += $download
        }
        $deadline = [DateTime]::UtcNow.AddMinutes(30)
        foreach ($download in $downloads) {
            if ($download.task) {
                $left = [int][Math]::Max(0, ($deadline - [DateTime]::UtcNow).TotalMilliseconds)
                if (!$download.task.Wait($left)) { throw 'Engine download took too long.' }
                if ((Get-FileHash -LiteralPath $download.part -Algorithm SHA256).Hash -ne $download.package.hash) { throw 'Engine download failed verification.' }
                Move-Item -LiteralPath $download.part -Destination $download.archive -Force
            }
            Expand-RipletEngine $download.archive $download.package
            if (!(Find-RipletBinary $download.package)) { throw "Missing $($download.package.binary)" }
            [IO.File]::WriteAllText($download.marker, $download.package.hash)
            Remove-Item -LiteralPath $download.archive -Force
        }
    } finally {
        foreach ($download in $downloads) {
            if ($download.client) {
                if (!$download.task.IsCompleted) { $download.client.CancelAsync() }
                $download.client.Dispose()
            }
        }
    }
    foreach ($package in $wanted) { Find-RipletBinary $package }
}

# Earlier versions installed a CUDA text engine. Keep using it instead of downloading another one.
function Get-RipletCudaEngine {
    try {
        $previous = [IO.File]::ReadAllText((Join-Path $root 'runtimes.json')) | ConvertFrom-Json
        if ($previous.text_device -match '^CUDA[0-9]+$' -and $previous.text -like (Join-Path $root 'llama\b13550-cuda\*') -and (Test-Path -LiteralPath $previous.text)) { return $previous.text }
    } catch { }
}

function Get-RipletTextDevice([string]$text, [string]$api, [string]$gpu) {
    $devices = (& $text --list-devices | Out-String)
    if ($LASTEXITCODE -ne 0 -or $devices -notmatch ('(' + $api + '[0-9]+):\s+' + [regex]::Escape($gpu))) { throw "No compatible $api device." }
    return $Matches[1]
}

function Install-RipletPair([string]$mode) {
    $gpu = $mode -eq 'vulkan'
    $cuda = if ($gpu) { Get-RipletCudaEngine }
    $wanted = $packages[$mode]
    if ($cuda) { $wanted = @($wanted[0]) }
    $engines = @(Install-RipletEngines $wanted)
    $speech = $engines[0]
    $diagnostic = & $speech --json doctor | ConvertFrom-Json
    if ($LASTEXITCODE -ne 0 -or !$diagnostic.features.realtime_websocket) { throw 'Speech engine failed its self-test.' }
    $manifest = @{speech=$speech; backend=$mode}
    if ($gpu) {
        $device = $diagnostic.devices | Where-Object { $_.type -eq 'gpu' -and $_.name -match '^Vulkan[0-9]+$' -and $_.memory_total -ge 4GB } | Sort-Object memory_total -Descending | Select-Object -First 1
        if (!$device -or !$diagnostic.driver_runtime_compatible) { throw 'No compatible dedicated Vulkan GPU.' }
        $manifest.speech_device = 'vulkan:' + $device.name.Substring(6)
        $manifest.gpu = $device.description
        if ($cuda) {
            try {
                $manifest.text_device = Get-RipletTextDevice $cuda 'CUDA' $device.description
                $manifest.text = $cuda
                $manifest.backend = 'vulkan-cuda'
            } catch { Write-Warning "CUDA unavailable. Trying Vulkan for text. $_" }
        }
        if (!$manifest.text) {
            try {
                $text = @(Install-RipletEngines @($packages.vulkan[1]))[0]
                $manifest.text_device = Get-RipletTextDevice $text 'Vulkan' $device.description
                $manifest.text = $text
            } catch { Write-Warning "GPU text cleanup unavailable. Using CPU for text. $_" }
        }
        if (!$manifest.text) { $manifest.text = @(Install-RipletEngines @($packages.cpu[1]))[0] }
    } else { $manifest.text = $engines[1] }
    if (!$manifest.text_device) {
        & $manifest.text --version | Out-Null
        if ($LASTEXITCODE -ne 0) { throw 'Text engine failed its self-test.' }
    }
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
