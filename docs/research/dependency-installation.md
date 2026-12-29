# Installation methods for the dependencies

Date: 2026-12-29. This document gives the facts for the crate `gsm-deps`.
We confirmed each command in the documentation or the source code of its vendor. "Test" shows what we saw ourselves.

The first version came from two screenshots of the owner. See [the errors in the screenshots](#errors-in-the-screenshots).

## Methods in the first release

| Method | System | It gets the file from | It verifies |
|---|---|---|---|
| `winget` (recommended) | Windows 11 | The publisher, through the list of Microsoft [1] | The checksum in the list |
| Direct download | Windows 11 | The publisher | The published checksum. Our software verifies it. |
| `pacman` | Arch Linux | Arch Linux | The signature of the package |

On Arch Linux, the software shows the command, and the user types it ([ADR 0005](../adr/0005-arch-linux-packages.md)).

### Methods that the software does not offer

| Method | Reason |
|---|---|
| Chocolatey, Scoop | Other persons than the publisher maintain these packages. Scoop installs into the directory of the user, which an isolated game server cannot read. |
| Docker | A container needs a different network configuration to reach a server that listens only on this computer. A game server cannot use Java in a container. |
| Homebrew | It does not operate natively on Windows |
| Program file without an installer | It has no update method, and it stays in a directory that each program of the user can change |
| Source code | It needs development tools |

If a user already installed `cloudflared` with one of these methods, the software does not find it.
The user must then install it with a method of the first table.

## `winget`

The software starts these commands. We read the source code of `winget` [2].

```text
winget show --versions --id <ID> --exact --source winget --disable-interactivity
winget install --id <ID> --exact --source winget --disable-interactivity --installer-type wix
```

- `--installer-type wix` is necessary for `cloudflared`. If not, `winget` can select a portable file for one user only.
- `--disable-interactivity` stops the questions of `winget`. It does not stop the question of Windows for administrator rights.
- If the package is there, `install` updates it. If there is no newer version, the code is `0x8A15002B` [3].
- The output of `show --versions` is a title in the language of the user, a line of `-`, and one version in each line.
- The software does not use `--accept-package-agreements`. It never accepts an agreement for the user.
- `winget` downloads the file itself. Thus, it does not use our private DNS.

| Dependency | ID | More options |
|---|---|---|
| Java | `EclipseAdoptium.Temurin.<version>.JRE` | `--override "/passive /norestart ADDLOCAL=FeatureMain"` |
| XNA Framework | `Microsoft.XNARedist` | `--interactive` |
| `cloudflared` | `Cloudflare.cloudflared` | None |
| Tailscale | `Tailscale.Tailscale` | None |

## Direct download

| Dependency | List of versions | Checksum | Name in the signature |
|---|---|---|---|
| Java | `https://api.adoptium.net/v3/assets/latest/<version>/hotspot` [4] | In the list | Eclipse Foundation |
| XNA Framework | None. The file does not change. | In the list of `winget` [5] | Microsoft Corporation |
| `cloudflared` | The latest release of `cloudflare/cloudflared` on GitHub | In the text of the release | Cloudflare, Inc. |
| Tailscale | `https://pkgs.tailscale.com/stable/?mode=json` | `<file>.sha256` on the same server | Tailscale Inc. |

- The four files are Windows Installer files, and they contain all their data. They get no other file during the installation.
- Our software starts `msiexec /i <file> /passive /norestart`. The user sees the progress.
- For the XNA Framework, the user sees all windows, because this installer shows a license.
- Windows shows the name in the signature when it asks for administrator rights. The software shows the same name before.
- Windows Installer reads the file again after this question. Thus, the software keeps the file open, so that no program can change it.
  Microsoft documents that Windows then also refuses to rename the directories of this file [6].

## Java

| Fact | Windows (Eclipse Temurin) | Arch Linux |
|---|---|---|
| Location | `C:\Program Files\Eclipse Adoptium\<name with the version>\bin\java.exe` | `/usr/lib/jvm/java-<version>-openjdk/bin/java`. Java 8 uses `jre/bin/java`. |
| How to read the version | The file `release` | The name of the directory |
| Package | See above | `extra/jre<version>-openjdk-headless` |

- The game selects the major version. Minecraft uses Java 8, 17, 21, and 25. The sources have no Java 16.
- An isolated game server can read `C:\Program Files`, but not the directories of the user. Thus, the software uses only Java from this location.
- `ADDLOCAL=FeatureMain` installs only Java. The other features change `PATH` and `JAVA_HOME`, and open `.jar` files with Java [7].

## XNA Framework

The Terraria server for Windows needs .NET Framework 4 and the XNA Framework 4.0 of Microsoft [8].
The server archive 1.4.6.2 refers to `Microsoft.Xna.Framework`, but it does not contain it. If the game is on the computer, the XNA Framework is there also.

- The software looks for `Microsoft.Xna.Framework.dll` in the global directory of .NET (`C:\Windows\Microsoft.NET\assembly\GAC_32`).
- The Linux server contains its own replacement. It needs no installation.

## `cloudflared` and Tailscale

| Fact | `cloudflared` | Tailscale |
|---|---|---|
| Location on Windows | `C:\Program Files (x86)\cloudflared`, also for 64 bits | `C:\Program Files\Tailscale` |
| Command on Arch Linux | `sudo pacman -S extra/cloudflared` | `sudo pacman -S extra/tailscale && sudo systemctl enable --now tailscaled` |
| Updates | It does not update itself on Windows [9]. Cloudflare supports only the versions from the last year [9]. | It can update itself on Windows, but not on Arch Linux [10] |

## Tests

| Computer | Test | Result |
|---|---|---|
| Arch Linux container | `pacman -Si`, the installation, the search, and the start of all six packages | Correct |
| Windows Server 2025 on GitHub [12] | Java 8, 17, 21, and 25, `cloudflared`, and Tailscale. Each one with `winget` and with the direct download. | Correct. The software found and started each program. |
| Windows Server 2025 on GitHub [12] | The versions, the names, and the checksums in the real lists of all publishers | Correct, also for the XNA Framework |
| Windows Server 2025 on GitHub [12] | Change, move, or delete the verified file, rename its directory, and change a link to it | Windows refused each change. A changed link had no effect. |

These parts are not tested:

- The installation of the XNA Framework with our code, because a person must accept its license. Its location comes from the data in its installer.
- All installers on Windows 11, and `winget` in a language that is not English.
- The answer **No** to the question for administrator rights.

The [installation tests](../setup/installation-tests.md) in Windows Sandbox can show the first item.

## Errors in the screenshots

- `TS_NETWORKDEVICES="hide"` hides the "Network Devices" menu in the client. It does not hide a network adapter [11].
- Homebrew does not operate natively on Windows. It operates in WSL.
- For ARM64, the screenshot selects the `arm64` file. The Tailscale documentation selects the `x86` file [11]. The first release supports only 64-bit x86 computers.
- The PowerShell methods run a downloaded file without a check. The software does not use them.

## Sources

1. [`winget-pkgs`, Microsoft](https://github.com/microsoft/winget-pkgs)
2. [`winget-cli`, Microsoft](https://github.com/microsoft/winget-cli), and the [`install` command](https://learn.microsoft.com/windows/package-manager/winget/install)
3. [Return codes of `winget`](https://github.com/microsoft/winget-cli/blob/master/doc/windows/package-manager/winget/returnCodes.md)
4. [Adoptium API](https://api.adoptium.net/q/swagger-ui/)
5. [`Microsoft.XNARedist` in `winget-pkgs`](https://github.com/microsoft/winget-pkgs/tree/master/manifests/m/Microsoft/XNARedist)
6. [`FILE_RENAME_INFORMATION`, Microsoft](https://learn.microsoft.com/windows-hardware/drivers/ddi/ntifs/ns-ntifs-_file_rename_information)
7. [Installation on Windows, Adoptium](https://adoptium.net/installation/windows/)
8. [Terraria dedicated server, Terraria Wiki](https://terraria.wiki.gg/wiki/Dedicated_Server). This is not vendor documentation.
9. [`cloudflared` README](https://github.com/cloudflare/cloudflared/blob/master/README.md), and [updates of `cloudflared`](https://developers.cloudflare.com/cloudflare-one/networks/connectors/cloudflare-tunnel/downloads/update-cloudflared/)
10. [Update Tailscale](https://tailscale.com/docs/features/client/update)
11. [Tailscale on Windows with MSI](https://tailscale.com/docs/install/windows/msi)
12. [`rc.yml` run of 2026-12-29](https://github.com/skaarl-user/games-servers-cloudflared-automations/actions/runs/52450531804), jobs "Installation tests on Windows" and "Isolation tests on Windows"
