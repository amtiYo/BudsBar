# Builds dist\BudsBar.exe. All it needs is rustup: no Visual Studio, no Windows SDK,
# rustup downloads the right toolchain by itself, see rust-toolchain.toml.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo test --lib
if ($LASTEXITCODE) { throw 'Tests failed' }
# The exe would contain paths to library sources, and those contain the Windows user name. Replace it with ~.
$hide = "target.x86_64-pc-windows-gnullvm.rustflags=['--remap-path-prefix=$env:USERPROFILE=~']"
# Only these builds update themselves: a build of your own must not turn into somebody else's.
$env:BUDSBAR_OFFICIAL = '1'
cargo build --release --config $hide
if ($LASTEXITCODE) { throw 'Build failed' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
$exe = "$target\x86_64-pc-windows-gnullvm\release\BudsBar.exe"
if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)).Contains($env:USERPROFILE)) {
    throw "The exe still contains the path $env:USERPROFILE"
}
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item $exe dist\ -Force
Get-Item dist\BudsBar.exe
