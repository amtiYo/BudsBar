# Writes the winget manifests of a published release into dist\winget. Send that folder to microsoft/winget-pkgs.
#   ./store/winget.ps1 -Version 0.4.0
param([Parameter(Mandatory)][string]$Version)
$ErrorActionPreference = 'Stop'
Set-Location "$PSScriptRoot\.."
$id = 'megatocha.BudsBar'
$repository = 'https://github.com/megatocha/BudsBar'
$release = Invoke-RestMethod "https://api.github.com/repos/megatocha/BudsBar/releases/tags/v$Version"
$exe = $release.assets | Where-Object name -eq 'BudsBar.exe'
$folder = "dist\winget\manifests\m\megatocha\BudsBar\$Version"
[void](New-Item -ItemType Directory -Force $folder)

function Save-Manifest($name, $type, $text) {
    $schema = "# yaml-language-server: `$schema=https://aka.ms/winget-manifest.$type.1.28.0.schema.json"
    $body = "$schema`n`nPackageIdentifier: $id`nPackageVersion: $Version`n$text`nManifestType: $type`nManifestVersion: 1.28.0`n"
    [IO.File]::WriteAllText("$PWD\$folder\$name.yaml", $body.Replace("`r", ''))
}

Save-Manifest $id 'version' 'DefaultLocale: en-US'
Save-Manifest "$id.installer" 'installer' @"
InstallerType: portable
MinimumOSVersion: 10.0.22000.0
Commands:
- budsbar
ReleaseDate: $(([datetime]$release.published_at).ToString('yyyy-MM-dd'))
Installers:
- Architecture: x64
  InstallerUrl: $($exe.browser_download_url)
  InstallerSha256: $($exe.digest.Replace('sha256:', '').ToUpper())
"@
Save-Manifest "$id.locale.en-US" 'defaultLocale' @"
PackageLocale: en-US
Publisher: megatocha
PublisherUrl: https://github.com/megatocha
PublisherSupportUrl: $repository/issues
PrivacyUrl: $repository/blob/main/PRIVACY.md
PackageName: BudsBar
PackageUrl: $repository
License: MIT
LicenseUrl: $repository/blob/main/LICENSE
ShortDescription: Headphone battery on the Windows 11 taskbar
Description: Shows the charge of Galaxy Buds, AirPods and other Bluetooth headphones on the taskbar, the time left and how many games it is enough for.
Tags:
- airpods
- battery
- bluetooth
- galaxy-buds
- headphones
- taskbar
ReleaseNotesUrl: $($release.html_url)
"@
Get-ChildItem $folder
