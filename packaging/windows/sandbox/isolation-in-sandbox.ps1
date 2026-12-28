# Does the isolation tests in Windows Sandbox, and keeps the results in a file on the computer.
# gsm-isolation.wsb starts it. The steps are in docs/setup/isolation-tests.md.
$results = 'C:\results\results.txt'
try {
  C:\kit\test-isolation.ps1 *>&1 | Tee-Object $results
} catch {
  "FAIL  $_" | Tee-Object -Append $results
}
'END OF THE TEST' | Tee-Object -Append $results
