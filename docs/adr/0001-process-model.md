# 0001: Process model and privileged component

- Status: Accepted by the owner on 2026-12-28. Changed in Session 6: the lock and the end of the session.
- Date: 2026-12-28

## Context

- The GUI and the command-line interface must control the same game servers.
- A game server must continue when the user closes the GUI. A sudden stop can damage a world.
- The software sends the stop command through the console of the game server. One process must thus own this console.
- The GUI must operate without administrator rights.
- Only two tasks need administrator rights: the installation of an update, and a rule in the Windows firewall.
- "Administrator protection" in Windows 11 asks for approval each time. The elevated program then uses a different user profile [1][2].

## Options

### Who owns the game servers?

| Option | Advantages | Disadvantages |
|---|---|---|
| The GUI | One process | A GUI defect stops the servers. Headless use needs a second design. |
| A daemon for each user | The GUI can stop or fail. The GUI and the command line are equal clients. | We need a local protocol. |
| A system service | Servers operate before sign-in | It has more rights than it needs, and it is always a target |

### Who does the privileged tasks on Windows?

| Option | Advantages | Disadvantages |
|---|---|---|
| A permanent service with administrator rights | No approval window for each update | A permanent target. Each local program can try to attack its interface. |
| A helper that starts only for one task | No permanent target. The interface is small. | Windows asks the user for approval for each task |

## Decision

Use five programs on Windows and four on Linux:

| Program | Rights | Task |
|---|---|---|
| `gsm-gui` | User | Shows the status and sends commands. It has no network code. |
| `gsm` | User | Command-line interface with the same commands |
| `gsmd` | User | The daemon. It owns the game servers, the add-ons, the downloads, and the update checks. |
| `gsm-launcher` | Less than the user | Starts one game server in isolation, and carries its traffic ([ADR 0011](0011-game-server-isolation.md)) |
| `gsm-helper` | Administrator, Windows only | Does one task, then stops |

`gsm` is a working name. The owner selects the product name before the installer session.

### Daemon

- The GUI or the command line starts the daemon if it does not operate.
- The daemon stops when no server operates and no client is connected. It waits ten seconds first, because the next command often comes soon.
- Only one daemon operates for each user. The name of the pipe or a lock on the socket makes sure of this.
- `gsm-launcher` keeps a lock on the server directory while the game server operates. After a failure, a new daemon thus cannot use the same world too early.
- On Linux, a `systemd` user service can start the daemon. With lingering, it operates without a signed-in user.
- On Windows, the daemon operates only while the user is signed in.

### End of the session

When Windows stops or the user signs out, Windows sends a message to each window. The daemon has a hidden window that receives it.
It then sends the stop command to all servers, and waits until they saved their worlds.

- Windows gives approximately five seconds to a program without a visible window [4]. Then it stops the program.
- A visible window can ask for more time, and the user sees the reason. Session 7 must examine this for the GUI.
- Windows Installer uses the same message before it replaces a file. Thus, an update also saves the worlds.
- On Linux, `systemd` sends a stop signal, and the daemon does the same actions. The time limit is a setting of `systemd`.

### Local protocol

- Use a named pipe on Windows and a Unix socket on Linux. Do not open a TCP port.
- On Windows, set an access list for the current user only. The default access list lets all users read the pipe [3].
- Refuse remote clients, and refuse to start if the pipe name already exists.
- On Linux, put the socket in `$XDG_RUNTIME_DIR` with mode `0600`.
- Send JSON messages with a length prefix. The maximum size is 1 MiB.
- Reject an unknown message, an unknown field, and a different protocol version.

### Helper

- The helper accepts only these tasks: `install-update`, `restore-last-good`, `firewall-allow`, and `firewall-remove`.
- It does not accept a command, a script, or a download address.
- It copies its input into a protected directory first. Then it verifies the copy, and it uses only the copy.
- It does not trust a check that the daemon made.
- It does not read the user profile, because the profile can be a different one.

On Linux, `pacman` does the updates. The software shows firewall instructions, and it does not change the firewall.

## Effects

- A defect in the GUI cannot stop a game server or get administrator rights.
- The game server is not a program with the rights of the user. It operates in isolation.
- The user sees a Windows approval window for each update. Without an Authenticode signature, the publisher is "unknown".
- If the daemon fails on Windows, the launcher stops its game server and lets it save the world. Then the launcher ends.
  When the launcher ends, Windows stops all programs of this server. A server without a daemon would be open and without control.
- If the daemon fails on Linux, `systemd` sends a normal stop signal to the game servers.
- Headless use is feasible on the two systems. On Windows, it needs a signed-in user.
- The time at the end of a Windows session is short. On Linux, the small worlds of our tests were saved in approximately one second.
  A large world can need more time, and the user can then lose the last changes. Thus, tell the user to stop the servers first.
- We tested the end of the session with a real Minecraft server only in Wine. The test on real Windows is necessary before the first release.

## Sources

1. [Administrator protection, Microsoft](https://learn.microsoft.com/en-us/windows/security/application-security/application-control/administrator-protection)
2. [Administrator protection for developers, Microsoft](https://blogs.windows.com/windowsdeveloper/2025/05/19/enhance-your-application-security-with-administrator-protection/)
3. [Named pipe security, Microsoft](https://learn.microsoft.com/en-ie/Windows/Win32/ipc/named-pipe-security-and-access-rights)
4. [Shutdown changes for Windows Vista, Microsoft](https://learn.microsoft.com/en-us/windows/win32/shutdown/shutdown-changes-for-windows-vista)
