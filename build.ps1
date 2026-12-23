# Собирает dist\BudsBar.exe. Нужен только rustup: Visual Studio и Windows SDK не требуются,
# нужный тулчейн rustup скачает сам по rust-toolchain.toml.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo test --lib
if ($LASTEXITCODE) { throw 'Тесты не прошли' }
cargo build --release
if ($LASTEXITCODE) { throw 'Сборка не прошла' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item "$target\x86_64-pc-windows-gnullvm\release\BudsBar.exe" dist\ -Force
Get-Item dist\BudsBar.exe
