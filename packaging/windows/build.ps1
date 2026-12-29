#Requires -Version 7.4
<#
.SYNOPSIS
Builds the programs and the .msi for Windows. rc.yml and release.yml use this script.

.DESCRIPTION
The script writes dist\gsm-VERSION-x86_64.msi. VERSION is the version in the root Cargo.toml.
#>
[CmdletBinding()]
param()

Set-StrictMode -Version Latest
$ErrorActionPreference = 'Stop'
$PSNativeCommandUseErrorActionPreference = $true

$repository = (Resolve-Path "$PSScriptRoot/../..").Path
Set-Location $repository
$target = 'x86_64-pc-windows-msvc'

$metadata = cargo metadata --no-deps --format-version 1 | ConvertFrom-Json
$version = ($metadata.packages | Where-Object name -EQ 'gsm-cli').version
# Windows Installer accepts only the three numbers.
$installerVersion = $version -replace '-rc$', ''

# `cargo auditable` writes the list of dependencies into each program (ADR 0010).
$tools = (New-Item -ItemType Directory -Force "$repository/target/tools").FullName
$archive = "$tools/cargo-auditable.zip"
Invoke-WebRequest -OutFile $archive -Uri ('https://github.com/rust-secure-code/cargo-auditable/' +
  'releases/download/v0.7.8/cargo-auditable-x86_64-pc-windows-msvc.zip')
$hash = (Get-FileHash -Algorithm SHA256 $archive).Hash
if ($hash -ne 'c6c104a0f9d9ca84d907eff894a07ac8d21072fd30b243b989849548da46904f') {
  throw "The checksum of cargo-auditable is not correct: $hash"
}
Expand-Archive -Force $archive $tools
$env:PATH = "$tools$([IO.Path]::PathSeparator)$env:PATH"

cargo auditable build --release --locked --package gsm-cli --package gsmd --package gsm-launcher --target $target

$dist = (New-Item -ItemType Directory -Force "$repository/dist").FullName
$msi = "$dist/gsm-$version-x86_64.msi"
# WiX Toolset 7 stops if nobody accepts its fee agreement. The owner accepted it for this project (ADR 0004).
# If you use this script for a different project, read the agreement first: https://wixtoolset.org/osmf/
$acceptance = '--acceptEula', 'wix7'
dotnet tool restore
dotnet tool run wix -- build "$PSScriptRoot/gsm.wxs" `
  -arch x64 `
  -d "Version=$installerVersion" `
  -d "ProgramDirectory=$repository/target/$target/release" `
  -d "RepositoryDirectory=$repository" `
  -intermediateFolder "$repository/target/wix" `
  -pdbtype none `
  -out $msi `
  @acceptance
# These are the validation rules of Microsoft for .msi files.
dotnet tool run wix -- msi validate $msi @acceptance

Write-Output "Built $msi"
