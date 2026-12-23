# Installs TomasekLibreAIFrames on Windows for the current user, no administrator rights needed:
#   irm https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/windows.ps1 | iex
# The newest pre-release instead of the newest stable release:
#   & ([scriptblock]::Create((irm https://raw.githubusercontent.com/TomasekValla/TomasekLibreAIFrames/main/install/windows.ps1))) -Pre
# (or set $env:TLAF_PRERELEASE = "1" before the irm | iex line). The download is checked with SHA-256.
param([switch]$Pre)
$ErrorActionPreference = "Stop"
$repo = "TomasekValla/TomasekLibreAIFrames"
$app = "TomasekLibreAIFrames"
$name = "$app-windows-x64.zip"

# -- terminal look --
# In a terminal: the logo, a gradient progress bar with speed and time left, ticked steps. Anywhere else (redirected
# output, logs, NO_COLOR): plain lines. The special characters are written as numbers, so the file's encoding never matters.
$tlFancy = $false
try { $tlFancy = -not [Console]::IsOutputRedirected -and -not $env:NO_COLOR -and $Host.UI.SupportsVirtualTerminal -and $Host.UI.RawUI.WindowSize.Width -gt 0 } catch { }
$tlEsc = [string][char]27
$tlOff = "$tlEsc[0m"
$tlDash = [string][char]0x2013
$tlDot = [string][char]0xB7
$tlTick = [string][char]$(if ($env:WT_SESSION) { 0x2713 } else { 0x221A }) # the classic console font has no tick
function Get-TlColor([int]$r, [int]$g, [int]$b) { "$tlEsc[38;2;$r;$g;${b}m" }
# blue, purple, amber: the colours of the app
function Get-TlGradient([double]$t) {
    if ($t -lt 0.5) { $u = $t * 2; return Get-TlColor (56 + 124 * $u) (182 - 74 * $u) (245 + 10 * $u) }
    $u = $t * 2 - 1
    Get-TlColor (180 + 75 * $u) (108 + 76 * $u) (255 - 178 * $u)
}
$tlOk = Get-TlColor 125 240 180
$tlDim = Get-TlColor 176 165 194
$tlText = Get-TlColor 244 240 250
$tlLink = Get-TlColor 180 108 255
function Format-TlSize([double]$b) {
    $inv = [Globalization.CultureInfo]::InvariantCulture
    if ($b -lt 1KB) { return "$b B" }
    if ($b -lt 1MB) { return [string]::Format($inv, "{0:0.00} KB", $b / 1KB) }
    return [string]::Format($inv, "{0:0.00} MB", $b / 1MB)
}
function Format-TlTime([double]$s) { if ($s -lt 59.5) { "{0:0}s" -f $s } else { "{0}m {1}s" -f [Math]::Floor($s / 60), [Math]::Floor($s % 60) } }

