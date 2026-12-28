#Requires -Version 7.4
#Requires -RunAsAdministrator
<#
.SYNOPSIS
Installs the .msi, examines the installed software, and removes it.

.DESCRIPTION
The script stops at the first incorrect result. It compares the version in the file name, the .msi,
and the program. When an update manifest exists, this script must also compare its version.
Use it only on a computer without an installed version of gsm.

.PARAMETER Version
The version that the version check accepted, for example 0.1.0-rc.
#>
[CmdletBinding()]
param([Parameter(Mandatory)][string] $Version)

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$repository = (Resolve-Path "$PSScriptRoot/../..").Path
$directory = "$env:ProgramFiles\gsm"
$program = "$directory\gsm.exe"
$shortcut = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\gsm early test.lnk"
$files = 'gsm.exe', 'LICENSE.txt', 'LICENSE-EXCEPTION.md', 'DISCLAIMER.md'

function Assert([bool] $Condition, [string] $Message) {
  if (-not $Condition) { throw "The .msi test failed: $Message" }
  Write-Output "Correct: $Message"
}

function Invoke-Installer([string] $Action, [string] $Msi) {
  $log = "$repository\target\msiexec$($Action -replace '/', '-').log"
  $process = Start-Process -Wait -PassThru msiexec.exe -ArgumentList $Action, "`"$Msi`"", '/qn', '/norestart', '/l*v', "`"$log`""
  if ($process.ExitCode -ne 0) { Get-Content $log -Tail 80 }
  Assert ($process.ExitCode -eq 0) "msiexec $Action gives the exit code 0"
}

function Get-InstalledProduct {
  @(Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\*' |
      Where-Object { $_.PSObject.Properties['DisplayName'] -and $_.DisplayName -eq 'gsm (early test)' })
}

# The version in the file name.
$packages = @(Get-ChildItem "$repository\dist" -Filter *.msi)
Assert ($packages.Count -eq 1) 'dist contains one .msi'
$msi = $packages[0]
Assert ($msi.Name -eq "gsm-$Version-x86_64.msi") "the file name contains the version $Version"

Assert (-not (Test-Path $directory)) 'gsm is not installed before the test'
Invoke-Installer '/i' $msi.FullName

# The version in the .msi and in the program.
$product = Get-InstalledProduct
Assert ($product.Count -eq 1) 'Windows shows one installed product'
$numbers = $Version -replace '-rc$', ''
Assert ($product[0].DisplayVersion -eq $numbers) "the .msi has the version $numbers"
Assert ((& $program --version) -eq "gsm $Version") "the program reports the version $Version"

foreach ($file in $files) { Assert (Test-Path "$directory\$file") "the directory contains $file" }
Assert (Test-Path $shortcut) 'the start menu contains the shortcut'
$configuration = & $program config show --sources
Assert ($configuration -contains 'dns = "quad9"  # default') 'the program shows the configuration'

# The build rules of ADR 0010, and no separate C runtime.
$bytes = [IO.File]::ReadAllBytes($program)
$optionalHeader = [BitConverter]::ToInt32($bytes, 0x3C) + 24
$flags = [BitConverter]::ToUInt16($bytes, $optionalHeader + 70)
$protections = [ordered]@{ 'high-entropy ASLR' = 0x20; 'ASLR' = 0x40; 'DEP' = 0x100; 'Control Flow Guard' = 0x4000 }
foreach ($name in $protections.Keys) {
  Assert (($flags -band $protections[$name]) -ne 0) "the program uses $name"
}
Assert ([Text.Encoding]::ASCII.GetString($bytes) -notmatch 'VCRUNTIME\d') 'the program does not need a separate C runtime'

Invoke-Installer '/x' $msi.FullName
Assert (-not (Test-Path $directory)) 'the removal deletes the directory'
Assert (-not (Test-Path $shortcut)) 'the removal deletes the shortcut'
Assert ((Get-InstalledProduct).Count -eq 0) 'Windows shows no installed product after the removal'
