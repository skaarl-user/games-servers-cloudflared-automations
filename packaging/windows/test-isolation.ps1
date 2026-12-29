<#
.SYNOPSIS
Does the isolation tests on Windows with real programs: Java, and the servers of Minecraft and Terraria (ADR 0011).

.DESCRIPTION
The script installs programs for all users, adds a user, and changes the clipboard.
Thus, it operates only in Windows Sandbox and on the build computers of GitHub.
On all other computers, it stops before it changes anything. The steps are in docs/setup/isolation-tests.md.

The two computers give administrator rights to each program. Our software usually operates without these rights.
Thus, the script does the tests two times: with administrator rights, and as a new user without them.

The script uses Windows PowerShell 5.1, because Windows Sandbox does not contain a newer version.
#>
[CmdletBinding()]
param(
  # The directory that contains gsm-launcher.exe and gsm-isolation-test.exe.
  # It can also contain the unit tests (gsm-*-tests.exe) and the downloaded files of the other programs.
  [string] $Programs,
  # Tests the real Minecraft server. Use this option only if you accept its agreement: https://aka.ms/MinecraftEULA
  [switch] $AcceptMinecraftEula,
  # The script starts itself with this option as the new user. It then writes the results into this directory.
  [string] $Results
)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'
# In `param`, Windows PowerShell does not know the directory of the script yet.
if (-not $Programs) { $Programs = $PSScriptRoot }

$user = 'gsm-isolation-test'
# Windows permits all apps to read `Program Files`. A game server in the isolation needs this right.
$directory = "$env:ProgramFiles\gsm-isolation-test"

$failed = $false
# Starts a test program. A failure also stays if Windows does not start the program.
function Invoke-Program([string] $Name, [string[]] $Options = @()) {
  # The test programs write some messages to the error output. They must not stop this script.
  $ErrorActionPreference = 'Continue'
  $global:LASTEXITCODE = 1
  & "$directory\$Name" $Options
  if ($LASTEXITCODE -ne 0) { $script:failed = $true }
}