# The name as big as the window allows (in two or three lines, in one small line, or as plain text), then what is going on
function Show-TlHeader([string]$what) {
    if (-not $tlFancy) { return }
    $tl = @(
        "########b                                           ##b     ##b     ##b##b                     ",
        "c==##a==d #####b #########b ######b  ######b #####b ##|  ##b##|     c=d##|     ######b  #####b ",
        "   ##|   ##a==##b##a=##a=##bc====##b##a====d##a==##b##| ##ad##|     ##b######b ##a==##b##a==##b",
        "   ##|   ##|  ##|##| ##| ##| ######|c#####b #######|#####ad ##|     ##|##a==##b##|  c=d#######|",
        "   ##|   ##|  ##|##| ##| ##|##a==##| c===##b##a====d##a=##b ##|     ##|##|  ##|##|     ##a====d",
        "   ##|   c#####ad##| ##| ##|c######|######adc######b##| c##b#######b##|######ad##|     c######b",
        "   c=d    c====d c=d c=d c=d c=====dc=====d  c=====dc=d  c=dc======dc=dc=====d c=d      c=====d"
    )
    $af = @(
        " #####b ##b#######b                                           ",
        "##a==##b##|##a====d######b ######b #########b  #####b  ######b",
        "##|  ##|##|#####b  ##a==##bc====##b##a=##a=##b##a==##b##a====d",
        "#######|##|##a==d  ##|  c=d ######|##| ##| ##|#######|c#####b ",
        "##a==##|##|##|     ##|     ##a==##|##| ##| ##|##a====d c===##b",
        "##|  ##|##|##|     ##|     c######|##| ##| ##|c######b######ad",
        "c=d  c=dc=dc=d     c=d      c=====dc=d c=d c=d c=====dc=====d "
    )
    $t = @(
        "########b                                           ##b     ",
        "c==##a==d #####b #########b ######b  ######b #####b ##|  ##b",
        "   ##|   ##a==##b##a=##a=##bc====##b##a====d##a==##b##| ##ad",
        "   ##|   ##|  ##|##| ##| ##| ######|c#####b #######|#####ad ",
        "   ##|   ##|  ##|##| ##| ##|##a==##| c===##b##a====d##a=##b ",
        "   ##|   c#####ad##| ##| ##|c######|######adc######b##| c##b",
        "   c=d    c====d c=d c=d c=d c=====dc=====d  c=====dc=d  c=d"
    )
    $la = @(
        "##b     ##b##b                      #####b ##b",
        "##|     c=d##|     ######b  #####b ##a==##b##|",
        "##|     ##b######b ##a==##b##a==##b##|  ##|##|",
        "##|     ##|##a==##b##|  c=d#######|#######|##|",
        "##|     ##|##|  ##|##|     ##a====d##a==##|##|",
        "#######b##|######ad##|     c######b##|  ##|##|",
        "c======dc=dc=====d c=d      c=====dc=d  c=dc=d"
    )
    $f = @(
        "#######b                                           ",
        "##a====d######b ######b #########b  #####b  ######b",
        "#####b  ##a==##bc====##b##a=##a=##b##a==##b##a====d",
        "##a==d  ##|  c=d ######|##| ##| ##|#######|c#####b ",
        "##|     ##|     ##a==##|##| ##| ##|##a====d c===##b",
        "##|     ##|     c######|##| ##| ##|c######b######ad",
        "c=d     c=d      c=====dc=d c=d c=d c=====dc=====d "
    )
    $small = @(
        "aeb imj iqj imj imj imj qim e   q ij  qmj imj a=b e a=b qmj imj iqj imj imj",
        " |  n n nnn omp kmj op  orj |   n orj oql op  g=h | gh  oql omp nnn op  kmj",
        " f  kml r r r r kml kml r r f=d r kml rkm kml f f f c   rkm r r r r kml kml"
    )
    $glyph = @{ "#" = 0x2588; "a" = 0x2554; "b" = 0x2557; "c" = 0x255A; "d" = 0x255D; "=" = 0x2550; "|" = 0x2551
        "e" = 0x2566; "f" = 0x2569; "g" = 0x2560; "h" = 0x2563
        "i" = 0x250C; "j" = 0x2510; "k" = 0x2514; "l" = 0x2518; "m" = 0x2500; "n" = 0x2502; "o" = 0x251C; "p" = 0x2524; "q" = 0x252C; "r" = 0x2534 }
    $cols = $Host.UI.RawUI.WindowSize.Width
    $w, $lines = if ($cols -ge 99) { 95, ($tl + $af) }
        elseif ($cols -ge 64 -and $Host.UI.RawUI.WindowSize.Height -ge 34) { 60, ($t + $la + $f) }
        elseif ($cols -ge 79) { 75, $small }
        else { 0, @() }
    Write-Host ""
    foreach ($row in $lines) {
        $line = New-Object Text.StringBuilder "  "
        for ($x = 0; $x -lt $row.Length; $x++) {
            $ch = [string]$row[$x]
            if ($ch -eq " ") { [void]$line.Append(" ") }
            else { [void]$line.Append((Get-TlGradient ($x / ($w - 1)))).Append([char]$glyph[$ch]) }
        }
        Write-Host "$line$tlOff"
    }
    if ($w) { Write-Host "" } else {
        $line = "  $tlEsc[1m"
        for ($x = 0; $x -lt $app.Length; $x++) { $line += (Get-TlGradient ($x / ($app.Length - 1))) + $app[$x] }
        Write-Host "$line$tlOff"
    }
    if ($cols -lt 56) { $what = $what -replace "^Installing ", "" }
    Write-Host "  $tlDim$what$tlOff"
    Write-Host ""
}

# One finished step: the label and detail in a terminal, the plain line elsewhere
function Write-TlStep([string]$label, [string]$detail, [string]$plain) {
    if ($tlFancy) { Write-Host "  $tlOk$tlTick$tlOff $tlEsc[1m$tlText$label$tlOff  $tlDim$detail$tlOff" } else { Write-Host $plain }
}

