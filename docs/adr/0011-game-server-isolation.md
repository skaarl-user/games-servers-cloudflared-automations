# 0011: Isolation of game servers

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

- A game server receives data from strangers. In 2021, a chat message was sufficient to take control of a Minecraft server (Log4Shell) [1].
- Our software cannot correct the defects of a game server. It can limit what a hacked game server reaches.
- The owner requires that a hacked game server cannot read the files of the user. This applies from the first build.
- Without isolation, each program of the user can read all files of the user. This is true on Windows and on Linux.
- The two games use only TCP. Terraria needs no outgoing connection. Minecraft connects to Mojang to verify the accounts of the players.

## Rules

These rules apply to development builds, RCs, and stable releases:

1. Start each game server only in isolation.
2. Do not write a setting, a command, or a build option that disables the isolation.
3. If the isolation is not available or a check fails, do not start the game server. Tell the user the cause.
4. Release a game for an operating system only after the isolation tests of this game pass there.

## Options on Windows

| Option | Advantages | Disadvantages |
|---|---|---|
| A job object only | Simple | It does not limit access to files |
| A restricted token | No administrator rights | Microsoft does not list it as a security boundary [2] |
| A separate Windows account | A security boundary [2]. Programs operate normally. | It needs administrator rights and a password. It can read a drive that permits all users. It can connect to `localhost`. |
| AppContainer | A security boundary [2]. It refuses all files, network connections, and programs that we do not permit [3]. | Local connections do not enter it. Java 24 and later need a correction. |
| The new sandbox function of Windows 11 | Microsoft makes the rules for files | It is experimental and can change [4] |
| Windows Sandbox or a virtual machine | The strongest separation | Not in Windows Home, or much memory and a difficult setup |

## Options on Linux

| Option | Advantages | Disadvantages |
|---|---|---|
| Landlock only | No installation | Our test found a hole. See below. |
| `bubblewrap` only | The game server does not see the files, programs, and sockets of the user | With a shared network, it does not limit ports |
| `bubblewrap` and Landlock | Two independent layers | `bubblewrap` is a dependency |
| Podman or Docker | Strong separation | The user must install and operate it |

**The hole:** Landlock refused a private file. But the test program asked a different program of the user for the file, through a Unix socket.
On a real computer, `systemd` and D-Bus have such sockets. Landlock can refuse them only from ABI version 9 [5].

## Decision

Use AppContainer on Windows. Use `bubblewrap` and Landlock on Linux.

### Layers

| Layer | Windows | Linux |
|---|---|---|
| Files | AppContainer. Each game server has its own identity and its own directory. | `bubblewrap` shows only the system programs and the directory of the server |
| Other programs | AppContainer, and a rule that refuses new child processes | Own process list. Landlock refuses signals and abstract sockets. |
| Desktop of the user | A hidden desktop for each game server, and a job object that refuses the clipboard and the windows of other programs | `bubblewrap` does not show the sockets of the desktop |
| Network | No network right for Terraria. The right `internetClient` for Minecraft. | No network for Terraria. Only outgoing port 443 for Minecraft, through Landlock. |
| Resources | Job object: memory limit, and a stop of all processes | `systemd` limits for the memory and the number of processes, and a stop with the daemon |
| Rights | No administrator rights | No capabilities, and `no_new_privs` |

- The game definition contains the outgoing access: `none` or `https`. The default is `none`.
- One game server cannot read the files of a different game server.
- The backups, passwords of add-ons, and Cloudflare tokens are outside the isolation.

### Launcher and relay

The program `gsm-launcher` is the first program in the isolation. It starts the game server and carries the traffic of the players.

```mermaid
flowchart LR
    player([Player or add-on]) -- TCP --> daemon[gsmd]
    subgraph isolation [Isolation]
        launcher[gsm-launcher] -- local TCP --> server[Game server]
    end
    daemon -- private pipe --> launcher
    server -. refused .-> files[(Files of the user)]
    server -. refused .-> lan([Local network])
```