function Invoke-Test {
  # S-1-16-8192 is a usual program, and S-1-16-12288 is a program with administrator rights.
  Write-Host "User: $(whoami.exe) $((whoami.exe /groups /fo csv) -match 'S-1-16-')"
  $options = @()
  if (Test-Path "$directory\java\bin\javac.exe") { $options += '--java', "$directory\java" }
  # Only the option -AcceptMinecraftEula makes this file.
  if (Test-Path "$directory\minecraft\server.jar") { $options += '--minecraft', "$directory\minecraft" }
  if (Test-Path "$directory\terraria\1462\Windows") { $options += '--terraria', "$directory\terraria\1462\Windows" }
  Get-ChildItem "$directory\gsm-*-tests.exe" | ForEach-Object { Invoke-Program $_.Name }
  Invoke-Program gsm-isolation-test.exe $options
  # An old version of Minecraft, with Java 8 and with the correction for Log4Shell.
  # The first start of the program did the attacks. They do not use Java, so the second start does only the games.
  if (Test-Path "$directory\minecraft-old\server.jar") {
    Invoke-Program gsm-isolation-test.exe '--java', "$directory\java8", `
      '--minecraft', "$directory\minecraft-old", '--minecraft-version', '1.16.5', '--only', 'games'
  }
}

if ($Results) {
  # Windows PowerShell can give this process the variables of the user who started it.
  $env:USERPROFILE = [Environment]::GetFolderPath('UserProfile')
  $env:APPDATA = [Environment]::GetFolderPath('ApplicationData')
  $env:LOCALAPPDATA = [Environment]::GetFolderPath('LocalApplicationData')
  $env:TEMP = $env:TMP = "$env:LOCALAPPDATA\Temp"
  New-Item -ItemType Directory -Force $env:TEMP | Out-Null
  # This process also has the output of the first one. Thus, only the file gets the results.
  Invoke-Test *> "$Results\results.txt"
  Set-Content "$Results\code.txt" ([int] $failed)
  exit
}

if ((whoami.exe) -notlike '*\WDAGUtilityAccount' -and $env:GITHUB_ACTIONS -ne 'true') {
  throw 'This script operates only in Windows Sandbox and on GitHub. It changed nothing.'
}

# The publisher of Java supplies its checksum in https://github.com/adoptium/containers.
# The checksum of the XNA Framework is from https://github.com/microsoft/winget-pkgs.
# We calculated the checksum of the Terraria server, because its publisher supplies none.
# Mojang supplies only a SHA-1 checksum. We verified it, and then we calculated the SHA-256 checksum.
$java = @{
  Uri = 'https://github.com/adoptium/temurin25-binaries/releases/download/jdk-25.0.5.1%2B2/OpenJDK25U-jdk_x64_windows_hotspot_25.0.5.1_2.msi'
  Hash = '26599896b3fba3e3017c2e823a3fbb286a8a7b8a76f7dd05069e1a731f514513'
}
$java8 = @{
  Uri = 'https://github.com/adoptium/temurin8-binaries/releases/download/jdk8u514-b01/OpenJDK8U-jdk_x64_windows_hotspot_8u514b01.msi'
  Hash = '6ac94e5559cda472e867800a18d56afbfb24d9f1220bed1d16bafe1849fa25ca'
}
$xna = @{
  Uri = 'https://download.microsoft.com/download/5/3/A/53A804C8-EC78-43CD-A0F0-2FB4D45603D3/xnafx40_redist.msi'
  Hash = '2b03c130c4bb5f106b9619bea8150201f7e982709cfe9a0cc8bde75ff0a83b27'
}
# Version 26.4.1.
$minecraft = @{
  Uri = 'https://piston-data.mojang.com/v1/objects/20079a472e74225dc17f924ae69eb7710b372f58/server.jar'
  Hash = 'ca9ff6a1b27e603d4abb3660eb00884019675471f8cfe99a4f4659d2c79ffa96'
}
$minecraftOld = @{
  Uri = 'https://piston-data.mojang.com/v1/objects/1b557e7b033b583cd9f66746b7a9ab1ec1673ced/server.jar'
  Hash = '58f329c7d2696526f948470aa6fd0b45545039b64cb75015e64c12194b373da6'
  Name = 'minecraft-1.16.5.jar'
}
$terraria = @{
  Uri = 'https://terraria.org/api/download/pc-dedicated-server/terraria-server-1462.zip'
  Hash = '51a1f96c9f2c781cfaa28bd2467d4d11427fad3da90c3e6d21984ba6278deb80'
}

# Gets a file and verifies it. The result is its path.
# The Sandbox can be without internet access. Thus, the user can download the files before.
function Get-VerifiedFile([string] $Uri, [string] $Hash, [string] $Name = (Split-Path -Leaf $Uri)) {
  $file = Join-Path $directory $Name
  if (Test-Path "$Programs\$Name") {
    Copy-Item "$Programs\$Name" $file
  } else {
    Write-Host "Download $Uri"
    curl.exe --fail --silent --show-error --location --proto '=https' --output $file $Uri
    if ($LASTEXITCODE -ne 0) { throw "The download is not complete: $Uri" }
  }
  $actual = (Get-FileHash -Algorithm SHA256 $file).Hash
  if ($actual -ne $Hash) { throw "The checksum of $file is not correct: $actual" }
  $file
}

function Install-Package([string] $File, [string[]] $Properties = @()) {
  $arguments = @('/i', "`"$File`"", '/qn', '/norestart') + $Properties
  $process = Start-Process -Wait -PassThru msiexec.exe -ArgumentList $arguments
  if ($process.ExitCode -ne 0) { throw "The installation of $File gives the code $($process.ExitCode)." }
}

# If a program is not available, the other tests continue. The result is then a failure.
$complete = $true
function Install-All {
  New-Item -ItemType Directory -Force $directory | Out-Null
  Copy-Item "$Programs\gsm-launcher.exe", "$Programs\gsm-isolation-test.exe", $PSCommandPath $directory
  Copy-Item "$Programs\gsm-*-tests.exe" $directory
  $steps = @(
    { Install-Package (Get-VerifiedFile @java) "INSTALLDIR=`"$directory\java`"" }
    { Install-Package (Get-VerifiedFile @xna) }
    # Windows Sandbox could not load the module that contains `Expand-Archive`.
    {
      Add-Type -AssemblyName System.IO.Compression.FileSystem
      [System.IO.Compression.ZipFile]::ExtractToDirectory((Get-VerifiedFile @terraria), "$directory\terraria")
    }
  )
  if ($AcceptMinecraftEula) {
    $steps += {
      New-Item -ItemType Directory -Force "$directory\minecraft" | Out-Null
      Move-Item (Get-VerifiedFile @minecraft) "$directory\minecraft\server.jar"
    }
    $steps += {
      Install-Package (Get-VerifiedFile @java8) "INSTALLDIR=`"$directory\java8`""
      New-Item -ItemType Directory -Force "$directory\minecraft-old" | Out-Null
      Move-Item (Get-VerifiedFile @minecraftOld) "$directory\minecraft-old\server.jar"
    }
  }
  foreach ($step in $steps) {
    try { & $step } catch {
      Write-Host "FAIL  $_"
      $script:complete = $false
    }
  }
}

# Makes a user without administrator rights, and does the tests as this user. The result is 0 without a failure.
function Invoke-TestAsUser {
  $password = ConvertTo-SecureString "Aa1!$([guid]::NewGuid())" -AsPlainText -Force
  New-LocalUser $user -Password $password | Out-Null
  # Members of the group `Users` can sign in.
  Add-LocalGroupMember -SID S-1-5-32-545 -Member $user
  $output = "$env:SystemDrive\gsm-isolation-test-results"
  New-Item -ItemType Directory -Force $output | Out-Null
  icacls.exe $output /grant "${user}:(OI)(CI)M" | Out-Null
  if ($LASTEXITCODE -ne 0) { throw "The new user cannot write into $output." }

  $script = Join-Path $directory (Split-Path -Leaf $PSCommandPath)
  $arguments = "-ExecutionPolicy Bypass -File `"$script`" -Results `"$output`""
  $credential = New-Object System.Management.Automation.PSCredential "$env:COMPUTERNAME\$user", $password
  $process = Start-Process powershell.exe -PassThru -Credential $credential -LoadUserProfile `
    -WorkingDirectory $directory -ArgumentList $arguments
  $end = (Get-Date).AddMinutes(20)
  while ((Get-Date) -lt $end -and (Get-Process -Id $process.Id -ErrorAction SilentlyContinue)) { Start-Sleep 1 }
  if (Test-Path "$output\results.txt") { Get-Content "$output\results.txt" | Write-Host }
  if (-not (Test-Path "$output\code.txt")) { throw 'The tests of the new user have no end.' }
  [int] (Get-Content "$output\code.txt")
}

Write-Host "Windows: $((Get-CimInstance Win32_OperatingSystem).Version)"
Install-All

Write-Host '', '==== With administrator rights ===='
Invoke-Test
Write-Host '', '==== Without administrator rights ===='
$codeOfUser = Invoke-TestAsUser
if (-not $complete) {
  Write-Host 'FAIL  A program for the tests is missing. See the messages at the start.'
  exit 1
}
if ($failed -or $codeOfUser -ne 0) {
  Write-Host "FAIL  A test failed with administrator rights: $failed, and without them: $($codeOfUser -ne 0)."
  exit 1
}
exit 0
