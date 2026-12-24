# Installs mando for your user on Windows: gets the program, puts it
# in %LOCALAPPDATA%\mando and makes the page start when you log on
# (an entry of your user under Run). No administrator is asked.
# uninstall.ps1 takes all of it away again.
#
# Written and never run: like the Windows backend of the program itself.
#
#   powershell -ExecutionPolicy Bypass -File install.ps1 [-Bind host|lan|all] [-HttpPort N]
#
# No HTTPS on Windows yet.

[CmdletBinding()]
param(
    # Whom the page is for: this computer alone (host), also the devices of
    # your local network (lan), or any caller on every network (all). The
    # page has no password. Without it the installer asks.
    [ValidateSet('host', 'lan', 'all')][string]$Bind,
    # In place of 80.
    [ValidateRange(1, 65535)][int]$HttpPort = 80
)

$ErrorActionPreference = 'Stop'

$Port = $HttpPort
# The port that the scheme implies is not written.
$At = if ($Port -eq 80) { '' } else { ":$Port" }

$Label = 'mando'
$Run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$Folder = Join-Path $env:LOCALAPPDATA 'mando'
$Program = Join-Path $Folder 'mando.exe'
$Here = Split-Path -Parent $MyInvocation.MyCommand.Path

# ---- What it says. The two colors are the page's: the picture and the keyboard.

try { [Console]::OutputEncoding = [System.Text.Encoding]::UTF8 } catch { }

function Banner([string]$What) {
    Write-Host ''
    Write-Host '   ╭──────────────────────┬───────────╮' -ForegroundColor DarkCyan
    Write-Host '   │                      │           │' -ForegroundColor DarkCyan -NoNewline; Write-Host '   mando' -ForegroundColor White
    Write-Host '   │                      │           │' -ForegroundColor DarkCyan -NoNewline; Write-Host "   $What" -ForegroundColor DarkGray
    Write-Host '   ╰──────────────────────┴───────────╯' -ForegroundColor DarkCyan
    Write-Host '               ━━━━━━━━━━━━' -ForegroundColor DarkYellow
    Write-Host ''
}
function Done([string]$Text) { Write-Host '   ✓' -ForegroundColor DarkCyan -NoNewline; Write-Host "  $Text" }
function Warn([string]$Text) { Write-Host '   !' -ForegroundColor DarkYellow -NoNewline; Write-Host "  $Text" }
function Fail([string]$Text) { Write-Host '   ✗' -ForegroundColor Red -NoNewline; Write-Host "  $Text" }
# The lines under a mark: what to do about it.
function Then([string]$Text) { foreach ($line in $Text -split "`n") { Write-Host "      $line" -ForegroundColor DarkGray } }
function Stop-Here { Write-Host ''; exit 1 }

# A frame around the addresses of the page. Each line: a label and an address.
function Card([string]$Title, [object[]]$Lines) {
    $wide = ($Lines | ForEach-Object { $_[1].Length } | Measure-Object -Maximum).Maximum
    Write-Host "   ╭─ " -ForegroundColor DarkGray -NoNewline
    Write-Host $Title -ForegroundColor White -NoNewline
    Write-Host (' ' + ('─' * ($wide + 19 - $Title.Length)) + '╮') -ForegroundColor DarkGray
    foreach ($line in $Lines) {
        Write-Host '   │' -ForegroundColor DarkGray -NoNewline
        Write-Host ('  ' + $line[0].PadRight(16) + '  ') -NoNewline
        Write-Host $line[1].PadRight($wide) -ForegroundColor Cyan -NoNewline
        Write-Host '  │' -ForegroundColor DarkGray
    }
    Write-Host ('   ╰' + ('─' * ($wide + 22)) + '╯') -ForegroundColor DarkGray
}

# ---- The entry that starts the page, and the page that runs.

function Stop-Page {
    Remove-ItemProperty -Path $Run -Name $Label -ErrorAction SilentlyContinue
    # Only the installed copy: another may run from a terminal.
    Get-Process -Name 'mando' -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -eq $Program } |
        Stop-Process -Force -ErrorAction SilentlyContinue
    Start-Sleep -Milliseconds 500
}

function Test-Listens {
    $client = New-Object System.Net.Sockets.TcpClient
    try {
        $client.Connect('127.0.0.1', $Port)
        return $true
    } catch {
        return $false
    } finally {
        $client.Close()
    }
}

# Whether the page answers on this computer, and as this program.
function Test-Answers {
    try {
        $said = Invoke-WebRequest -UseBasicParsing -TimeoutSec 2 -Uri "http://127.0.0.1:$Port/api/computers"
        return $said.Content -match '"computers"'
    } catch {
        return $false
    }
}

# The address of this computer on its network: the one of the card that has the way out.
function Get-Address {
    try {
        $way = Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction Stop | Sort-Object RouteMetric | Select-Object -First 1
        return (Get-NetIPAddress -InterfaceIndex $way.InterfaceIndex -AddressFamily IPv4 -ErrorAction Stop | Select-Object -First 1).IPAddress
    } catch {
        return $null
    }
}

