<#
.SYNOPSIS
Does the isolation tests on Windows with real programs: Java 25 and the Terraria server (ADR 0011).

.DESCRIPTION
The script installs programs for all users, and the tests change the clipboard.
In Windows Sandbox, it also turns off Smart App Control, because the test programs have no signature.
Thus, it operates only in Windows Sandbox and on the build computers of GitHub.
On all other computers, it stops before it changes anything. The steps are in docs/setup/isolation-tests.md.

The script uses Windows PowerShell 5.1, because Windows Sandbox does not contain a newer version.
#>
[CmdletBinding()]
param(
  # The directory that contains gsm-launcher.exe and gsm-isolation-test.exe.
  [string] $Programs = $PSScriptRoot,
  # The script starts itself with this option when it needs administrator rights.
  [switch] $Install
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$sandbox = (whoami.exe) -like '*\WDAGUtilityAccount'
if (-not $sandbox -and $env:GITHUB_ACTIONS -ne 'true') {
  throw 'This script operates only in Windows Sandbox and on GitHub. It changed nothing.'
}

# Windows permits all apps to read `Program Files`. A game server in the isolation needs this right.
$directory = "$env:ProgramFiles\gsm-isolation-test"
$log = "$env:TEMP\gsm-isolation-test-installation.txt"

# The publisher of Java supplies its checksum in https://github.com/adoptium/containers.
# The checksum of the XNA Framework is from https://github.com/microsoft/winget-pkgs.
# We calculated the checksum of the Terraria server, because its publisher supplies none.
$java = @{
  Uri = 'https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/OpenJDK25U-jdk_x64_windows_hotspot_25.0.5.1_2.msi'
  Hash = '26599896b3fba3e3017c2e823a3fbb286a8a7b8a76f7dd05069e1a731f514513'
}
$xna = @{
  Uri = 'https://download.microsoft.com/download/5/3/A/53A804C8-EC78-43CD-A0F0-2FB4D45603D3/xnafx40_redist.msi'
  Hash = '2b03c130c4bb5f106b9619bea8150201f7e982709cfe9a0cc8bde75ff0a83b27'
}
$terraria = @{
  Uri = 'https://terraria.org/api/download/pc-dedicated-server/terraria-server-1462.zip'
  Hash = '51a1f96c9f2c781cfaa28bd2467d4d11427fad3da90c3e6d21984ba6278deb80'
}

# Downloads a file and verifies it. The result is its path.
function Get-VerifiedFile([string] $Uri, [string] $Hash) {
  $file = Join-Path $directory (Split-Path -Leaf $Uri)
  Write-Host "Download $Uri"
  curl.exe --fail --silent --show-error --location --proto '=https' --output $file $Uri
  if ($LASTEXITCODE -ne 0) { throw "The download is not complete: $Uri" }
  $actual = (Get-FileHash -Algorithm SHA256 $file).Hash
  if ($actual -ne $Hash) { throw "The checksum of $file is not correct: $actual" }
  $file
}

function Install-Package([string] $File, [string[]] $Properties = @()) {
  $arguments = @('/i', "`"$File`"", '/qn', '/norestart') + $Properties
  $process = Start-Process -Wait -PassThru msiexec.exe -ArgumentList $arguments
  if ($process.ExitCode -ne 0) { throw "The installation of $File gives the code $($process.ExitCode)." }
}

# CiTool shows the policy that Windows applies.
function Disable-SmartAppControl {
  Set-ItemProperty 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy' VerifiedAndReputablePolicyState 0 -Type DWord
  '' | CiTool.exe --refresh -json | Out-Null
  $list = '' | CiTool.exe --list-policies -json | Out-String | ConvertFrom-Json
  $names = @($list.Policies | Where-Object { $_.IsEnforced } | ForEach-Object { $_.FriendlyName })
  if ($names -contains 'VerifiedAndReputableDesktop') { throw 'Smart App Control is still on in the Sandbox.' }
}

function Install-All {
  if ($sandbox) { Disable-SmartAppControl }
  New-Item -ItemType Directory -Force $directory | Out-Null
  Copy-Item "$Programs\gsm-launcher.exe", "$Programs\gsm-isolation-test.exe" $directory
  Install-Package (Get-VerifiedFile @java) "INSTALLDIR=`"$directory\java`""
  Install-Package (Get-VerifiedFile @xna)
  Expand-Archive -Force (Get-VerifiedFile @terraria) "$directory\terraria"
}

# A different window shows this part, and it closes at the end. Thus, the script also writes a file.
if ($Install) {
  Start-Transcript $log | Out-Null
  $code = 0
  try { Install-All } catch {
    Write-Host "$_ $($_.InvocationInfo.PositionMessage)"
    $code = 1
  }
  Stop-Transcript | Out-Null
  exit $code
}

Write-Host "Windows: $((Get-CimInstance Win32_OperatingSystem).Version)"
if ($sandbox) {
  # The installation needs administrator rights. The tests operate without them, the same as our software.
  $arguments = '-ExecutionPolicy', 'Bypass', '-File', "`"$PSCommandPath`"", '-Programs', "`"$Programs`"", '-Install'
  $process = Start-Process -Wait -PassThru -Verb RunAs powershell.exe -ArgumentList $arguments
  if (Test-Path $log) { Get-Content $log }
  if ($process.ExitCode -ne 0) { throw 'The installation of the test programs failed.' }
} else {
  Install-All
}
# The test program writes some messages to the error output. They must not stop this script.
$ErrorActionPreference = 'Continue'
& "$directory\gsm-isolation-test.exe" --java "$directory\java" --terraria "$directory\terraria\1462\Windows"
exit $LASTEXITCODE
