<#
.SYNOPSIS
Tests the .msi in Windows Sandbox, with Smart App Control on and off.

.DESCRIPTION
The script operates only in Windows Sandbox. On all other computers, it stops before it changes anything.
Windows Sandbox deletes all changes when it closes. The steps are in docs/setup/sandbox-test.md.

The script uses Windows PowerShell 5.1, because Windows Sandbox does not contain a newer version.
It uses only commands and basic types, because Smart App Control can limit PowerShell.
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'

# Only Windows Sandbox uses this account. On other computers, Windows keeps this account disabled.
# The .wsb file always maps the kit to this directory.
if ((whoami.exe) -notlike '*\WDAGUtilityAccount' -or $PSScriptRoot -ne 'C:\kit') {
  throw 'This script operates only in Windows Sandbox. It changed nothing.'
}

$directory = "$env:ProgramFiles\gsm"
$shortcut = "$env:ProgramData\Microsoft\Windows\Start Menu\Programs\gsm early test.lnk"

$policyKey = 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy'
$policyValue = 'VerifiedAndReputablePolicyState'

# This is the state that Windows applies to programs. The registry shows only the state that somebody requested.
# CiTool cannot list the policies in Windows Sandbox. It gives the error 0x80073BC3, "system device not found".
function Get-ControlState {
  try {
    $guard = Get-CimInstance -Namespace root\Microsoft\Windows\DeviceGuard -ClassName Win32_DeviceGuard
    switch ($guard.UsermodeCodeIntegrityPolicyEnforcementStatus) {
      0 { 'Off' }
      1 { 'Evaluation' }
      2 { 'On' }
      default { 'Not known' }
    }
  } catch { 'Not known' }
}

function Set-ControlState([string] $State) {
  $value = @{ Off = 0; On = 1 }[$State]
  Set-ItemProperty $policyKey $policyValue $value -Type DWord
  $answer = '' | CiTool.exe --refresh -json | Out-String
  if ($answer -notmatch '"OperationResult"\s*:\s*0\b') { throw "CiTool did not apply the state: $($answer.Trim())" }
}

# Windows Installer gives 1625 when a policy of Windows forbids the installation.
function Invoke-Installer([string] $Action) {
  $process = Start-Process -Wait -PassThru msiexec.exe -ArgumentList $Action, "`"$msi`"", '/qn', '/norestart'
  switch ($process.ExitCode) {
    0 { 'OK' }
    1625 { 'BLOCKED (code 1625)' }
    default { "FAILED (code $_)" }
  }
}

# Windows gives one of these codes when Smart App Control or a different application control policy forbids a program:
# 4551 is the general code. The other codes give the cause, for example 4559 when the cloud service is not available.
$blockCodes = 4551, 4556, 4557, 4558, 4559, 4580, 4581, 4582
function Invoke-Program([string] $Name, [string[]] $Options, [int] $Code, [string] $Expected) {
  if (-not (Test-Path "$directory\$Name")) { return "NOT KNOWN ($Name is not installed)" }
  # A program can write its message into the error output. This must not stop the function.
  $ErrorActionPreference = 'Continue'
  try { $output = @('' | & "$directory\$Name" @Options 2>&1 | ForEach-Object { "$_" }) -join ' ' } catch {
    $cause = $_.Exception
    while ($cause.InnerException) { $cause = $cause.InnerException }
    $native = $cause.PSObject.Properties['NativeErrorCode']
    if ($native -and $blockCodes -contains $native.Value) { return "BLOCKED (code $($native.Value))" }
    return "FAILED ($($cause.Message))"
  }
  if ($LASTEXITCODE -eq $Code -and $output -match $Expected) { 'OK' } else { "FAILED (code $LASTEXITCODE) $output" }
}

# Each program has a safe start. The daemon ends after ten seconds without a client.
# The launcher needs a task from the daemon. Without this task, it shows an error and ends.
function Show-Programs([string] $Requested) {
  Show-Result 'Start of gsm' $Requested { Invoke-Program 'gsm.exe' '--version' 0 '^gsm \d' }
  Show-Result 'Start of gsmd' $Requested { Invoke-Program 'gsmd.exe' @() 0 '^$' }
  Show-Result 'Start of gsm-launcher' $Requested { Invoke-Program 'gsm-launcher.exe' @() 1 'only the daemon can start this program' }
}

function Remove-Product {
  $result = Invoke-Installer '/x'
  if ($result -eq 'OK' -and ((Test-Path $directory) -or (Test-Path $shortcut))) { 'FAILED (some files are still there)' }
  else { $result }
}

# A test without a result must not look like a correct test. Each line shows the actual state of Smart App Control.
function Show-Result([string] $Name, [string] $Requested, [scriptblock] $Test) {
  $state = 'Not known'
  try {
    Set-ControlState $Requested
    $state = Get-ControlState
    $result = & $Test
    # Without the state On, only a blocked program is a proof.
    if ($Requested -eq 'On' -and $state -ne 'On' -and $result -notlike 'BLOCKED*') {
      $result = "NOT KNOWN ($result, but the state is not On)"
    }
  } catch { $result = "NOT KNOWN ($($_.Exception.Message))" }
  Write-Output ($format -f $Name, $state, $result)
}

$packages = @(Get-ChildItem C:\kit -Filter *.msi)
if ($packages.Count -ne 1) { throw "The kit must contain one .msi. It contains $($packages.Count)." }
$msi = "$env:TEMP\$($packages[0].Name)"
Copy-Item $packages[0].FullName $msi
# A browser adds this mark to a downloaded file. Thus, the test is the same as for the user.
Set-Content $msi -Stream Zone.Identifier -Value '[ZoneTransfer]', 'ZoneId=3'

Write-Output 'The test can continue for some minutes. Wait for the line "END OF THE TEST".', ''
Write-Output "File:     $($packages[0].Name)"
Write-Output "SHA-256:  $((Get-FileHash -Algorithm SHA256 $msi).Hash)"
Write-Output "Windows:  $((Get-CimInstance Win32_OperatingSystem).Version)"
$requested = (Get-ItemProperty $policyKey).$policyValue
Write-Output "Smart App Control at the start: $(Get-ControlState) (value in the registry: $requested)", ''

$format = '{0,-21} {1,-18} {2}'
Write-Output ($format -f 'Test', 'Smart App Control', 'Result')
Show-Result 'Installation' On { Invoke-Installer '/i' }
# The subsequent tests start without the product.
if (Test-Path $directory) { Show-Result 'Removal' Off { Remove-Product } }
Show-Result 'Installation' Off { Invoke-Installer '/i' }
Show-Programs Off
Show-Programs On
Show-Result 'Removal' Off { Remove-Product }

# Smart App Control needs the internet to ask its cloud service. Windows needs some time to find the internet.
# Thus, the script shows this state at the end.
$internet = try {
  $connections = @(Get-NetConnectionProfile | ForEach-Object { $_.IPv4Connectivity; $_.IPv6Connectivity })
  if ($connections -contains 'Internet') { 'Yes' } else { 'No' }
} catch { "Not known ($($_.Exception.Message))" }
Write-Output '', "Internet: $internet", '', 'END OF THE TEST'
