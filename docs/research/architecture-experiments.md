# Architecture experiments

Date: 2026-12-28. This document is research, not a decision.
We made small test programs to prove the facts in the [ADRs](../adr/README.md). They are not product code, and they are not in this repository.

All tests used Linux and Rust 1.100.1. Only the [isolation tests](#isolation-on-windows) also used Windows.

## Signed updates

The test program used `tough` 0.24.1. OpenSSL made the test keys and raw Ed25519 signatures, the same format that `yubico-piv-tool` makes.
The metadata came from one flat directory, the same as a Git branch.

| Test | Expected | Result |
|---|---|---|
| Valid release from key 1 | Accept | Accepted |
| Newer release from key 2 | Accept | Accepted |
| Old valid metadata after newer metadata (rollback) | Reject | Rejected |
| Expired timestamp (freeze) | Reject | Rejected |
| Unknown key | Reject | Rejected |
| Changed `.msi` with the same size | Reject | Rejected |
| Old signed targets file in a new release (mix-and-match) | Reject | Rejected |
| Changed metadata | Reject | Rejected |
| New root: key 1 removed, key 3 added | Accept | Accepted |
| Release from the removed key 1 | Reject | Rejected |
| Key 1 tries to remove key 2 | Reject | Rejected |
| The root role moves from key 1 to key 2, with the two signatures | Accept | Accepted |
| The same move without the signature of key 2 | Reject | Rejected |
| Key 2 is lost, and a new program contains a new root | Accept | Accepted |

### The updater must start from its stored root

One test failed at first. An attacker hides the new root file, and signs a release with the removed key 1.
`tough` accepted this release, because the test program started from the old root each time.
The same test was correct when the program started from the newest root that `tough` stored.

### Size of the signed files

The limit of `yubico-piv-tool` is 3071 bytes. The test had ten files in two channels.

| Role | Largest size in bytes |
|---|---|
| Root | 1,137 |
| Targets | 1,841 |
| Snapshot | 229 |
| Timestamp | 230 |

## GUI frameworks

We made one window with a title, a text, and a button for each framework. The window operated on a virtual screen without a graphics card.

- `egui` used `eframe` with `glow`. `iced` used `tiny-skia`. Slint used its software renderer.
- `cargo tree` gave the list of runtime crates for each target. The list does not include procedural macros and build tools.
- A script counted the word `unsafe` in the `src` directory of each crate. It ignored comments and texts.
- The numbers in the ADR do not include crates that only declare system functions. Examples are `windows-sys`, `libc`, and `linux-raw-sys`.
- The numbers for one framework include only the crates that its project makes.

| Measurement, Linux | `iced` | `egui` | Slint |
|---|---|---|---|
| Time of the first release build | 61 s | 96 s | 131 s |
| Program size | 7.6 MB | 12.6 MB | 18.7 MB |
| Memory | 15 MB | 117 MB | 17 MB |

`egui` can also use `wgpu`. On Windows, this gives 119 crates and 7,717 uses of `unsafe`.

## Private DNS

The test program used `reqwest` 0.13.5 with our own resolver and `hickory-proto` 0.26.4. A local program replaced Quad9.

| Test | Result |
|---|---|
| A request to an unknown name | The query went to our resolver |
| A request to `localhost` | The query went to our resolver, and not to the operating system |
| The resolver does not answer | The request failed. There was no other query. |

A second program sent the same messages to the real Quad9 service through the proxy of the cloud environment:

| Test | Result |
|---|---|
| The two addresses, HTTP/2 | Answered with status 200 |
| HTTP/1.1 | Refused with status 505 |
| `isitblocked.org`, the test name of Quad9 | The answer was "the name does not exist" (`NXDOMAIN`) |

Thus, the software cannot easily see the difference between a blocked name and an unknown name.
We did not test a direct connection to Quad9 without a proxy.

## Isolation on Linux

A test program did the actions of a hacked game server. The kernel was version 6.18, with `bubblewrap` 0.9.0 and `landlock` 0.4.8.

| Action | Landlock only | `bubblewrap`, no network | `bubblewrap` and Landlock, shared network |
|---|---|---|---|
| Read a private file of the user | Refused | Refused | Refused |
| Ask a different program for this file, through a Unix socket | **Possible** | Refused | Refused |
| Connect to an abstract Unix socket | Not tested | Not tested | Refused. Possible without Landlock. |
| Connect to a service on `localhost` | **Possible** | Refused | Refused |
| Open a second port | Refused | Not tested | Refused |
| Connect to the permitted outgoing port | Not tested | Not tested | Permitted |
| See the other programs | **Possible** | Refused | Refused |
| Send UDP data to `localhost` | **Possible** | No effect, because the network is empty | **Possible** |
| Write in its own directory | Permitted | Permitted | Permitted |

Thus, Landlock alone is not sufficient. The Landlock test used no scope for abstract sockets and no limit for outgoing connections.

### Real Terraria server without a network

The real Terraria server 1.4.6.2 for Linux operated in `bubblewrap` without a network. A relay carried the traffic through a Unix socket.

| Action | Result |
|---|---|
| Send the first message of a player to the relay | The server answered after 5 seconds |
| Connect directly to port 7777 of the computer | Refused |
| Send `exit` to the console | The server saved the world and stopped with code 0 after 0.4 seconds |

An earlier test started the same server and a Java 21 program with Landlock only. The two programs operated.

We did not test Arch Linux.

### The implementation

The program [`gsm-isolation-test`](../setup/isolation-tests.md) did the attacks against the implementation of Session 4 on 2026-12-28.

| Computer | Result |
|---|---|
| Linux 6.18, with Java 25 and the Terraria server | 77 of 77 tests passed |
| The same computer on 2026-12-29, also with the Minecraft server 26.4.1 | 79 of 79 tests passed |
| Linux 7.3 with `systemd` 262, in a virtual machine | 65 of 65 tests passed, with the memory limit and with the limit for UDP |
| Docker container with Ubuntu 26.04 | 63 of 63 tests passed with the options in [development](../setup/development.md#use-the-container) |
| Rootless Podman container with Ubuntu 26.04, with the network of the computer | 63 of 63 tests passed with the same options |

The numbers are different, because some tests need Java, Terraria, or `systemd`.
Without the options, the containers do not permit `bubblewrap`. The software then did not start the game server. This is correct.

## Isolation on Windows

On 2026-12-29, the [isolation tests](../setup/isolation-tests.md) operated for the first time in Windows Sandbox (Windows 10.0.26100).
They gave the same results with administrator rights and as a user without them:

| Part | Result |
|---|---|
| Files of the user, of a second game server, and of a drive that permits all users | Refused |
| Programs on this computer through TCP, UDP, and the local protocol | Refused |
| A child process, a different process, and a link to a directory of the user | Refused |
| The relay, the stop command, and the saved world | Operate |
| The clipboard | **The attacker could read it.** Windows permits all apps to use the desktop of the user. |
| A start without the right to connect to the internet | **Error 87.** Windows refuses a list of capabilities that is empty but has an address. |

We corrected the two defects and did the tests again on the same day. All attacks in the test failed in the isolation:

| Part | Result |
|---|---|
| The attacks of the first test | Refused, also without the right to connect to the internet |
| The clipboard, the screen, the keys, and the windows on the desktop of the server | Refused |
| The same attacks on the desktop of the user | Refused. Windows did not let the attacker open the window station `WinSta0`. |
| The memory limit, the stop by force, the time limit, and the end of the daemon | Operate |
| A start when the daemon is already in a job of a different program | Operates. The documentation of Microsoft says that such a job cannot have limits for the user interface [5]. |
| Java and Terraria | See [below](#java-and-terraria-on-windows) |

The usual user could not test the attack on the keys, because this attack was also not possible without isolation.

We also tried two stronger limits. We do not use them, because the attacks failed without them:

- A less privileged AppContainer (LPAC). The server could not open its local port with the rights of our test.
- A token without the identity of the logon session. All tests gave the same results.

#### Java and Terraria on Windows

A third test on the same day gave these results, with and without administrator rights:

| Part | Result |
|---|---|
| Java 25.0.5.1 with the normal path of the server directory | It started, accepted a player, and saved a file. `Path.toRealPath` failed. |
| Java 25.0.5.1 with a virtual drive for Java and one for the server directory | `Path.toRealPath` operated |
| The properties and the free space of the drive in Java | Refused in the two conditions |
| Terraria 1.4.6.2 | It made a world and accepted a player. **It ignored our stop command.** |

The causes:

- Java asks Windows for the names of all parent folders and for the properties of the drive `C:`. An AppContainer has no right for `C:\`.
- Minecraft 26.4.1 uses `Path.toRealPath` for directories that exist, and it does not handle an error. We read this in its program file.
- If Minecraft cannot get the free space, it continues. We also read this in its program file.
- The Terraria server for Windows sets the encoding of its commands to UTF-16. The version for Linux uses UTF-8.
  Thus, the server for Windows did not find a line end in our UTF-8 command.

We then started the Terraria server for Windows in Wine. It ignored a UTF-8 command, and it obeyed a UTF-16 command.
With the corrected launcher, it saved the world and stopped with code 0. Wine has no isolation, so we did the test again on Windows.

#### The test after all corrections

A fourth test on the same day used the corrected launcher and the virtual drive. **All tests passed.**

| Part | With administrator rights | Without administrator rights |
|---|---|---|
| Unit tests of `gsm-os` | 54 passed | 54 passed |
| Isolation tests | 82 passed | 81 passed |
| Minecraft 26.4.1: start, player, saved world, and stop | Operates | Operates |
| Terraria 1.4.6.2: start, player, saved world, and stop | Operates | Operates |
| An attack that changes the drive letters of the user | Refused | Refused |

These limits apply to the result:

- Windows Sandbox had no internet access. Thus, the refused connection to the internet proves nothing.
  The [third run of `rc.yml`](https://github.com/skaarl-user/games-servers-cloudflared-automations/actions/runs/52450531804) showed on Windows Server 2025 that these rules operate.
- Without administrator rights, the attack on the keys was also not possible without isolation. This is the cause of the lower number.
- Java cannot make a temporary file in its usual directory, and it reports that its directory is not writable. Minecraft operates without these functions.

#### Tests with Wine

Before the first test, we started the programs with Wine, which has no AppContainer. The launcher found the hole and refused to start the game server.
With a changed copy without this check, the relay, the stop command, and the stop after a failure of the daemon operated.

These facts come from other projects and from the documentation of Microsoft:

- A project started Java in a more limited AppContainer on Windows 11 build 26300. Java needed the right `registryRead` [1].
- A different project started the Minecraft client 26.3 in AppContainer. Java 24 and later needed corrections [2].
- The cause: Java reads each parent folder of its files at the start, and AppContainer refuses this.
- Local connections from outside do not enter an AppContainer [3]. Two programs with the same identity can connect to each other [4].

## Sources of the server files

| Source | Result |
|---|---|
| Version list of Mojang | It gives version 26.4.1 and the SHA-1 hash of its data file. We compared this hash, and it was correct. |
| Data file of version 26.4.1 | It gives Java 25, and the address, size, and SHA-1 hash of `server.jar` |
| Terraria archive 1.4.6.2 | 57 MB, with the servers for Windows, Linux, and macOS. The answer of the web server contains no published checksum. |
| Adoptium service | It gives a SHA-256 hash and a signature file for each Java 25 file |

## Quick Tunnel with TCP

The cloud environment blocks the tunnel port 7844. Thus, we only read the source code of `cloudflared` from 2026-12-28.

- A Quick Tunnel accepts an address such as `tcp://127.0.0.1:7777`. It uses the same TCP function as a permanent tunnel.
- The local metrics address supplies the hostname at `/quicktunnel` and the status at `/ready`.
- We do not know if the Cloudflare service carries this traffic. A test on a different computer must show this.

## Safe interfaces for Windows

We read the source code of two crates. We did not run them.

- `interprocess` 2.4.11 can set an access list on a pipe. It refuses remote clients by default, and it can detect an existing pipe.
- `win32job` 2.1.0 can stop all processes of a job. It limits only the working set of a process, and not the memory of the job.
  An earlier version of this document was incorrect here. Thus, `gsm-os` uses the Windows functions directly.

## Sources

1. [Java in AppContainer, renkan](https://github.com/nabobery/renkan/pull/151). This is not vendor documentation.
2. [Minecraft client in AppContainer, OneLauncherSandboxed](https://github.com/dxxxxy/OneLauncherSandboxed/pull/1). This is not vendor documentation.
3. [Local connections of packaged apps, Microsoft](https://learn.microsoft.com/en-us/windows/uwp/communication/interprocess-communication)
4. [Network access of AppContainer, Project Zero](https://projectzero.google/2021/08/understanding-network-access-windows-app.html)
5. [Nested jobs, Microsoft](https://learn.microsoft.com/en-us/windows/win32/procthread/nested-jobs)
