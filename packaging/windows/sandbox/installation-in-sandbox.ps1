# Installs the real dependencies in Windows Sandbox, and keeps the results in a file on the computer.
# gsm-installation.wsb starts it. The steps are in docs/setup/installation-tests.md.
#
# Smart App Control blocks programs without a signature, and it can be on in the Sandbox.
# Thus, this script turns it off in the Sandbox. On all other computers, it stops before it changes anything.
if ((whoami.exe) -notlike '*\WDAGUtilityAccount' -or $PSScriptRoot -ne 'C:\kit') {
  throw 'This script operates only in Windows Sandbox. It changed nothing.'
}

$results = 'C:\results\results.txt'
Set-ItemProperty HKLM:\SYSTEM\CurrentControlSet\Control\CI\Policy VerifiedAndReputablePolicyState 0 -Type DWord
'' | CiTool.exe --refresh -json | Out-Null
# The directory of the kit is on a different computer. The product uses only files on a drive of its own computer.
Copy-Item -Recurse C:\kit\installers C:\installers
# Smart App Control also limits this PowerShell process. Thus, the tests need a new process.
$tests = {
  $env:GSM_INSTALLERS = 'C:\installers'
  C:\kit\gsm-os-tests.exe final_path
  "Exit code: $LASTEXITCODE"
  C:\kit\gsm-deps-tests.exe --skip installs_from_the_internet --nocapture --test-threads 1
  "Exit code: $LASTEXITCODE"
}
powershell.exe -ExecutionPolicy Bypass -Command $tests *>&1 | Tee-Object $results
'END OF THE TEST' | Tee-Object -Append $results
