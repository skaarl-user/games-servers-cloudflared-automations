# 0005: Packages and updates on Arch Linux

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

- The packages must be compatible with `pacman`, `yay`, and `paru`.
- Our updater and `pacman` must not replace the same files.
- `yay` and `paru` get packages from the Arch User Repository (AUR).
- The AUR is closed because of malware attacks in 2026. On 2026-12-22, there was no date for its opening [1][2].

## Options

| Option | Advantages | Disadvantages |
|---|---|---|
| Our updater replaces the files | The same operation as on Windows | `pacman` finds changed files. The two programs disagree about the version. |
| `pacman` replaces the files, and our software only gives information | One owner for each file. This is the normal procedure on Arch Linux. | The user must start the update |
| Our own `pacman` repository | `pacman -Syu` also updates our software | It needs a permanent PGP key and more work for each release |

## Decision

`pacman` owns all program files on Linux. Our software never changes them.

- Each release contains a binary package: `<product>-<version>-1-x86_64.pkg.tar.zst`.
- The software verifies the signed metadata and downloads the package, as [ADR 0003](0003-signed-updates.md) specifies.
- Then it shows the command `sudo pacman -U <file>`. It does not start this command itself.
- The Linux build does not contain the installation part of the updater.
- At each start, the software verifies its program files, the same as on Windows.
- The package needs `bubblewrap` for the isolation of the game servers ([ADR 0011](0011-game-server-isolation.md)).
- The package lists `cloudflared`, `tailscale`, and `jre25-openjdk-headless` as optional dependencies.
- `pacman` cannot ask questions during an installation. Thus, the software asks for the add-ons at the first start.

When the AUR opens, publish a `-bin` package there. It uses the same binary package from the release.
Its `PKGBUILD` contains the SHA-256 hash, and it verifies the release signature with `openssl`.

## Effects

- In the first release, `yay -U <file>` and `paru -U <file>` can install the package. A search in the AUR does not find it.
- To restore an earlier version, the user starts `pacman -U` with the earlier package.
- The first installation has no protection from our software. The documentation gives an `openssl` command to verify the package.
- A person who builds the software from the source code gets a development build. It shows this status and does not update itself.
- An attacker who controls an AUR account could publish a changed package. Our signature does not prevent this.

## Sources

1. [AUR incident, Arch Linux](https://archlinux.org/news/active-aur-malicious-packages-incident/)
2. [AUR stays closed, 2026-12-22](https://fosswire.org/news/arch-linux-aur-remains-closed-indefinitely-following-malware). This is not vendor documentation.
