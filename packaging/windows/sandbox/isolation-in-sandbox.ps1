# Starts the isolation tests in a window that stays open, and keeps the results in a file.
# The steps are in docs/setup/isolation-tests.md.
$test = 'C:\kit\test-isolation.ps1 *>&1 | Tee-Object C:\results\results.txt; Write-Host "END OF THE TEST"'
Start-Process powershell.exe -ArgumentList '-NoExit', '-ExecutionPolicy', 'Bypass', '-Command', $test
