# Module design

Status: approved by the owner on 2026-12-28.
The reasons are in the [ADRs](../adr/README.md). The threats are in the [threat model](../security/threat-model.md).

`gsm` is a working name for the product.

## Principles

- The core contains only pure functions and data types. It does not read files, use the network, or start programs.
- The edges do the input and the output. They call the core for each decision.
- Each crate has one task. A crate does not know the crates above it.
- The games, the add-ons, and the installation methods are data.

## Crates

```mermaid
flowchart TD
    gui[gsm-gui] --> os
    gui --> core
    cli[gsm-cli] --> os
    cli --> core
    daemon[gsmd] --> games & addons & update & deps
    helper[gsm-helper] --> update
    helper --> os
    launcher[gsm-launcher] --> os
    games[gsm-games] --> net & os
    addons[gsm-addons] --> net & os
    deps[gsm-deps] --> net & os
    update[gsm-update] --> core
    net[gsm-net] --> core
    os[gsm-os] --> core
    core[gsm-core]
```

| Crate | Type | Task | Main dependencies |
|---|---|---|---|
| `gsm-core` | Library, pure | Configuration, game definitions, server states, add-on comparison, versions, and message types | `serde`, `serde_json`, `toml` |
| `gsm-os` | Library | Processes, isolation, private files, directories, and the local protocol. The only crate with `unsafe` code. | `interprocess`, `landlock`, `rustix`, `windows-sys` |
| `gsm-net` | Library | The HTTP client, the Quad9 resolver, and verified downloads | `reqwest`, `hickory-proto` |
| `gsm-update` | Library | TUF, the selection of an update, and the check of installed files. It has no network code. | `tough` |
| `gsm-deps` | Library | Finds and starts the installation methods for Java, the XNA Framework, and the add-on programs | `serde_json`, `tokio` |
| `gsm-games` | Library | The game definitions, the sources of the server files, and the backups | `zip` |
| `gsm-addons` | Library | The five add-ons | `igd-next` |
| `gsmd` | Program | Connects the libraries and owns the game servers | `tokio` |
| `gsm-cli` | Program `gsm` | The [command-line interface](../command-line.md) | `clap`, `tokio` |
| `gsm-gui` | Program | The GUI | `iced` |
| `gsm-launcher` | Program | Checks the isolation, starts one game server, and carries its traffic | None |
| `gsm-helper` | Program, Windows only | The four tasks with administrator rights | None |

Make a crate only when a thread writes its first function. Do not make empty crates.

## The core

The format of a game definition is in [game definitions](game-definitions.md).

### Server states

```mermaid
stateDiagram-v2
    [*] --> Absent
    Absent --> Installing: install
    Installing --> Stopped: files verified
    Installing --> Absent: failure
    Stopped --> Starting: start
    Starting --> Operating: port is open
    Starting --> Failed: exit
    Starting --> Stopping: stop, or time limit
    Operating --> Stopping: stop
    Operating --> Failed: unexpected exit
    Stopping --> Stopped: exit
    Stopping --> Failed: exit after the time limit of the start
    Failed --> Starting: start
    Stopped --> Updating: update
    Failed --> Updating: update
    Updating --> Stopped: files verified, or old files kept
    Absent --> Removing: remove
    Stopped --> Removing: remove
    Failed --> Removing: remove
    Removing --> Absent: end or failure
```

One pure function controls the states: `step(state, event, game, now) -> (state, actions)`.
The daemon does the actions, and it sends the results as new events.
If the state does not permit a request of the user, the function gives an error with the cause.

