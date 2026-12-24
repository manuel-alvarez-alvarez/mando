# Takes away what install.ps1 made on Windows: the page that starts when you
# log on, and the program. Your list of computers is kept, unless -All is given.
#
# Written and never run: like the Windows backend of the program itself.
#
#   powershell -ExecutionPolicy Bypass -File uninstall.ps1 [-All]

[CmdletBinding()]
param(
    # Also your list of computers.
    [switch]$All
)

$ErrorActionPreference = 'Stop'

$Label = 'mando'
$Run = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'
$Folder = Join-Path $env:LOCALAPPDATA 'mando'
$Program = Join-Path $Folder 'mando.exe'
$Kept = Join-Path $env:APPDATA 'mando'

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

Banner 'Uninstall from Windows'

$was = $null -ne (Get-ItemProperty -Path $Run -Name $Label -ErrorAction SilentlyContinue)
Remove-ItemProperty -Path $Run -Name $Label -ErrorAction SilentlyContinue
# Only the installed copy: another may run from a terminal.
Get-Process -Name 'mando' -ErrorAction SilentlyContinue |
    Where-Object { $_.Path -eq $Program } |
    Stop-Process -Force -ErrorAction SilentlyContinue
Start-Sleep -Milliseconds 500
if ($was) {
    Done 'The page is stopped, and no longer starts when you log on'
} else {
    Done 'No page was set to start when you log on'
}

if (Test-Path $Program) {
    Remove-Item -Force $Program
    Remove-Item -Force $Folder -ErrorAction SilentlyContinue
    Done "Removed $Program"
} else {
    Done 'The program was not installed'
}

if ($All) {
    if (Test-Path $Kept) {
        Remove-Item -Recurse -Force $Kept
        Done "Removed your list of computers: $Kept"
    }
    Then 'Nothing of mando is left but this source.'
} elseif (Test-Path $Kept) {
    Write-Host '   ·' -ForegroundColor DarkYellow -NoNewline; Write-Host '  Kept: your list of computers' -ForegroundColor DarkGray
    Then $Kept
    Then 'To remove it too: uninstall.ps1 -All'
}
Then 'The monitor keeps the settings it has now.'
Write-Host ''
