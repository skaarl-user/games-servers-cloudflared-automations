# 0010: Containment of game servers and `unsafe` code

- Status: Proposed
- Date: 2026-12-28

## Context

- A game server receives data from strangers. In 2021, a chat message was sufficient to take control of a Minecraft server (Log4Shell) [1].
- Our software cannot correct the defects of a game server, but it can decrease the damage.
- The owner requires measures that contain `unsafe` code.

## Options for the game server on Linux

| Option | Advantages | Disadvantages |
|---|---|---|
| No containment | Simple | The game server can read all files of the user |
| A container | Strong separation | The user must install Podman or Docker |
| Landlock, a function of the Linux kernel | No installation, no special rights, and no `unsafe` code of ours | It cannot limit outgoing connections by host name or address |

## Options for the game server on Windows

| Option | Advantages | Disadvantages |
|---|---|---|
| A job object | Stops all processes together and limits the memory | It does not limit access to files |
| AppContainer | Limits files and network | It blocks local connections, so `cloudflared` needs an exception [2]. Nobody tested Java in it. |
| A separate Windows account | Strong separation of files | The software must manage an account and its password |

## Decision

### Game servers

On Linux, use Landlock. `gsmd` starts itself again as a launcher. The launcher limits itself, and then it becomes the game server.

- The game server can write only in its own directory. It can read the system files, but not the files of the user.
- It can listen only on the TCP ports in its configuration.
- If the kernel does not support Landlock, do not start the server without a clear message to the user.

On Windows, use a job object in the first RCs. Test AppContainer before the first stable release.
If the test is successful, use it. If it is not, record the result in a new ADR, and tell the owner.

On the two systems, the game server never has administrator rights.

### `unsafe` code

- Only the crate `gsm-os` can contain `unsafe` code. All other crates use `#![forbid(unsafe_code)]`.
- First, use a crate that supplies a safe interface: `interprocess`, `win32job`, `landlock`, and `std`.
- Each `unsafe` block contains one call, a safety reason, and a test. Clippy enforces the reason.
- `gsm-os` gives only safe functions to the other crates. It accepts no pointer and no handle from them.
- Dependencies also contain `unsafe` code. Thus, a new dependency needs the review of the owner.

### Separation

| Program | It contains | If it has a defect |
|---|---|---|
| `gsm-gui` | The most `unsafe` code of others | It has no network code, no keys, and no administrator rights |
| `gsmd` | Network code | It has no administrator rights. The helper does not trust it. |
| `gsm-helper` | Administrator rights | It has no network code, and it stops after one task |

### Build

- Keep the overflow checks on in release builds.
- Use Control Flow Guard on Windows, and full RELRO and PIE on Linux.
- Build with `cargo auditable`, so that the program contains its list of dependencies.

## Effects

- Our test with Java and Landlock was successful. The program could not read a file of the user or open a different port.
- **Remaining risk on Windows:** without AppContainer, a hacked game server can read the files of the user.
- The real Terraria server also operated with these limits. We did not test the Minecraft server.
- The tests used kernel 6.18, not Arch Linux.
- The thread for `gsm-os` must make sure that the kernel of Arch Linux has Landlock on.
- Landlock does not stop a hacked game server from sending data to the internet.

## Sources

1. [Log4Shell and Minecraft, The Register](https://www.theregister.com/2021/12/10/log4j_remote_code_execution_vuln_patch_issued/)
2. [Network access of AppContainer, Project Zero](https://projectzero.google/2021/08/understanding-network-access-windows-app.html)
