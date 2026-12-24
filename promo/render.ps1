# Builds the promo sheets: takes pictures from the program and captures the pages in Edge.
#   ./promo/render.ps1              all sheets
#   ./promo/render.ps1 -Langs en    only these languages
param([string[]]$Langs = @('en', 'ru', 'uk'))
$ErrorActionPreference = 'Stop'
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$profiles = Join-Path ([IO.Path]::GetTempPath()) "budsbar-promo-$PID"

function Save-Page($page, $width, $height, $scale, $file) {
    $url = ([Uri]"$PSScriptRoot\$($page.Split('?')[0])").AbsoluteUri + $page.Substring($page.IndexOf('.html') + 5)
    Start-Process $edge -PassThru -ArgumentList '--headless', '--hide-scrollbars', "--force-device-scale-factor=$scale",
        "--window-size=$width,$height", "--user-data-dir=`"$profiles\$([guid]::NewGuid())`"", "--screenshot=`"$file`"", "`"$url`""
}

Push-Location $PSScriptRoot
try {
    foreach ($lang in $Langs) {
        cargo run --quiet --example promo -- "img/$lang" $lang
        if ($LASTEXITCODE) { throw 'No pictures were taken' }
        [void](New-Item -ItemType Directory -Force $lang)
        1..5 | ForEach-Object { Save-Page "sheets.html?sheet=$_&lang=$lang" 1920 1080 2 "$PSScriptRoot\$lang\$_.png" } | Wait-Process
    }
    # What a link to the repository looks like in messengers: Settings, Social preview.
    if ('en' -in $Langs) { Save-Page 'sheets.html?sheet=1&lang=en' 1920 960 0.6667 "$PSScriptRoot\..\docs\images\social.png" | Wait-Process }
    if ('ru' -in $Langs) { Save-Page 'sheet.html' 1600 2276 2 "$PSScriptRoot\BudsBar.png" | Wait-Process }
}
finally {
    Pop-Location
    Remove-Item $profiles -Recurse -Force -ErrorAction SilentlyContinue
}
