# Собирает dist\BudsBar.exe. Нужен только rustup: Visual Studio и Windows SDK не требуются,
# нужный тулчейн rustup скачает сам по rust-toolchain.toml.
$ErrorActionPreference = 'Stop'
Set-Location $PSScriptRoot
cargo test --lib
if ($LASTEXITCODE) { throw 'Тесты не прошли' }
# В exe попадают пути к исходникам библиотек, а в них имя пользователя Windows. Заменяем его на ~.
$hide = "target.x86_64-pc-windows-gnullvm.rustflags=['--remap-path-prefix=$env:USERPROFILE=~']"
cargo build --release --config $hide
if ($LASTEXITCODE) { throw 'Сборка не прошла' }
$target = if ($env:CARGO_TARGET_DIR) { $env:CARGO_TARGET_DIR } else { 'target' }
$exe = "$target\x86_64-pc-windows-gnullvm\release\BudsBar.exe"
if ([Text.Encoding]::ASCII.GetString([IO.File]::ReadAllBytes($exe)).Contains($env:USERPROFILE)) {
    throw "В exe остался путь $env:USERPROFILE"
}
New-Item -ItemType Directory -Force dist | Out-Null
Copy-Item $exe dist\ -Force
Get-Item dist\BudsBar.exe
