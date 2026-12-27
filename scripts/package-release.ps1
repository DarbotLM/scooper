#Requires -Version 5.1
[CmdletBinding()]
param(
    [Parameter(Mandatory)][string] $BinaryPath,
    [Parameter(Mandatory)][ValidateSet('x86_64-pc-windows-msvc', 'aarch64-pc-windows-msvc', 'i686-pc-windows-msvc')][string] $Target,
    [Parameter(Mandatory)][string] $OutputDirectory,
    [string] $CacheDirectory = (Join-Path ([IO.Path]::GetTempPath()) 'scooper-release-cache')
)

$ErrorActionPreference = 'Stop'
$bunVersion = '1.4.5'
$stage = Join-Path ([IO.Path]::GetTempPath()) ('scooper-release-' + [guid]::NewGuid())
New-Item -ItemType Directory -Path $stage | Out-Null

function Get-VerifiedFile($Uri, $Destination, $Sha256) {
    if ((Test-Path -LiteralPath $Destination) -and (Get-FileHash $Destination).Hash -eq $Sha256) { return }
    $download = "$Destination.$([guid]::NewGuid()).download"
    try {
        Invoke-WebRequest -UseBasicParsing -Uri $Uri -OutFile $download
        if ((Get-FileHash -LiteralPath $download).Hash -ne $Sha256) { throw "SHA-256 mismatch for $Uri" }
        Copy-Item -LiteralPath $download -Destination $Destination -Force
    } finally {
        if (Test-Path -LiteralPath $download) { Remove-Item -LiteralPath $download }
    }
}

try {
    Copy-Item -LiteralPath $BinaryPath -Destination (Join-Path $stage 'scooper.exe')
    Copy-Item -LiteralPath (Join-Path $PSScriptRoot '..\LICENSE') -Destination $stage
    if ($Target -ne 'i686-pc-windows-msvc') {
        $asset, $digest = if ($Target -eq 'aarch64-pc-windows-msvc') {
            'bun-windows-aarch64', '41f57d49c3c6811888d9633c569e40b4eb1f7e92b5e5336e3abd3af03187d77a'
        } else {
            'bun-windows-x64-baseline', '3c081c73865e7a3453a9d514cc2ba3d699880621bcf67bb17241ff5194cb1d4b'
        }
        New-Item -ItemType Directory -Force -Path $CacheDirectory | Out-Null
        $zip = Join-Path $CacheDirectory "$asset.zip"
        Get-VerifiedFile "https://github.com/oven-sh/bun/releases/download/bun-v$bunVersion/$asset.zip" $zip $digest
        $expanded = Join-Path $stage 'upstream'
        Expand-Archive -LiteralPath $zip -DestinationPath $expanded
        $executables = @(Get-ChildItem -LiteralPath $expanded -Recurse -File -Filter 'bun.exe')
        if ($executables.Count -ne 1) { throw "Unexpected Bun archive layout: $asset" }
        $runtime = Join-Path $stage 'runtime'
        New-Item -ItemType Directory -Path $runtime | Out-Null
        Get-ChildItem -LiteralPath $executables[0].Directory.FullName -Force | Copy-Item -Destination $runtime -Recurse
        Get-VerifiedFile "https://raw.githubusercontent.com/oven-sh/bun/bun-v$bunVersion/LICENSE.md" (Join-Path $runtime 'LICENSE.md') '362fe32c954ec829240bd7429c53d705eef08c6bfa45ffc2d02005f857cba4dd'
    }
    New-Item -ItemType Directory -Path $OutputDirectory -Force | Out-Null
    $package = Join-Path $OutputDirectory "scooper-$Target.zip"
    $items = @(Get-ChildItem -LiteralPath $stage | Where-Object Name -ne 'upstream' | ForEach-Object FullName)
    Compress-Archive -LiteralPath $items -DestinationPath $package -Force
    $hash = (Get-FileHash -LiteralPath $package).Hash.ToLowerInvariant()
    Set-Content -LiteralPath "$package.sha256" -Value $hash -Encoding ascii
    Get-Item -LiteralPath $package
} finally {
    $resolved = (Resolve-Path -LiteralPath $stage).ProviderPath
    if ([IO.Path]::GetDirectoryName($resolved).TrimEnd('\') -eq [IO.Path]::GetTempPath().TrimEnd('\') -and [IO.Path]::GetFileName($resolved) -match '^scooper-release-[0-9a-f-]{36}$') {
        Remove-Item -LiteralPath $resolved -Recurse -Force
    }
}
