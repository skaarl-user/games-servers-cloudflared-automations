# Implementation plan

Status: approved by the owner on 2026-12-28.
This plan divides the [module design](README.md) into sessions and threads.

## Rules for the plan

- Each thread owns its files. Two threads of one session never change the same file.
- A thread that needs the result of a different thread is in a later session.
- The root `Cargo.toml` uses `members = ["crates/*"]`. A new crate thus does not change this list.
- Session 3 writes all known dependencies into `[workspace.dependencies]`. A later thread adds a dependency only with the owner's review.
- `Cargo.lock` is the only shared file. Before a merge, update the branch from `develop` and let Cargo write the lockfile again.

## Overview

| Session | Threads | Result |
|---|---|---|
| 3 | Foundation | Workspace, checks, container, workflows, and a small test `.msi` |
| 4 | Core logic, isolation, network | The base crates, and the proof that the isolation operates on the two systems |
| 5 | Games, dependencies | The software can install the two game servers |
| 6 | Daemon and command line | The first full use, without a GUI |
| 7 | GUI, Cloudflared | The product for a user who is not a coder |
| 8 | Other add-ons, signed updates | All add-ons, and the update library |
| 9 | Windows installation, Arch Linux package, signing script | The first RC for the user |
| 10 | Stable release | The first stable release |

## Session 3: foundation

One thread, because all other work depends on it.

| Files | Contents |
|---|---|
| `Cargo.toml`, `Cargo.lock`, `rust-toolchain.toml`, `clippy.toml`, `deny.toml` | The workspace and its rules |
| `scripts/check.sh` | All checks in one script |
| `scripts/check-version.sh` | The version check |
| `Containerfile` | The development container |
| `.github/workflows/rc.yml`, `.github/workflows/release.yml` | The two workflows. Later sessions add jobs. |
| `crates/gsm-core/src/config/` | The configuration layers |
| `crates/gsm-cli/` | The commands `gsm --version` and `gsm config show --sources` |
| `packaging/windows/` | A small `.msi` that contains only `gsm` |

The small `.msi` is an early test. It shows if Smart App Control blocks our files on the computer of the user.
If it does, the owner can decide about a certificate before we build the full product.
This test is an exception to the order "core first". The owner approved it on 2026-12-28.

## Session 4: base crates

| Thread | Files | Contents |
|---|---|---|
| Core logic | `crates/gsm-core/src/` without `config/` | Game definition format, server states, add-on comparison, and message types |
| Isolation | `crates/gsm-os/`, `crates/gsm-launcher/` | AppContainer, `bubblewrap`, Landlock, job object, relay, isolation tests, private files, and the local protocol |
| Network | `crates/gsm-net/` | HTTP client, Quad9 resolver, and verified downloads |

The settings of each server in `crates/gsm-core/src/config/settings.rs` are only the ones that the ADRs already decided.
Session 6 adds the other settings, and it moves the function that reads the files from `gsm-cli` to a location that the daemon can also use.

Session 3 makes `crates/gsm-core/src/lib.rs` with one line for each planned module. Thus, only the core logic thread changes it later.
**Do not start Session 5 before the isolation tests of [ADR 0011](../adr/0011-game-server-isolation.md) pass on Windows and on Linux.**

- On Linux, the tests operate in the container.
- On Windows, the tests operate in [Windows Sandbox](../setup/isolation-tests.md#windows-sandbox) on the computer of the owner, and then in `rc.yml`.
- Use the real Java 25 and the real Terraria server. The owner accepts the Minecraft agreement before the test with the Minecraft server.
- If a test fails on Windows, stop, and tell the owner the cause and the options.

## Session 5: games and dependencies

| Thread | Files | Contents |
|---|---|---|
| Games | `crates/gsm-games/` | The definitions of Minecraft and Terraria, their sources, and the backups. The two games must pass the isolation tests. |
| Dependencies | `crates/gsm-deps/` | The methods for Java, the XNA Framework, `cloudflared`, and Tailscale |

## Session 6: daemon and command line

One thread: `crates/gsmd/` and `crates/gsm-cli/`.

The crate `gsm-games` needs this work from the daemon:

- Save the list of the installed files after each installation, and verify the files before each start.
- Make a backup before each update. If the backup fails, stop the update.
- Show a clear warning before the installation of a version with `unchecked-allowlist`. The list of the versions must contain the access method.
- Show the Minecraft agreement, and write the approval only after the user gives it.
- Add the messages for the backups to the local protocol.
- Add the game settings, such as the number of players and the difficulty. The software replaces `server.properties` before each start.
- Set the memory limit of the isolation higher than the `-Xmx` value of Java.
- Delete the leftover downloads at the start of the daemon.
- Find the character encoding of the console output of Java on Windows.

The session is complete when a person can install, start, use, stop, and update the two servers from the command line.
Test this in the container. The owner tests it on Windows with a build from `rc.yml`.

## Session 7: GUI and Cloudflared

| Thread | Files | Contents |
|---|---|---|
| GUI | `crates/gsm-gui/` | Server list, setup, status, log, and settings |
| Cloudflared | `crates/gsm-addons/src/` and its `cloudflared.rs`, `crates/gsmd/src/addons.rs` | The add-on interface, "Server Manager only" mode, and Cloudflared |

## Session 8: other add-ons and signed updates

| Thread | Files | Contents |
|---|---|---|
| Other add-ons | `tailscale.rs`, `upnp.rs`, `port_forwarding.rs`, and `dmz.rs` in `crates/gsm-addons/src/` | The four other add-ons |
| Signed updates | `crates/gsm-update/`, `crates/gsmd/src/updates.rs` | TUF, update channels, and the check at each start |

## Session 9: installation

| Thread | Files | Contents |
|---|---|---|
| Windows installation | `packaging/windows/`, `crates/gsm-helper/` | The full `.msi`, the helper, and the restoration |
| Arch Linux package | `packaging/arch/` | The binary package |
| Signing script | `scripts/sign-release.ps1`, `docs/security/release-signing.md`, `docs/security/yubikey.md` | The procedure for the owner. The lost-key procedure must agree with [ADR 0003](../adr/0003-signed-updates.md). |

After this session, publish the first RC with signed updates. Then publish a second RC to test the update.
The small `.msi` from Session 3 does not contain the updater. The user removes it before this RC.

## Session 10: stable release

- The owner sets up the second YubiKey, and moves the root role to it.
- Complete the full pipeline in `release.yml`.
- Do the isolation tests again with the stable build, on the two systems.
- Check the software against the applicable chapters of OWASP ASVS.
- Write the user guide.
- Test the lost-key procedure with test keys.

## Decisions that the owner must make before a session

| Decision | Before |
|---|---|
| The fee agreement of WiX Toolset 7 | Session 3 |
| The product name | Session 7. The name is in the paths, the installer, and the package. |
| The new branch `updates` | Session 8 |
| A certificate, if Smart App Control blocks the `.msi` | Session 9 |
