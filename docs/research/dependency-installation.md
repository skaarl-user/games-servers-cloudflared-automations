# Installation methods for the add-on dependencies

Date: 2026-12-28. This document is research, not a decision.
The tables come from two screenshots that the owner supplied. They are a start point only.

> [!WARNING]
> Nobody confirmed the commands in these tables. Confirm each command in the vendor documentation before you use it.

## Cloudflared on Windows 11

| Method | Command or source |
|---|---|
| `winget` | `winget install --id Cloudflare.cloudflared` |
| Chocolatey | `choco install cloudflared` |
| Scoop | `scoop install cloudflared` |
| Program file | `cloudflared-windows-amd64.exe` or `cloudflared-windows-386.exe` from the GitHub releases |
| Windows Installer | `cloudflared-windows-amd64.msi` or `cloudflared-windows-386.msi` from the GitHub releases |
| Container | `docker run cloudflare/cloudflared:latest tunnel --no-autoupdate run --token <TOKEN>` |
| Source code | `make cloudflared`, which needs Go |

The screenshot says that `cloudflared` does not update itself on Windows. It gives `winget upgrade --id Cloudflare.cloudflared`.
Cloudflare supports only the versions from the last year [1]. The software must thus update this dependency.

## Tailscale on Windows 11

| Method | Command or source |
|---|---|
| `winget` | `winget install -e --id Tailscale.Tailscale` |
| Program file | The installer from `tailscale.com`, or `tailscale-setup-full-*.exe` from `pkgs.tailscale.com` |
| Windows Installer | `tailscale-setup-*-amd64.msi`, `-arm64.msi`, or `-x86.msi` |
| Chocolatey | `choco install tailscale` |
| Scoop | `scoop install tailscale` |
| Container | `docker run tailscale/tailscale` |
| Source code | `go build` |

The screenshot says that Tailscale updates itself, and that its installation needs administrator rights.

## Errors in the screenshots

- `TS_NETWORKDEVICES="hide"` hides the "Network Devices" menu in the client. It does not hide a network adapter [2].
- Homebrew does not operate natively on Windows. It operates in WSL.
- For ARM64, the screenshot selects the `arm64` file. The Tailscale documentation selects the `x86` file [2]. Examine this difference.
- The PowerShell methods run a downloaded file without a check. Do not use them in this form.

## Arch Linux

Nobody examined the installation methods for Arch Linux at this time.

## Sources

1. [`cloudflared` README](https://github.com/cloudflare/cloudflared/blob/master/README.md)
2. [Tailscale on Windows with MSI](https://tailscale.com/docs/install/windows/msi)
