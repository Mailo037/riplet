$ErrorActionPreference='Stop'
git fetch -q --depth 1 origin main
$old = (git show FETCH_HEAD:scripts/setup-runtimes.ps1) -join "`n"
$new = [IO.File]::ReadAllText("$pwd\scripts\setup-runtimes.ps1")
$env:LOCALAPPDATA = "$env:RUNNER_TEMP\old"
$cut = $old.IndexOf('function Install-RipletPair')
. ([scriptblock]::Create($old.Substring(0,$cut)))
$t=[Diagnostics.Stopwatch]::StartNew()
$n='https://github.com/NVIDIA/NeMo-Speech.cpp/releases/download/v0.3.1/nemo-speech-0.3.1-windows-x86_64-vulkan.zip'
$b='https://github.com/ggml-org/llama.cpp/releases/download/b13550'
$null=Install-RipletEngine $n '3427c6c73003fbb68faa6ff1c0a71adabf22a1814688da6bde05ed8a144a91ea' 'nemo-speech.exe' 'nemo\v'
$null=Install-RipletEngine "$b/llama-b13550-bin-win-cuda-12.4-x64.zip" 'b3feacb4abdaa00d908875267ec1029fb546c7d6d70a4bebae418ed138d6f8a5' 'llama-server.exe' 'llama\c'
$null=Install-RipletEngine "$b/cudart-llama-bin-win-cuda-12.4-x64.zip" '8c79a9b226de4b3cacfd1f83d24f962d0773be79f1e7b75c6af4ded7e32ae1d6' 'cudart64_12.dll' 'llama\c'
Write-Output "BENCH old GPU engines: $($t.Elapsed.TotalSeconds) s"
$env:LOCALAPPDATA = "$env:RUNNER_TEMP\new"
$cut = $new.IndexOf('# Earlier versions installed a CUDA')
. ([scriptblock]::Create($new.Substring(0,$cut)))
$t.Restart(); $e=@(Install-RipletEngines $packages.vulkan); Write-Output "BENCH new GPU engines: $($t.Elapsed.TotalSeconds) s, count $($e.Count)"
$t.Restart(); $null=Install-RipletEngines $packages.vulkan; Write-Output "BENCH new again: $($t.Elapsed.TotalSeconds) s"
& $e[1] --version; Write-Output "BENCH text exit $LASTEXITCODE"
& $e[1] --list-devices; & $e[0] --json doctor
Write-Output "BENCH doctor exit $LASTEXITCODE"
Write-Output "BENCH vulkan-1: $(Test-Path "$env:SystemRoot\System32\vulkan-1.dll")"
