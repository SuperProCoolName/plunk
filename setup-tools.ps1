param([string]$Destination = (Join-Path $PSScriptRoot 'tools'))
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
Add-Type -AssemblyName System.IO.Compression.FileSystem

$tools = [IO.Directory]::CreateDirectory($Destination).FullName
$installed = Join-Path $tools 'pack-0.1.0'
if ([IO.File]::Exists((Join-Path $installed 'complete'))) {
    Write-Host 'Tools ready. Open plunk.exe.'
    return
}
$stage = [IO.Directory]::CreateDirectory((Join-Path $tools ([Guid]::NewGuid().ToString()))).FullName
$pack = [IO.Directory]::CreateDirectory((Join-Path $stage 'pack')).FullName
function Receive-Package($url, $hash) {
    $filename = [IO.Path]::GetFileName($url)
    $download = Join-Path $stage $filename
    Write-Host "Downloading $filename..."
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $download
    if ((Get-FileHash -LiteralPath $download -Algorithm SHA256).Hash -ne $hash) {
        throw "Checksum mismatch for $filename. Please retry setup."
    }
    return $download
}
function Copy-Executables($zip, $names) {
    $archive = [IO.Compression.ZipFile]::OpenRead($zip)
    try {
        foreach ($name in $names) {
            $entries = @($archive.Entries | Where-Object { $_.Name -eq $name })
            if ($entries.Count -ne 1) { throw "Cannot find a unique $name in $zip." }
            [IO.Compression.ZipFileExtensions]::ExtractToFile($entries[0], (Join-Path $pack $name))
        }
    } finally { $archive.Dispose() }
}

try {
    $yt = Receive-Package 'https://github.com/yt-dlp/yt-dlp/releases/download/2026.12.06/yt-dlp_win.zip' 'f5b1b60670e58b85079603c2c86e4a55ca71f50247061322ed7eec193dd65ea5'
    [IO.Compression.ZipFile]::ExtractToDirectory($yt, $pack)
    $ff = Receive-Package 'https://github.com/GyanD/codexffmpeg/releases/download/9.1/ffmpeg-9.1-essentials_build.zip' 'b9bbbb3acece000cbeec994f856649354e52c773807841e78908374b24d658fd'
    Copy-Executables $ff @('ffmpeg.exe', 'ffprobe.exe')
    $deno = Receive-Package 'https://github.com/denoland/deno/releases/download/v2.9.8/deno-x86_64-pc-windows-msvc.zip' 'cba84b26e0df5ae7f74fc66b86a95b866872a86292ebd84fa1e959927edd93bf'
    Copy-Executables $deno @('deno.exe')
    [IO.File]::WriteAllText((Join-Path $pack 'complete'), '0.1.0')
    try { [IO.Directory]::Move($pack, $installed) }
    catch {
        if (-not [IO.File]::Exists((Join-Path $installed 'complete'))) { throw }
    }
    Write-Host 'Tools ready. Open plunk.exe.'
} finally {
    [IO.Directory]::Delete($stage, $true)
}