# ---- Where the program comes from. Today: built from this source. Later: a
# release downloaded from GitHub, with its attestation checked before
# anything is installed (`gh attestation verify`). Whatever the way, this
# step gives the path of a program that runs, or stops.

function Get-ProgramFromSource {
    $built = Join-Path $Here 'target\release\mando.exe'
    $cargo = Get-Command cargo -ErrorAction SilentlyContinue
    if ($cargo -and (Test-Path (Join-Path $Here 'Cargo.toml'))) {
        Write-Host '   …  Building the program from its source (the first time takes some minutes)' -ForegroundColor DarkGray
        & $cargo.Source build --release --quiet --manifest-path (Join-Path $Here 'Cargo.toml') | Out-Host
        if ($LASTEXITCODE -ne 0) {
            Fail 'The program did not build.'
            Then 'The error is above.'
            Stop-Here
        }
        Done 'The program is built from its source'
        return $built
    }
    if (Test-Path $built) {
        Warn 'Rust is not here: the program built before is installed as it is.'
        return $built
    }
    $beside = Join-Path $Here 'mando.exe'
    if (Test-Path $beside) { return $beside }
    Fail 'There is no program to install, and no Rust to build it.'
    Then 'Install Rust from https://rustup.rs and run this again.'
    Stop-Here
}

# ---- Install.

Banner 'Install on Windows'

$Built = Get-ProgramFromSource

$ErrorActionPreference = 'Continue'
$shown = & $Built status 2>&1 | Out-String
$answered = $LASTEXITCODE -eq 0
$ErrorActionPreference = 'Stop'
if ($answered) {
    $picture = if ($shown -match '"main":"([^"]*)"') { $Matches[1] } else { 'something that could not be read' }
    Done "The monitor answers: it shows $picture"
} else {
    Warn 'The monitor does not answer yet. The page is installed all the same.'
    Then $shown.Trim()
    Then 'Check the cable to the monitor, and that the Philips program is installed; `mando status` tries again.'
}

if (-not $Bind) {
    $Bind = 'host'
    if ([Environment]::UserInteractive) {
        Write-Host '   ?' -ForegroundColor DarkYellow -NoNewline
        Write-Host '  Who may use the page? It has no password.'
        Write-Host '        1  this computer alone'
        Write-Host '        2  the devices of your local network'
        Write-Host '        3  anyone who reaches this computer, on any network'
        $answer = Read-Host '      [1]'
        if ($answer -in @('2', 'lan')) { $Bind = 'lan' }
        if ($answer -in @('3', 'all')) { $Bind = 'all' }
    }
}

Stop-Page
if (Test-Listens) {
    Fail "Something else listens on port $Port already."
    Then 'Stop it, or choose another: install.ps1 -HttpPort 8080'
    Stop-Here
}

New-Item -ItemType Directory -Force -Path $Folder | Out-Null
Copy-Item -Force $Built $Program
Done "The program is at $Program"

$Arguments = "serve --bind $Bind --http-port $Port"

# Not a service of Windows: those run where there is no screen, and the
# monitor interface of Windows answers only in the session of a user.
$Hidden = "powershell -NoProfile -WindowStyle Hidden -Command `"Start-Process -WindowStyle Hidden -FilePath '$Program' -ArgumentList '$Arguments'`""
try {
    Set-ItemProperty -Path $Run -Name $Label -Value $Hidden
    Start-Process -WindowStyle Hidden -FilePath $Program -ArgumentList $Arguments
    Done 'It starts when you log on: an entry of your user'
} catch {
    Fail 'The entry that starts the page could not be made.'
    Then "$_"
    Stop-Here
}

# The page needs a moment to open its port.
$up = $false
foreach ($try in 1..20) {
    Start-Sleep -Milliseconds 300
    if (Test-Answers) { $up = $true; break }
}
if (-not $up) {
    Fail 'The page does not answer.'
    Then "Run it in a terminal to see the error:  & '$Program' $Arguments"
    Stop-Here
}
Done 'The page answers'

Write-Host ''
$lines = @(, @('This computer', "http://127.0.0.1$At/"))
if ($Bind -ne 'host') {
    $address = Get-Address
    if (-not $address) { $address = '<the address of this computer>' }
    $lines += , @('Your network', "http://${address}$At/")
}
Card 'Open it' $lines
Write-Host ''
switch ($Bind) {
    'host' { Then 'Only this computer. For your network: install.ps1 -Bind lan' }
    'lan' { Then 'No password: anyone on your network can change the monitor.' }
    'all' {
        Then 'No password: anyone who reaches this computer can change the monitor,'
        Then 'from the internet too if your router lets them in.'
    }
}
if ($Bind -ne 'host') { Then 'Windows may ask once whether to let the program through its firewall.' }
Then 'To take it away: uninstall.ps1'
Write-Host ''
