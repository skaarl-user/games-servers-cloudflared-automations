# Does the isolation tests in Windows Sandbox, and keeps the results in a file on the computer.
# The test starts the real Minecraft server. Use it only if you accept its agreement: https://aka.ms/MinecraftEULA
# gsm-isolation.wsb starts it. The steps are in docs/setup/isolation-tests.md.
#
# Smart App Control blocks programs without a signature, and it can be on in the Sandbox.
# Thus, this script turns it off in the Sandbox. On all other computers, it stops before it changes anything.
if ((whoami.exe) -notlike '*\WDAGUtilityAccount' -or $PSScriptRoot -ne 'C:\kit') {
  throw 'This script operates only in Windows Sandbox. It changed nothing.'
}

$results = 'C:\results\results.txt'
# If Smart App Control stays on, Windows does not start the test program and shows the cause.
# CiTool cannot show the list of policies in the Sandbox. DeviceGuard shows 0 for off, 1 for evaluation, and 2 for on.
$prepare = {
  $policy = 'HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy'
  $guard = @{ Namespace = 'root\Microsoft\Windows\DeviceGuard'; ClassName = 'Win32_DeviceGuard' }
  "Smart App Control at the start: $((Get-ItemProperty $policy).VerifiedAndReputablePolicyState)"
  "DeviceGuard at the start: $((Get-CimInstance @guard).UsermodeCodeIntegrityPolicyEnforcementStatus)"
  Set-ItemProperty $policy VerifiedAndReputablePolicyState 0 -Type DWord
  '' | CiTool.exe --refresh -json
  "DeviceGuard after the change: $((Get-CimInstance @guard).UsermodeCodeIntegrityPolicyEnforcementStatus)"
}
& $prepare *>&1 | Tee-Object $results
# Smart App Control also limits this PowerShell process. Thus, the tests need a new process.
powershell.exe -ExecutionPolicy Bypass -File C:\kit\test-isolation.ps1 -AcceptMinecraftEula *>&1 | Tee-Object -Append $results
"Exit code: $LASTEXITCODE", 'END OF THE TEST' | Tee-Object -Append $results
