#Requires -Version 7.4
#Requires -RunAsAdministrator
<#
.SYNOPSIS
Installs the .msi, and uses the real servers of Minecraft and Terraria from the command line.

.DESCRIPTION
The script does the work of a person: it installs, starts, uses, stops, saves, and removes the two servers.
It stops at the first incorrect result.

The script installs programs for all users, and it writes data of Steam into the registry.
Thus, it operates only on the build computers of GitHub. On all other computers, it stops before it changes anything.

.PARAMETER Packages
The directory that contains the .msi.

.PARAMETER AcceptMinecraftEula
Accepts the agreement of Minecraft. Use this option only if you read and accept it: https://aka.ms/MinecraftEULA
#>
[CmdletBinding()]
param(
  [Parameter(Mandatory)][string] $Packages,
  [Parameter(Mandatory)][switch] $AcceptMinecraftEula
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'This script operates only on GitHub. It changed nothing.' }
if (-not $AcceptMinecraftEula) { throw 'The test needs the agreement of Minecraft. It changed nothing.' }

# The program writes UTF-8.
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$gsm = "$env:ProgramFiles\gsm\gsm.exe"
$servers = "$env:LOCALAPPDATA\gsm\servers"

# Starts a command of the software. The output must contain each expected text.
# The log of the build is public. Thus, use -Secret for a command that shows a password.
function Invoke-Gsm([string] $Command, [string[]] $Expected = @(), [switch] $Refused, [switch] $Secret) {
  Write-Host "> gsm $Command"
  # The error output of a program must not stop this script.
  $output = & { $ErrorActionPreference = 'Continue'; & $gsm ($Command -split ' ') 2>&1 } | Out-String
  $code = $LASTEXITCODE
  # A command that fails shows an error, and not the password.
  if ($Secret -and $code -eq 0) { Write-Host '(The output is a secret.)' } else { Write-Host $output.TrimEnd() }
  if (($code -ne 0) -ne $Refused) {
    Get-Content "$env:LOCALAPPDATA\gsm\state\daemon.log" -Tail 50 -ErrorAction Ignore | Write-Host
    throw "The server test failed: ``gsm $Command`` gives the exit code $code."
  }
  foreach ($text in $Expected) {
    if (-not $output.Contains($text)) { throw "The server test failed: the output does not contain: $text" }
  }
}

# Some results come later, for example the new start of a server.
function Wait-Gsm([string] $Command, [string] $Expected) {
  $end = (Get-Date).AddMinutes(2)
  while (-not (& $gsm ($Command -split ' ') 2>&1 | Out-String).Contains($Expected)) {
    if ((Get-Date) -gt $end) { throw "The server test failed: ``gsm $Command`` does not show: $Expected" }
    Start-Sleep 1
  }
  Write-Host "Correct: ``gsm $Command`` shows: $Expected"
}