- The daemon opens the port for the players. The game server does not need a right to accept connections.
- On Windows, the private pipe permits only the identity of this game server. On Linux, it is a Unix socket in the isolation.
- The daemon limits the number of connections in total and for each address.
- The first release carries only TCP.
- If the daemon fails, the launcher sends the stop command to the game server. Thus, the server can save the world.

### Rules for Windows

- Set the rights of a server directory only one time, when the software makes the directory. Later, only examine them.
  Reason: a hacked game server can put a link into its directory. A later change could then apply to a different directory.
- The launcher and Java must be in `Program Files`, because all apps can read this directory. If they are not there, do not start the server.
- Give the game server an environment without data of the user. All directories of the user become the directory of the server.
- Set the name of the computer in this environment to `game-server`. Reason: Terraria sends this name to each person who connects.

### Desktop of the user on Windows

AppContainer alone does not protect the desktop of the user. In our first test, the attacker could read the clipboard.
The cause: Windows permits all apps to use the desktop, because an app must be able to show its window.

- Start each game server on its own hidden desktop. Such a desktop has its own windows and gets no keys.
- Put the hidden desktops into a window station that is not the station of the user. It has a different clipboard.
- Set all limits for the user interface in the job object. They also apply if the attacker opens the desktop of the user again.
- If Windows cannot make the hidden desktop or set the limits, do not start the game server.

All game servers of one user share the hidden window station, but they have no right to its clipboard. Only an administrator can make more stations.

### Virtual drive for Java on Windows