- Only one process can use a world. Thus, a server that is not ready in its time limit must stop before it can start again.
- The daemon starts a server again automatically after an unexpected exit. It waits ten seconds first, and the user can stop this.
- It does not do this more than three times in ten minutes, and not after a failed start.
- If the user types the stop command into the console, the software does a normal stop.
- A stop from the game itself, for example `/stop` from a player with rights, is an unexpected exit.
- If a server does not stop in its time limit, the software asks the user. It does not stop the server by force itself.
- When the computer stops, there is no time for a question. The daemon sends the stop command and waits as long as possible.
  See [the end of the session](../adr/0001-process-model.md#end-of-the-session).
- Only one daemon can use a server directory. If a server of an earlier daemon still saves its world, the start waits for it.

### Message types

The clients send these commands. Each command is one value of a Rust `enum`:

| Group | Commands |
|---|---|
| Daemon | Show its data, stop it |
| Games | List, list the versions with their access method |
| Servers | List, create, accept the agreement, install, start, stop, stop by force, update, remove |
| Use of a server | Send a console command, read the log, show the password, make a new password |
| Backups | Make, list, restore |
| Configuration | Show with sources, set a value, reset a value |
| Add-ons | List, compare with a game, start, stop, show the player steps |
| Dependencies | List the methods, start a method |
| Updates | Show the status, check, prepare the installation |

The daemon answers each request with the number of the request. It also sends events for state changes, new log lines, and progress.

- The daemon refuses the commands for add-ons and updates until Sessions 7 and 8 supply them. The answer tells this.
- To remove a server with its worlds, the client must send the name of the server as a confirmation.
- The client sends "accept the agreement" only after the user accepted it. The daemon compares the address with the game definition.
- The list of the servers also contains the errors of the configuration. Thus, the user can still see and stop each server.
- `gsm-core` changes the messages into JSON and back. It rejects an unknown field and a different version of the protocol.
- `gsm-os` carries the bytes, and makes sure that only the same user can connect.
- Only the answer to "show the password" contains a password.
- The core removes control characters from each log line, and limits its length.

## Directories

| Contents | Windows | Linux |
|---|---|---|
| Programs | `%ProgramFiles%\<product>` | `/usr/bin` and `/usr/lib/<product>` |
| Computer configuration | `%ProgramData%\<product>\config` | `/etc/<product>` |
| Protected update files | `%ProgramData%\<product>\staging` and `trust` | Not used |
| User configuration | `%APPDATA%\<product>\config` | `$XDG_CONFIG_HOME/<product>` |
| Game servers and worlds | `%LOCALAPPDATA%\<product>\servers` | `$XDG_DATA_HOME/<product>/servers` |
| Backups of the worlds | `%LOCALAPPDATA%\<product>\backups` | `$XDG_DATA_HOME/<product>/backups` |
| Private files, metadata, and logs | `%LOCALAPPDATA%\<product>\state` | `$XDG_STATE_HOME/<product>` |

The directory `state` contains these files:

| Path | Contents |
|---|---|
| `daemon.log`, `daemon.old.log` | The log of the daemon |
| `downloads/` | Incomplete downloads. The daemon deletes them at its start. |
| `servers/<name>/installed.json` | The version, and the hash of each server file |
| `servers/<name>/accepted-agreement` | The address of the agreement that the user accepted |
| `servers/<name>/password` | The password for the players |
| `servers/<name>/console.log`, `console.old.log` | The output of the server |

The [rules for the server files and the backups](../adr/0006-game-servers-as-data.md#sources-of-the-server-files) are in ADR 0006.

- A hacked game server can put links into its directory. Thus, the daemon uses only `gsm_os::ServerDirectory` for the files in it.
- The list with the hashes of the server files is a private file in `state`. The game server cannot change it.

## Example: start a server with Cloudflared

1. The GUI sends `start` to the daemon.
2. The core compares the ports of the game with the add-on. If the add-on cannot carry the traffic, the daemon refuses.
3. The daemon writes the server files from the game definition and the configuration.
4. The daemon starts `gsm-launcher` in isolation. The launcher checks that it cannot read the files of the user.
5. The launcher starts the game server. The daemon opens the port `127.0.0.1` and sends its traffic to the launcher.
6. When the server is ready, the daemon starts `cloudflared`.
7. The daemon sends the address and the player steps to the GUI.
8. When the user stops the server, the daemon stops the add-on first. Then it sends the stop command to the server.

## Headless use

| System | Result |
|---|---|
| Arch Linux | Fully feasible. A `systemd` user service with lingering operates without a signed-in user. Session 9 adds this service to the package. |
| Windows 11 | Feasible while a user is signed in. Operation before sign-in needs a Windows service, and it is not in the first release. |

## Errors and logs

- Each library has its own error type. The programs add the context and show the message to the user.
- An error message tells the user what happened and what to do next.
- The logs do not contain passwords, tokens, or the contents of private files.
- The type `Secret` in the core does not implement `Display`, and its `Debug` output hides the value.

## Tests

| Level | What we test | Where |
|---|---|---|
| Core | All states, all configuration rules, and each game definition | Cloud environment |
| Update | All attacks in the [experiments](../research/architecture-experiments.md#signed-updates), with test keys | Cloud environment |
| Isolation | All attacks of [ADR 0011](../adr/0011-game-server-isolation.md#isolation-tests), with a [test program](../setup/isolation-tests.md) and the real game servers | Container for Linux. Windows Sandbox before a merge. `rc.yml` and `release.yml` for Windows. |
| Linux edges | Processes, the local protocol, and the daemon with a small test server. The test starts the real three programs. | Container |
| Windows servers | The `.msi`, and the real Minecraft and Terraria servers from the command line | `rc.yml` and `release.yml` |
| Windows edges | Pipes, job objects, helper, installation, update, and rollback | `release.yml` |
| GUI | The update function and the view function, without a window | Cloud environment |

## Exceptions to the standards

We know no exception at this time. Write an ADR when one becomes necessary.
