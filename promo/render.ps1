# Builds the promo sheet: takes pictures from the program and captures sheet.html in Edge.
$ErrorActionPreference = 'Stop'
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$shots = Join-Path ([IO.Path]::GetTempPath()) "budsbar-promo-$PID"
[void](New-Item -ItemType Directory $shots, "$shots\edge")
Add-Type -AssemblyName System.Drawing
Push-Location "$PSScriptRoot\.."
try {
    cargo run --release --quiet --example promo -- $shots
    if ($LASTEXITCODE) { throw 'No pictures were taken' }
    Get-ChildItem "$shots\*.bmp" | ForEach-Object {
        $image = [Drawing.Image]::FromFile($_.FullName)
        $image.Save("$PSScriptRoot\img\$($_.BaseName).png", [Drawing.Imaging.ImageFormat]::Png)
        $image.Dispose()
    }
    $page = ([Uri]"$PSScriptRoot\sheet.html").AbsoluteUri
    $height = 2276
    Start-Process $edge -Wait -ArgumentList '--headless', '--hide-scrollbars', '--force-device-scale-factor=2',
        "--window-size=1600,$height", "--user-data-dir=`"$shots\edge`"", "--screenshot=`"$PSScriptRoot\BudsBar.png`"", $page
}
finally {
    Pop-Location
    Remove-Item $shots -Recurse -Force -ErrorAction SilentlyContinue
}