function Invoke-Installer([string] $Action, [string] $Msi) {
  $process = Start-Process -Wait -PassThru msiexec.exe -ArgumentList $Action, "`"$Msi`"", '/qn', '/norestart'
  if ($process.ExitCode -ne 0) { throw "msiexec $Action gives the exit code $($process.ExitCode)." }
}

# Gets a file and verifies it. The result is its path.
function Get-VerifiedFile([string] $Uri, [string] $Hash) {
  $file = Join-Path $env:TEMP (Split-Path -Leaf $Uri)
  Invoke-WebRequest -OutFile $file -Uri $Uri
  $actual = (Get-FileHash -Algorithm SHA256 $file).Hash
  if ($actual -ne $Hash) { throw "The checksum of $file is not correct: $actual" }
  $file
}

# The build computer has no Steam. Thus, the script puts the server of the publisher into an artificial library.
function Install-ArtificialSteam {
  $steam = "$env:SystemDrive\artificial-steam"
  $game = "$steam\steamapps\common\Terraria"
  # We calculated this checksum, because the publisher supplies none.
  $file = Get-VerifiedFile 'https://terraria.org/api/download/pc-dedicated-server/terraria-server-1462.zip' `
    '51a1f96c9f2c781cfaa28bd2467d4d11427fad3da90c3e6d21984ba6278deb80'
  Expand-Archive $file "$steam\download"
  New-Item -ItemType Directory -Force (Split-Path $game) | Out-Null
  Move-Item "$steam\download\1462\Windows" $game
  $path = $steam -replace '\\', '\\'
  Set-Content "$steam\steamapps\libraryfolders.vdf" "`"libraryfolders`" { `"0`" { `"path`" `"$path`" } }"
  Set-Content "$steam\steamapps\appmanifest_105600.acf" ('"AppState" { "appid" "105600" "StateFlags" "4" ' +
    '"installdir" "Terraria" "buildid" "1" }')
  New-Item -Force 'HKCU:\Software\Valve\Steam' | Out-Null
  Set-ItemProperty 'HKCU:\Software\Valve\Steam' SteamPath ($steam -replace '\\', '/')
}

$msi = @(Get-ChildItem $Packages -Filter *.msi)
if ($msi.Count -ne 1) { throw "The directory must contain one .msi. It contains $($msi.Count)." }
Invoke-Installer '/i' $msi[0].FullName
Invoke-Gsm 'list' 'There are no servers'

Write-Host '', '==== Minecraft ===='
Invoke-Gsm 'create survival minecraft-java' 'gsm install survival'
Invoke-Gsm 'install survival' '--accept-agreement https://aka.ms/MinecraftEULA' -Refused
Invoke-Gsm 'install survival --accept-agreement https://aka.ms/MinecraftEULA' 'has the version'
Invoke-Gsm 'dependency install java-25 --method download' 'is on this computer now'
Invoke-Gsm 'config set servers.survival.settings.max_players 5'
Invoke-Gsm 'start survival' 'localhost:25565'
Wait-Gsm 'console survival list' 'max of 5 players'
# The text shows if the console and the log have the correct encoding.
Invoke-Gsm 'console survival say Olá,ção'
Wait-Gsm 'log survival' '[Server] Olá,ção'
Invoke-Gsm 'backup create survival' 'Stop it first' -Refused
Invoke-Gsm 'stop survival' 'stopped'
Invoke-Gsm 'backup create survival' 'The backup is in'
Invoke-Gsm 'update survival' 'its files are correct'
# A failure of the daemon must not damage the world. The launcher stops the server.
Invoke-Gsm 'start survival'
Stop-Process -Force -Name gsmd
Wait-Gsm 'start survival' 'localhost:25565'
Invoke-Gsm 'stop survival' 'stopped'
Invoke-Gsm 'backup restore survival --confirm survival' 'has the world from'

Write-Host '', '==== Terraria ===='
Install-ArtificialSteam
Invoke-Gsm 'versions terraria' '1.4.6.2'
Invoke-Gsm 'create pals terraria' 'gsm install pals'
Invoke-Gsm 'install pals' 'gsm dependency install xna'
Invoke-Gsm 'dependency list xna' 'Microsoft Corporation'
# Our software shows the license of the XNA Framework to the user, and it waits for an answer. This computer has no user.
# Thus, the script installs it directly, as test-isolation.ps1 also does.
Invoke-Installer '/i' (Get-VerifiedFile `
    'https://download.microsoft.com/download/5/3/A/53A804C8-EC78-43CD-A0F0-2FB4D45603D3/xnafx40_redist.msi' `
    '2b03c130c4bb5f106b9619bea8150201f7e982709cfe9a0cc8bde75ff0a83b27')
Invoke-Gsm 'config set servers.pals.settings.world_size small'
Invoke-Gsm 'start pals' 'localhost:7777', 'gsm password pals'
Invoke-Gsm 'console pals playing' 'No players connected'
Invoke-Gsm 'password pals' -Secret
Invoke-Gsm 'list' 'operating', 'stopped'
# The stop of the daemon also stops the server.
Invoke-Gsm 'daemon stop' 'The daemon stopped'
Invoke-Gsm 'update pals' 'its files are correct'

Write-Host '', '==== Removal ===='
foreach ($name in 'survival', 'pals') {
  Invoke-Gsm "remove $name --confirm $name" 'does not exist now'
  if (Test-Path "$servers\$name") { throw "The server test failed: the directory of $name exists after the removal." }
}
Invoke-Gsm 'daemon stop' 'The daemon stopped'
# The process ends a short time after its last message. The installer cannot remove a program that operates.
Wait-Process -Name gsmd -Timeout 30 -ErrorAction Ignore
Invoke-Installer '/x' $msi[0].FullName
Write-Host 'All tests of the servers passed.'
