# Game definitions

A game definition is one TOML file that describes one game as data. The reasons are in [ADR 0006](../adr/0006-game-servers-as-data.md).
The type is `gsm_core::game::GameDefinition`. The software rejects an unknown key and an incorrect value.

Two examples are in [`crates/gsm-core/tests/games/`](../../crates/gsm-core/tests/games/). Session 5 moves them into `gsm-games`.

## Keys

| Key | Contents |
|---|---|
| `id` | The identifier in the configuration, for example `minecraft-java` |
| `name` | The name that the user sees |
| `source` | The origin of the server files. See [Sources](#sources). |
| `start.windows`, `start.linux` | The start on each operating system. The software does not offer the game on a system without this table. |
| `stop.console` | The console command that saves the world and stops the server |
| `stop.timeout_seconds` | The time limit of the stop. The software then asks the user. |
| `ready.port` | The `id` of a port. The server is ready when it listens on this port. |
| `ready.timeout_seconds` | The time limit of the start |
| `backup` | The files and directories of the world. The list must not be empty. |
| `access` | `allowlist` or `password` |
| `outgoing` | `none` or `https`. The default is `none`. |
| `agreement` | Optional: the `name` and the `url` of an agreement that the user must accept |
| `ports` | A list of ports with an `id`, a `protocol` (`tcp`, `udp`, or `http`), and a `default` number |
| `files` | Optional: the files that the software writes before each start |

Only `outgoing`, `agreement`, and `files` can be absent.

## Start

| Key | Contents |
|---|---|
| `runtime` | `java`, `xna`, or `none` |
| `program` | `{java}`, or a program in the directory of the server. Use `{java}` only with the runtime `java`. |
| `args` | The list of arguments. There is no shell. |
| `console_encoding` | Optional: the encoding of the console commands, `utf-8` or `utf-16`. The default is `utf-8`. |

- The current directory is the directory of the server. Use only relative paths.
- The source of the server files gives the version of Java.
- On Windows, the daemon must start each game with the runtime `java` on a [virtual drive](../adr/0011-game-server-isolation.md#virtual-drive-for-java-on-windows).
- The Terraria server for Windows reads its commands in UTF-16. The version for Linux reads UTF-8.
  With an incorrect encoding, the server ignores the stop command and does not save the world.
- `{memory_mib}` is the memory setting of the user. Java needs more memory than its `-Xmx` value.
  Thus, Session 6 must set the memory limit of the isolation higher, or the definition must use a smaller value.

## Files

Each file has a `format` and a table `values`. The only format is `properties`: one line `name=value` for each value.

- The software replaces the full file before each start. A hacked game server thus cannot change these values permanently.
- For all other values, the game uses its own default.
- A value can contain letters, digits, spaces, and symbols of the English keyboard, but not `\`. If not, the start stops with an error.
- Reason: Java and Terraria do not read other characters in the same way, and a line end could add a value.
- The files can contain the password of the server. The daemon must not write them into a log.

## Placeholders

| Placeholder | Value | Permitted in |
|---|---|---|
| `{memory_mib}` | The memory setting of the server | `args`, `files` |
| `{ports.<id>}` | The port in the isolation | `args`, `files` |
| `{password}` | The password of the server | `files` |

- A different use of braces is an error. There are no expressions.
- `{password}` is not permitted in `args`, because other programs can see the arguments.
- If `access` is `password`, a file must contain `{password}`. If not, the server would accept each player.

## Agreement

If the definition has an `agreement`, the core makes no start plan before the user accepts it.
Thus, a definition can contain the value that tells the game about the approval, for example `eula=true`.

## Sources

| `kind` | Other keys | Origin |
|---|---|---|
| `mojang` | None | The version list of Mojang |
| `steam-library` | `app`: the number of the game in Steam | The Steam library of the user |

ADR 0006 also lists the source `archive`. It is not in the format, because no game uses it.
The owner decided on 2026-12-28 that Terraria uses the server of the Steam installation. Add `archive` when a game needs it.

## Later extensions

The format does not contain settings that the user can change, for example the number of players or the difficulty.
Session 6 adds the settings of each server, and decides how a definition offers them.

Modpacks come in the release after the first. They need new sources, and a mod loader changes the start.
The format permits this: `source` has a `kind`, and the start is a separate table. A new kind or a new optional table does not change the present definitions.

Do not add a game with a UDP port before the relay supports UDP. See [ADR 0011](../adr/0011-game-server-isolation.md#launcher-and-relay).