function Write-TlFrame([double]$b, [double]$total, [double]$ms, [double]$speed, [bool]$first, [bool]$done) {
    $inv = [Globalization.CultureInfo]::InvariantCulture
    $cols = $Host.UI.RawUI.WindowSize.Width
    $cells = [Math]::Max(4, [Math]::Min($cols, 100) - 32)
    $frac = if ($done) { 1.0 } elseif ($total -gt 0) { [Math]::Min($b / $total, 0.999) } else { 0.0 }
    $full = [int][Math]::Floor($frac * $cells)
    $rest = [int][Math]::Floor(($frac * $cells - $full) * 8)
    $bar = New-Object Text.StringBuilder
    for ($i = 0; $i -lt $cells; $i++) {
        if ($i -lt $full) { [void]$bar.Append((Get-TlGradient ($i / ($cells - 1)))).Append([char]0x2588) }
        elseif ($i -eq $full -and $rest -gt 0) { [void]$bar.Append((Get-TlGradient ($i / ($cells - 1)))).Append("$tlEsc[48;2;46;36;64m").Append([char](0x2590 - $rest)).Append($tlOff) }
        else { [void]$bar.Append((Get-TlColor 46 36 64)).Append([char]0x2588) }
    }
    $size = Format-TlSize $b
    if ($total -gt 0) { $size += " / " + (Format-TlSize $total) }
    $now = if ($done -or $speed -le 0) { $tlDash } else {
        $t = [string]::Format($inv, "{0:0.0} MB/s", $speed / 1MB)
        if ($cols -ge 72) { $t += [string]::Format($inv, " $tlDot {0:0} Mbps", $speed * 8 / 1000000) }
        $t
    }
    $avg = if ($ms -gt 0 -and $b -gt 0) { [string]::Format($inv, "{0:0.0} MB/s", $b * 1000 / $ms / 1MB) } else { $tlDash }
    $left = if ($done) { "done" } elseif ($total -gt 0 -and $speed -gt 0) { "ETA: " + (Format-TlTime (($total - $b) / $speed + 0.3)) } else { $tlDash }
    $up = if ($first) { "" } else { "$tlEsc[2A`r" }
    $pct = "{0,3}%" -f [Math]::Floor($frac * 100)
    $line2 = "  ${tlDim}speed$tlOff $tlLink$now$tlOff"
    if ($cols -ge 60) { $line2 += "   ${tlDim}avg$tlOff $avg" }
    $line2 += "   ${tlDim}TE$tlOff $(Format-TlTime ($ms / 1000))   $tlOk$left$tlOff"
    Write-Host "$up  $bar$tlOff $tlEsc[1m$tlText$pct$tlOff  $tlDim$size$tlOff$tlEsc[K`n$line2$tlEsc[K"
}

# Downloads a file; in a terminal with the live progress (Invoke-WebRequest's own one slows PowerShell 5.1 down a lot)
function Save-TlFile([string]$url, [string]$file) {
    $request = [Net.WebRequest]::Create($url)
    $request.UserAgent = "TomasekLibreAIFrames-install"
    $request.Timeout = 30000
    $response = $request.GetResponse()
    $in = $null; $out = $null
    try {
        $total = [double]$response.ContentLength
        $in = $response.GetResponseStream()
        $out = [IO.File]::Create($file)
        $buffer = New-Object byte[] 131072
        $clock = [Diagnostics.Stopwatch]::StartNew()
        [double]$b = 0; [double]$lastBytes = 0; [double]$lastMs = 0; [double]$speed = 0; $first = $true
        if ($tlFancy) { Write-Host "$tlEsc[?25l" -NoNewline }
        while (($n = $in.Read($buffer, 0, $buffer.Length)) -gt 0) {
            $out.Write($buffer, 0, $n)
            $b += $n
            $ms = $clock.Elapsed.TotalMilliseconds
            if ($tlFancy -and ($first -or $ms - $lastMs -ge 100)) {
                if ($ms - $lastMs -ge 80) {
                    $now = ($b - $lastBytes) * 1000 / ($ms - $lastMs)
                    $speed = if ($speed -gt 0) { $speed * 0.7 + $now * 0.3 } else { $now }
                    $lastMs = $ms; $lastBytes = $b
                }
                Write-TlFrame $b $total $ms $speed $first $false
                $first = $false
            }
        }
        if ($total -gt 0 -and $b -ne $total) { throw "The download ended early ($b of $total bytes). Nothing was installed." }
        if ($tlFancy) { Write-TlFrame $b $total $clock.Elapsed.TotalMilliseconds $speed $first $true; Write-Host "" }
    } finally {
        if ($tlFancy) { Write-Host "$tlEsc[?25h" -NoNewline }
        if ($out) { $out.Dispose() }
        if ($in) { $in.Dispose() }
        $response.Close()
    }
}
# -- end of the terminal look --

