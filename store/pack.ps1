# Packs dist\BudsBar.exe for the Microsoft Store into dist\BudsBar.msix.
# Needs makeappx and makepri from the Windows SDK. GitHub has them, so the release workflow runs this script.
# The identity is in Partner Center, "Product identity". The Store signs the package itself.
param(
    [string]$Name = 'megatocha.BudsBar',
    [string]$Publisher = 'CN=megatocha',
    [string]$PublisherName = 'megatocha'
)
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
$kit = Get-ChildItem "${env:ProgramFiles(x86)}\Windows Kits\10\bin\*\x64\makeappx.exe" |
    Sort-Object { [version]$_.Directory.Parent.Name } | Select-Object -Last 1 -ExpandProperty DirectoryName
if (!$kit) { throw 'There is no makeappx: install the Windows SDK' }

# The Store doesn't take a version that starts with a zero: 0.4.0 becomes 1.4.0.0, and 1.0.0 will become 2.0.0.0.
$version = [version]([regex]::Match((Get-Content Cargo.toml -Raw), '(?m)^version = "(.+?)"').Groups[1].Value)
$folder = 'dist\msix'
Remove-Item $folder -Recurse -Force -ErrorAction SilentlyContinue
[void](New-Item -ItemType Directory "$folder\Assets")
Copy-Item dist\BudsBar.exe $folder
Copy-Item assets\store\* "$folder\Assets" -Exclude listing-*

$manifest = New-Object Xml.XmlDocument
$manifest.PreserveWhitespace = $true
$manifest.Load("$PWD\store\AppxManifest.xml")
$identity = $manifest.Package.Identity
$identity.Name, $identity.Publisher = $Name, $Publisher
$identity.Version = "$($version.Major + 1).$($version.Minor).$($version.Build).0"
$manifest.Package.Properties.PublisherDisplayName = $PublisherName
$manifest.Save("$PWD\$folder\AppxManifest.xml")

& "$kit\makepri.exe" createconfig /cf dist\priconfig.xml /dq en-US /o
if ($LASTEXITCODE) { throw 'makepri createconfig failed' }
& "$kit\makepri.exe" new /pr $folder /cf dist\priconfig.xml /of "$folder\resources.pri" /mn "$folder\AppxManifest.xml" /o
if ($LASTEXITCODE) { throw 'makepri failed' }
& "$kit\makeappx.exe" pack /d $folder /p dist\BudsBar.msix /o
if ($LASTEXITCODE) { throw 'makeappx failed' }
Get-Item dist\BudsBar.msix
