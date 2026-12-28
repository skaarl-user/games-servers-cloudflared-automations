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

The official `extra` repository contains these packages [3][4][5]:

| Dependency | Command |
|---|---|
| `cloudflared` | `sudo pacman -S cloudflared` |
| Tailscale | `sudo pacman -S tailscale` |
| Java 25 for Minecraft | `sudo pacman -S jre25-openjdk-headless` |

`pacman` verifies the package signatures. The AUR is not necessary for these dependencies.

## Java on Windows 11

Minecraft 26.4 needs Java 25. Nobody tested these methods:

| Method | Command or source |
|---|---|
| `winget` | `winget install --id EclipseAdoptium.Temurin.25.JRE` |
| Archive | The Adoptium download service. It supplies SHA-256 checksums and GPG signatures [6]. |

## XNA Framework on Windows 11

The Terraria server for Windows needs .NET Framework 4 and the XNA Framework 4.0 of Microsoft [7].
We examined the server archive 1.4.6.2. The program refers to `Microsoft.Xna.Framework`, but the archive does not contain it.

- If the Terraria game is on the computer, the XNA Framework is there also [7].
- If the game is not there, the user must install it. Nobody tested these methods:

| Method | Command or source |
|---|---|
| `winget` | `winget install --id Microsoft.XNARedist` [8] |
| Windows Installer | `xnafx40_redist.msi` from the Microsoft Download Center [9] |

The Linux server contains its own replacement for the XNA Framework. It needs no installation.

## Sources

1. [`cloudflared` README](https://github.com/cloudflare/cloudflared/blob/master/README.md)
2. [Tailscale on Windows with MSI](https://tailscale.com/docs/install/windows/msi)
3. [`cloudflared`, Arch Linux](https://archlinux.org/packages/extra/x86_64/cloudflared/)
4. [Tailscale, Arch Linux](https://www.archlinux.org/packages/extra/x86_64/tailscale)
5. [`jre25-openjdk-headless`, Arch Linux](https://archlinux.org/packages/extra/x86_64/jre25-openjdk-headless/)
6. [GPG verification, Adoptium](https://adoptium.net/installation/gpg-verification/)
7. [Terraria dedicated server, Terraria Wiki](https://terraria.wiki.gg/wiki/Dedicated_Server). This is not vendor documentation.
8. [`Microsoft.XNARedist`, winstall](https://winstall.app/apps/Microsoft.XNARedist). This is not vendor documentation.
9. [XNA Framework Redistributable 4.0 Refresh, Microsoft](https://www.microsoft.com/en-us/download/details.aspx?id=27598)