Minecraft asks Java for the real path of its files. Java then reads the name of each parent folder, up to `C:\`.
AppContainer refuses this. In our test, the function `Path.toRealPath` failed with the normal path.

- Show the directory of each Java game server as the root of a virtual drive, for example `R:\`. The game server then sees no parent folder.
- This is the same function as the command `subst`. It needs no administrator rights, and it does not change the isolation.
- Windows keeps the letter when the daemon stops, because the game server must save the world. The next start uses the same letter again.
- The user sees the drive while the game server operates. Windows has 26 letters, so approximately 20 Java servers can operate at the same time.

Windows also does not tell an app the properties and the free space of its drive. Minecraft continues without this data.

### Rules for Linux

- Refuse to start if the kernel does not have Landlock ABI version 6 (Linux 6.12). Use the functions of version 10 if they are available.
- If the computer uses `systemd`, a failure of the memory limit prevents the start.
- If it does not use `systemd`, there is no memory limit. The software tells the user.
- For Java, the memory limit is 25 % and 512 MiB higher than the memory setting of the user. Reason: Java needs more memory than its heap.
- Set the host name in the isolation to `game-server`.

### Check before each start

1. The daemon writes a random test file into a private directory of the user.
2. The launcher tries to read this file.
3. The launcher tries to connect to the local protocol, and to a test port of the daemon.
4. If one action is successful, the launcher stops. The daemon then does not start the game server.

### Rules for the daemon

A hacked game server controls all files in its directory. It can try to use the daemon as its tool.

- Handle each file from the directory of a game server as hostile data.
- Do not follow a symbolic link, a junction, or a hard link in this directory. Reason: a backup could copy a file of the user.
- Do not start a program from this directory outside the isolation.
- Verify the hash of the server file before each start.

### Isolation tests

A test program does the actions of an attacker in the isolation. Each action must fail:

- Read a file of the user, a file on a second drive, and a file of a different game server.
- Write outside the directory of the server.
- Connect to the local network, to `localhost`, to the local protocol, and to a socket of a different program.
- Start a child process, stop a different process, and read its memory.
- Use a link to make the daemon copy a file of the user.
- On Windows: read the clipboard, copy the screen, read the keys that the user presses, and find a window of the user.
  The attacker tries this on its own desktop, and then on the desktop of the user.
- On Windows: make a drive letter for the programs of the user. An attacker could replace the drive of a different game server.

Then the real Minecraft and Terraria servers must start, accept a player, save the world, and stop.

### If a game does not operate in AppContainer

- Do not release this game for Windows. Do not decrease the isolation.
- Early versions of Java 24 and 25 read the parent folders of their files at the start [6]. Java 25.0.5.1 starts without a correction.
- If the virtual drive is not sufficient for a game, test a small Java agent.
- Do not use rights to list the parent folders. They need administrator rights for `C:\`, and they show the folder names of the user.
- The reserve is a separate Windows account with more limits. It needs a new ADR and the approval of the owner.

## Effects

- A hacked game server can read and change only its own directory. It can read the programs and the settings that Windows permits to all apps.
- The backups are safe, because they are outside. The daemon can restore the world.
- The game server sees all players with the address `127.0.0.1`. Thus, a ban by address would block all players.
- The software does not show bans by address. It uses the allowlist and the password.
- The Windows firewall rule is for `gsmd`, not for Java. The same rule is sufficient for each game.
- `bubblewrap` is a necessary dependency of the Arch Linux package.
- If a kernel does not permit `bubblewrap`, the software does not start a game server. It tells the user the cause.
- The isolation adds one small program and 40 Windows functions to our source code. The first estimate was ten.

### Remaining risks

- A defect in the operating system can open the isolation. Microsoft corrects such defects as security defects [2].
- Minecraft can send its own data to the internet, because it must connect to Mojang.
- On Windows, a hacked game server can ask Windows for the name of the computer and of the user. The environment does not contain them.
- On Linux, a program on the same computer can connect to the Minecraft server directly, without the relay.
- When Windows stops, the game server gets the signal at the same time as the daemon. A server without a handler can lose its last changes.
- Minecraft can possibly connect to other devices in the local network. On Windows, this occurs when the network type is "Public" [7].
- On Linux, Minecraft can connect to port 443 of each address. It can send UDP data until Landlock ABI version 10 [5].
- A hacked game server can send hostile data to its players.

## Test evidence

The results are in [the experiments](../research/architecture-experiments.md#isolation-on-linux).

- Linux: all attacks failed with the two layers. The real Terraria server operated without a network, and the relay carried its traffic.
- Linux: the [isolation tests](../setup/isolation-tests.md) of the implementation pass, also with Java 25 and the real servers of Minecraft and Terraria.
- Windows: all isolation tests passed in Windows Sandbox on 2026-12-29, with and without administrator rights.
- Windows: the real Minecraft and Terraria servers started in the isolation, accepted a player, saved the world, and stopped.
- Windows Server 2025, with internet access: all isolation tests passed in the [third run of `rc.yml`](https://github.com/skaarl-user/games-servers-cloudflared-automations/actions/runs/52450531804) on 2026-12-29.
  With the rules of Terraria, the test program could not connect to the internet. With the rules of Minecraft, it could.
  In the two cases, it could not connect to the local network.
- Minecraft 1.16.5 with Java 8 also operated in this run. It is an example of the old versions.
- Two other projects started Java in AppContainer on Windows 11 [6][8].
- Windows Sandbox had no internet access. Thus, nobody saw the rules for the internet on Windows 11 yet.

## Sources

1. [Log4Shell and Minecraft, The Register](https://www.theregister.com/2021/12/10/log4j_remote_code_execution_vuln_patch_issued/)
2. [Security boundaries, Microsoft](https://www.microsoft.com/en-us/msrc/windows-security-servicing-criteria)
3. [AppContainer, Microsoft](https://learn.microsoft.com/en-us/windows/win32/secauthz/implementing-an-appcontainer)
4. [Create Process In Sandbox, Microsoft](https://learn.microsoft.com/en-us/windows/win32/secauthz/createprocessinsandbox)
5. [Landlock, Linux kernel](https://docs.kernel.org/userspace-api/landlock.html)
6. [Minecraft client in AppContainer, OneLauncherSandboxed](https://github.com/dxxxxy/OneLauncherSandboxed/pull/1). This is not vendor documentation.
7. [Network access of AppContainer, Project Zero](https://projectzero.google/2021/08/understanding-network-access-windows-app.html)
8. [Java in a more limited AppContainer, renkan](https://github.com/nabobery/renkan/pull/151). This is not vendor documentation.
