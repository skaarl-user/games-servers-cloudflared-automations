#Requires -Version 7.4
<#
.SYNOPSIS
Builds the test programs for Windows. rc.yml and release.yml use this script after build.ps1.

.DESCRIPTION
The script uses the compiled dependencies of build.ps1 again. The other jobs do not compile.
It replaces gsm-launcher.exe in the target directory with a version for tests. Thus, start it after the .msi exists.

It writes these directories:
- target\test-programs\isolation: the programs for test-isolation.ps1
- target\test-programs\installation: gsm-deps-tests.exe, which installs real programs
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$repository = (Resolve-Path "$PSScriptRoot/../..").Path
Set-Location $repository
$target = 'x86_64-pc-windows-msvc'
$isolation = (New-Item -ItemType Directory -Force "$repository/target/test-programs/isolation").FullName
$installation = (New-Item -ItemType Directory -Force "$repository/target/test-programs/installation").FullName

cargo build --release --locked --package gsm-launcher --features isolation-test --target $target
Copy-Item "$repository/target/$target/release/gsm-launcher.exe" $isolation
Copy-Item "$repository/target/$target/release/gsm-isolation-test.exe" $isolation

# The unit tests keep the additional checks of a debug build.
$messages = cargo test --no-run --locked --package gsm-os --package gsm-games --package gsm-deps `
  --features gsm-deps/installation-test --target $target --message-format json-render-diagnostics
$programs = @($messages | ConvertFrom-Json | Where-Object {
    $_.reason -eq 'compiler-artifact' -and $_.profile.test -and $_.executable
  })
$destinations = [ordered]@{ gsm_os = $isolation; gsm_games = $isolation; gsm_deps = $installation }
foreach ($name in $destinations.Keys) {
  $program = @($programs | Where-Object { $_.target.name -eq $name })
  if ($program.Count -ne 1) { throw "There must be one test program of $name. There are $($program.Count)." }
  Copy-Item $program[0].executable "$($destinations[$name])/$($name -replace '_', '-')-tests.exe"
}
# A new test program must not stay without a start.
if ($programs.Count -ne $destinations.Count) { throw "This script does not know all test programs: $($programs.target.name)" }
