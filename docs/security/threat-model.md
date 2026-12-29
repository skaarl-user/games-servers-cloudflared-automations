# Threat model

Status: approved by the owner on 2026-12-28.
The decisions are in the [ADRs](../adr/README.md). This document shows which threat each decision controls.

## What we protect

| Item | Why it is important |
|---|---|
| The computer and the files of the user | A hacked server or a changed update can take all of them |
| The administrator rights | They give full control of the computer |
| The worlds | A lost world is lost work |
| Passwords and the Cloudflare token | They permit access to the server or to the account |
| The release keys | They approve the software for all users |

## Attackers

| Attacker | What the attacker can do |
|---|---|
| Network attacker | Reads, changes, and stops all network traffic |
| GitHub attacker | Controls the repository, the releases, and GitHub Actions |
| Hostile player | Sends any data to an open game server |
| Supplier attacker | Changes a dependency, a game server, or an add-on program |
| Local program | Operates as the same user, without administrator rights |
| Other user | Has a different account on the same computer |
| Thief | Has one YubiKey of the owner, possibly with its PIN |

These attackers are out of scope:

- **An attacker with administrator rights.** This attacker can change our programs and their checks. No check in our software can stop this attacker.
- An attacker who controls the operating system, the hardware, or Windows Installer.
- An attacker who forces the owner to sign a release.

## Trust boundaries

```mermaid
flowchart LR
    player([Player])
    internet([GitHub, Quad9, Mojang, Terraria])
    subgraph computer [Computer of the user]
        subgraph user [Rights of the user]
            gui[gsm-gui]
            cli[gsm]
            daemon[gsmd]
            addon[Add-on program]
        end
        subgraph limited [Isolation]
            launcher[gsm-launcher]
            server[Game server]
        end
        subgraph admin [Administrator rights, Windows only]
            helper[gsm-helper]
        end
    end
    gui -- local protocol --> daemon
    cli -- local protocol --> daemon
    daemon -- HTTPS --> internet
    daemon -- private pipe --> launcher
    launcher -- local TCP --> server
    server -- console --> daemon
    daemon -- starts --> addon
    player -- game traffic --> addon
    addon -- game traffic --> daemon
    daemon -- one task, after approval --> helper
```

Each arrow that enters a different box is a trust boundary. The receiver must validate all data.
We assume that a stranger controls the game server and all files in its directory.

## Threats and measures

### Updates and installation

