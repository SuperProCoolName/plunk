param(
    [Parameter(Mandatory = $true)][string]$ToolsDirectory,
    [Parameter(Mandatory = $true)][string]$Current
)
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
[Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12

function Read-Version([string]$Executable) {
    $result = & $Executable --ignore-config --version
    if ($LASTEXITCODE -eq 0) { return ([string]($result | Select-Object -Last 1)).Trim() }
    return ''
}

$releaseUrl = 'https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest'
$versionPattern = '^[0-9]{4}\.[0-9]{2}\.[0-9]{2}(\.[0-9]+)?$'
try {
    $headers = @{ Accept = 'application/vnd.github+json' }
    $release = Invoke-RestMethod -Uri $releaseUrl -Headers $headers -TimeoutSec 15
    $tag = [string]$release.tag_name
    if ($tag -notmatch $versionPattern) { throw 'The latest release has an unexpected version.' }
    $installed = Join-Path $ToolsDirectory "yt-dlp-$tag"
    try { $running = Read-Version $Current } catch { $running = '' }
    if ($running -match $versionPattern -and [version]$running -ge [version]$tag) {
        Write-Output "PLUNK_UPDATE yt-dlp $running is up to date."
        exit 0
    }
    $assets = @($release.assets | Where-Object { $_.name -ceq 'yt-dlp_win.zip' })
    if ($assets.Count -ne 1 -or $assets[0].digest -notmatch '^sha256:[0-9a-f]{64}$') {
        throw 'GitHub did not provide a SHA-256 checksum for the Windows package.'
    }
    $expectedHash = $assets[0].digest.Substring(7)
    $url = "https://github.com/yt-dlp/yt-dlp/releases/download/$tag/yt-dlp_win.zip"
    $zip = Join-Path $PSScriptRoot 'yt-dlp.zip'
    Invoke-WebRequest -UseBasicParsing -Uri $url -OutFile $zip -TimeoutSec 90
    if ((Get-FileHash -LiteralPath $zip -Algorithm SHA256).Hash -ne $expectedHash) {
        throw 'The download failed its checksum. Try the update again.'
    }
    Add-Type -AssemblyName System.IO.Compression.FileSystem
    $pack = Join-Path $PSScriptRoot 'extracted'
    [IO.Compression.ZipFile]::ExtractToDirectory($zip, $pack)
    $binary = Join-Path $pack 'yt-dlp.exe'
    if ((Read-Version $binary) -cne $tag) { throw 'The new yt-dlp could not start.' }
    [IO.File]::WriteAllText((Join-Path $pack 'complete'), $tag)
    if ([IO.Directory]::Exists($installed)) {
        # A previous installation of this version failed to start. Keep its
        # files until the staged replacement is ready and can be activated.
        $backup = Join-Path $PSScriptRoot 'previous'
        [IO.Directory]::Move($installed, $backup)
        try {
            [IO.Directory]::Move($pack, $installed)
        } catch {
            [IO.Directory]::Move($backup, $installed)
            throw
        }
    } else {
        [IO.Directory]::Move($pack, $installed)
    }
    Write-Output "PLUNK_UPDATE Updated yt-dlp to $tag."
} catch {
    [Console]::Error.WriteLine($_.Exception.Message)
    exit 1
}
