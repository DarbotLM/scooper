#Requires -Version 5.1
param(
    [ValidateSet('Build', 'Test', 'Package', 'Launch')]
    [string] $Action = 'Launch',
    [Parameter(ValueFromRemainingArguments)]
    [string[]] $ToolArguments
)

$ErrorActionPreference = 'Stop'
Push-Location (Join-Path $PSScriptRoot '..')
try {
    switch ($Action) {
        'Test' { cargo test --locked --workspace }
        'Build' { cargo build --release --locked --bin scooper }
        'Launch' {
            if (-not $ToolArguments) { $ToolArguments = @('--help') }
            cargo run --locked --release --bin scooper -- @ToolArguments
        }
        'Package' {
            $hostLine = rustc -vV | Select-String '^host: (.+)$'
            if (-not $hostLine) { throw 'Could not determine the Rust host target.' }
            $target = $hostLine.Matches[0].Groups[1].Value
            $metadata = cargo metadata --format-version 1 --no-deps --locked | ConvertFrom-Json
            if ($LASTEXITCODE) { exit $LASTEXITCODE }
            cargo build --release --locked --bin scooper --target $target
            if ($LASTEXITCODE) { exit $LASTEXITCODE }
            $binary = Join-Path $metadata.target_directory "$target/release/scooper.exe"
            & (Join-Path $PSScriptRoot 'package-release.ps1') -BinaryPath $binary -Target $target -OutputDirectory (Join-Path $metadata.target_directory 'dist')
        }
    }
    exit $LASTEXITCODE
} finally {
    Pop-Location
}