| Threat | Attacker | Measures | Remaining risk |
|---|---|---|---|
| A changed update | Network, GitHub | Release signature, hash, and size check ([0003](../adr/0003-signed-updates.md)) | The owner signs a changed build. See below. |
| An old version with a known defect | Network, GitHub | TUF version numbers. The software accepts only a higher version. | None that we know |
| No updates arrive (freeze) | Network, GitHub | The metadata expires after 90 days, and the user gets an alert | A delay of a maximum of 90 days |
| Files of two different releases | Network, GitHub | The snapshot role of TUF | None that we know |
| A revoked key signs again | GitHub, thief | The updater starts from the newest root that it verified | A computer that never saw the new root |
| A thief removes the good key | Thief | Only the spare key can change the keys | The thief has the spare key and its PIN |
| A local program changes the update files | Local program | The helper verifies its own copy in a protected directory ([0004](../adr/0004-windows-installation.md)) | None that we know |
| A changed first `.msi` | GitHub | The direct link comes from the owner through a trusted channel | Our software is not there yet. An Authenticode signature would help. |
| A changed program file | Local program | `Program Files` is protected. Each start verifies the files. | An attacker with administrator rights |
| A changed installer of a dependency | Network, supplier | A published checksum. The address must be in the fixed location of the publisher ([0007](../adr/0007-network-add-ons.md#dependencies)). | An attacker who controls the account of the publisher. Windows then shows a different name in the signature, or none. |
| A local program changes an installer after its check | Local program | The software keeps the verified file open, and Windows then refuses each change. The path contains no links. | The program can ask the user for administrator rights itself |
| A changed build in GitHub Actions | GitHub | The script shows the commit and verifies the GitHub attestation. The owner examines the changes. | The build computer itself. See below. |

**The build computer is the largest remaining risk.** The owner cannot see if GitHub built the files from the correct source code.
A second build on a different computer would show this, if the two builds give equal files. We do not require this in the first release.

### Game servers and players

| Threat | Attacker | Measures | Remaining risk |
|---|---|---|---|
| A hacked game server reads the files of the user | Hostile player | Isolation from the first build, without a setting to disable it. A check before each start ([0011](../adr/0011-game-server-isolation.md)). | A defect in the operating system |
| A hacked game server uses a different program or the daemon as its tool | Hostile player | No access to other programs, sockets, and `localhost`. The daemon does not follow links in the server directory. | A defect in the daemon |
| A hacked game server reads the clipboard, the screen, or the keys | Hostile player | A hidden desktop, and limits for the user interface ([0011](../adr/0011-game-server-isolation.md#desktop-of-the-user-on-windows)). On Linux, no access to the sockets of the desktop. | A defect in the operating system |
| A hacked game server sends private data of the user to its players | Hostile player | No access to the files. An environment without data of the user, and a neutral computer name. | On Windows, it can ask for the name of the computer and of the user |
| A hacked game server attacks the local network | Hostile player | No network for Terraria. Only outgoing `https` connections for Minecraft. | Minecraft can possibly connect to other devices. See [0011](../adr/0011-game-server-isolation.md#remaining-risks). |
| A hacked game server destroys the world | Hostile player | The backups are outside the isolation | The changes since the last backup |
| A stranger joins the server | Hostile player | Allowlist or a strong random password. The server listens only on this computer by default. | A player gives the password to a stranger |
| A stranger uses the name of a permitted player | Hostile player | Minecraft examines the accounts with Mojang | Minecraft 1.2.5 to 1.6.4 cannot do this. The software shows a warning before the installation ([0006](../adr/0006-game-servers-as-data.md#old-versions-of-minecraft)). |
| A text in the log starts a program (Log4Shell) | Hostile player | A [version rule](../architecture/game-definitions.md#version-rules) for each affected Minecraft version. The isolation limits the damage. | Other defects in old game versions, because nobody corrects them |
| Harmful text in a log or a player name | Hostile player | Limit the length. Remove control characters. Show it only as text. | A defect in the text functions of the GUI |
| Too much traffic or memory use | Hostile player | Memory limit. A limited log size. | A stranger can stop the server |
| A changed server file | Supplier, network | Hash check before each installation ([0006](../adr/0006-game-servers-as-data.md)) | Mojang supplies only a SHA-1 hash |
| A hacked game server changes its own program for the next start | Hostile player | SHA-256 hashes outside the isolation, and a check before each start | Other files in the server directory, such as the settings that the software does not write |
| A world with links or a very large size enters a backup | Hostile player | Do not follow links. Limit the size and the number of files. A failure keeps the old backups. | The world itself can contain hostile data |
| A changed backup writes files outside the world | Local program | Accept only the locations of the world. Write the files into a new directory first. | A very large backup can fill the disk |
| A damaged world | All | Stop command first. A backup before each server update. Refuse an older server version. A lock stops two servers with the same world. | A power failure. Windows gives only some seconds at its end ([0001](../adr/0001-process-model.md#end-of-the-session)). |

### Local programs and users

| Threat | Attacker | Measures | Remaining risk |
|---|---|---|---|
| Commands to the daemon | Other user | Access only for the same user ([0001](../adr/0001-process-model.md)) | None that we know |
| Commands to the daemon | Local program | The daemon has no more rights than this program | The program can stop a server |
| Use of the helper for other tasks | Local program | Four fixed tasks, a signature check, and the approval of the user | The user approves a window without reading it |
| A different program at the same path | Local program | Full paths in protected directories. No search in `PATH` for the helper. | None that we know |
| Theft of a password or a token | Other user | Private files. Never in a log, a configuration file, or a command line. | A program of the same user can read them |

### Network and privacy

| Threat | Attacker | Measures | Remaining risk |
|---|---|---|---|
| False DNS answers | Network | Quad9 through HTTPS, without a silent change ([0009](../adr/0009-http-and-dns.md)) | The user disables it. Certificates still protect the requests. |
| A server sends our requests to a device in the local network | Network, supplier | Only HTTPS, host names, and public addresses, also after a redirect ([0009](../adr/0009-http-and-dns.md)) | None that we know |
| An open port stays after the game | Network | The daemon removes its UPnP mappings. A lease ends them after a failure ([0007](../adr/0007-network-add-ons.md)). | A router that ignores the lease time |
| DMZ opens all ports | Network | Instructions and a warning only | The user does it nevertheless |
| Loss of private data | All | No telemetry. Diagnostic files stay on the computer. | The user shares a log. It can contain addresses of players. Windows examines certificates with its own DNS settings. |

### Source code and dependencies

| Threat | Attacker | Measures | Remaining risk |
|---|---|---|---|
| A harmful dependency | Supplier | Few crates, a lockfile, `cargo-deny`, `cargo-audit`, and the review of the owner | A new attack that nobody found yet |
| A memory defect in `unsafe` code | Hostile player, supplier | One crate for `unsafe` code. Separate programs with few rights ([0010](../adr/0010-unsafe-code.md)). | Defects in dependencies |
| A secret in the repository | All | No secret is necessary for the build. The keys stay in the YubiKeys. | None that we know |
| Hostile changes from Claude | Supplier | Pull requests, and the review of the owner for security changes | A review can miss a defect |

## Rules for the implementation

- Validate all data at each trust boundary. Reject unknown fields and values.
- If a security check fails, stop. Do not write a function that disables a check.
- Write a failure test for each measure in this document.
- When a design change affects a threat, change this document in the same pull request.

## Standards

| Standard | How we use it |
|---|---|
| NIST SSDF (SP 800-218) | Requirements in this document. Protected source code. Tests before a release. A procedure for security defects. |
| OWASP ASVS 5.0 | Applicable chapters: V1, V2, V5, V11, V12, V13, V14, V15, and V16. The other chapters are for web applications. |
| SLSA | The release workflow makes a GitHub attestation. The script of the owner verifies it. |

A stable release needs a check against the applicable ASVS chapters. Record each exception in an ADR.

## Items that nobody tested

- An unsigned `.msi` and an unsigned helper with Smart App Control.
- The restoration of the old version by Windows Installer after a failure.
- On Windows 11: the connections of an isolated game server to the internet, because Windows Sandbox had no internet access.
  On Windows Server 2025, the [isolation tests](../setup/isolation-tests.md) showed that the rules operate.
- The Terraria server from a real Steam library.
- The daemon and the command line on Windows 11 with a person. On Windows Server 2025, the [server tests](../setup/builds.md#workflows) passed for `0.2.0-rc`.
- The time to save a large world when Windows stops.
- A Quick Tunnel for TCP.