if ($env:PROCESSOR_ARCHITECTURE -ne "AMD64") { throw "Only 64-bit x86 Windows is supported for now." }
$dir = Join-Path ([IO.Path]::GetTempPath()) "$app-install-$PID"
$dest = Join-Path $env:LOCALAPPDATA "Programs\$app"
$menu = [Environment]::GetFolderPath("Programs")
$tlProgress = $ProgressPreference
try {
    # PowerShell's own progress bar slows downloads down and would repaint the window without its colours
    $ProgressPreference = "SilentlyContinue"
    New-Item -ItemType Directory -Force $dir | Out-Null

    # The release feed, not the GitHub API: the API allows only 60 anonymous requests an hour. Newest first; a tag
    # with "-" (v1.2.0-pre.3) is a pre-release. Stable releases go first unless pre-releases were asked for. A tag whose
    # release is still being built has no files yet, so the first one whose checksum file is really there wins.
    $feed = (Invoke-WebRequest "https://github.com/$repo/releases.atom" -UseBasicParsing).Content
    $tags = @([regex]::Matches($feed, "releases/tag/([^`"<]+)") | ForEach-Object { $_.Groups[1].Value } | Select-Object -Unique)
    if (-not $Pre -and $env:TLAF_PRERELEASE -ne "1") { $tags = @($tags | Where-Object { $_ -notmatch "-" }) + @($tags | Where-Object { $_ -match "-" }) }
    $zip = Join-Path $dir $name
    $tag = $null
    foreach ($t in $tags) {
        try { Invoke-WebRequest "https://github.com/$repo/releases/download/$t/$name.sha256" -OutFile "$zip.sha256" -UseBasicParsing; $tag = $t; break } catch { }
    }
    if (-not $tag) { throw "Could not find a release. Nothing was installed." }

    Show-TlHeader "Installing $tag $tlDot Windows x64"
    if (-not $tlFancy) { Write-Host "Downloading $app $tag" }
    Save-TlFile "https://github.com/$repo/releases/download/$tag/$name" $zip
    $want = ((Get-Content "$zip.sha256" -Raw).Trim() -split '\s+')[0]
    if ((Get-FileHash $zip -Algorithm SHA256).Hash -ne $want) { throw "The checksum does NOT match, the download is damaged. Nothing was installed." }
    Write-TlStep "Checksum verified" "SHA-256 matches the release" "Checksum verified."

    Expand-Archive -LiteralPath $zip -DestinationPath $dir -Force
    $src = Join-Path $dir "$app-windows-x64"
    if (-not (Test-Path (Join-Path $src "$app.exe"))) { throw "$name holds no $app.exe. Nothing was installed." }
    # A running copy (from anywhere) keeps the old version alive: the new one would hand over to it
    # and exit. Ask it to close, give it 10 s, then end it.
    $running = @(Get-Process $app -ErrorAction SilentlyContinue)
    if ($running.Count -gt 0) {
        if ($tlFancy) { Write-Host "  $tlLink$tlDot$tlOff ${tlDim}Closing the running copy...$tlOff" } else { Write-Host "Closing the running copy..." }
        $running | ForEach-Object { $null = $_.CloseMainWindow() }
        for ($i = 0; $i -lt 10 -and @(Get-Process $app -ErrorAction SilentlyContinue).Count -gt 0; $i++) { Start-Sleep 1 }
        Get-Process $app -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 300
    }
    New-Item -ItemType Directory -Force $dest | Out-Null
    Copy-Item "$src\*" $dest -Recurse -Force

    $exe = Join-Path $dest "$app.exe"
    $link = (New-Object -ComObject WScript.Shell).CreateShortcut((Join-Path $menu "$app.lnk"))
    $link.TargetPath = $exe
    $link.WorkingDirectory = $dest
    $link.IconLocation = "$exe,0"
    $link.Save()

    Write-TlStep "$app $tag is installed" "in the Start menu" "$app $tag is installed in $dest. Find it in the Start menu."
    if ($tlFancy) {
        Write-Host "`n  $tlEsc[1m${tlText}What next$tlOff"
        Write-Host "  ${tlOk}1  Get everything ready$tlOff  ${tlDim}downloads the AI models, once$tlOff"
        Write-Host "  ${tlOk}2  Drop a video in     $tlOff  ${tlDim}then play 2 seconds before and after$tlOff"
        Write-Host "  ${tlOk}3  Press Start$tlOff`n"
    }
    Start-Process $exe
} finally {
    $ProgressPreference = $tlProgress
    Remove-Item -Recurse -Force $dir -ErrorAction SilentlyContinue
}
