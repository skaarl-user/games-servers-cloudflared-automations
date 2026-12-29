# Game definitions

A game definition is one TOML file that describes one game as data. The reasons are in [ADR 0006](../adr/0006-game-servers-as-data.md).
The type is `gsm_core::game::GameDefinition`. The software rejects an unknown key and an incorrect value.

The definitions are in [`crates/gsm-games/games/`](../../crates/gsm-games/games). They are a part of the program.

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
| `settings` | Optional: the settings that the user can change. See [Settings](#settings). |
| `files` | Optional: the files that the software writes before each start |
| `versions` | Optional: the differences of some versions. See [Version rules](#version-rules). |

Only `outgoing`, `agreement`, `settings`, `files`, and `versions` can be absent.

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
  Thus, with the runtime `java`, the memory limit of the isolation is 25 % and 512 MiB higher than this setting.
- The software reads the output of each game as UTF-8. On Windows, Java uses an older encoding without the arguments in the definition of Minecraft.

## Settings

Each entry of the list `settings` offers one setting to the user, for example the number of players.
The user writes the value into `servers.<name>.settings.<id>` of the [configuration](../configuration.md#settings-of-the-games).

| Key | Contents |
|---|---|
| `id` | The name in the configuration: `a` to `z`, `0` to `9`, and `_` |
| `name` | The name that the user sees |
| `new_world_only` | Optional: `true` if the game reads the value only when it makes a new world. The clients show this. |
| `value` | The permitted values and the default. See below. |

| `value.kind` | Other keys | Value in the configuration |
|---|---|---|
| `number` | `min`, `max`, `default` | A number in this range |
| `choice` | `choices`: a list with an `id` and a `value` for the game. `default`: one `id`. | One `id` |
| `text` | `max_characters`, `default` | A text with a maximum length |

- A file must use each setting with the placeholder `{settings.<id>}`. If not, the definition is incorrect.
- A text can contain only the [characters that a `properties` file permits](#files). Thus, it cannot add a line to the file.
- Do not add a setting that decreases the security, for example the online mode of Minecraft.

## Files

| `format` | Other key | Contents of the file |
|---|---|---|
| `properties` | `values`: a table | One line `name=value` for each value |
| `text` | `text` | The same text for each server. The software does not replace placeholders in it. |

- The software replaces the full file before each start. A hacked game server thus cannot change these values permanently.
- For all other values, the game uses its own default.
- A value of `properties` can contain letters, digits, spaces, and symbols of the English keyboard, but not `\`. If not, the start stops with an error.
- Reason: Java and Terraria do not read other characters in the same way, and a line end could add a value.
- The files can contain the password of the server. The daemon must not write them into a log.

## Placeholders

| Placeholder | Value | Permitted in |
|---|---|---|
| `{memory_mib}` | The memory setting of the server | `args`, `files` |
| `{ports.<id>}` | The port in the isolation | `args`, `files` |
| `{password}` | The password of the server | `files` |
| `{settings.<id>}` | A setting of the server | `files` |

- A different use of braces is an error. There are no expressions.
- `{password}` is not permitted in `args`, because other programs can see the arguments.
- If `access` is `password`, a file must contain `{password}`. If not, the server would accept each player.

## Version rules

Some versions of a game need a different start, for example to correct a security defect. The list `versions` contains these differences.
The software uses each rule that contains the installed version. The user cannot turn it off.

| Key | Contents |
|---|---|
| `from`, `to` | The first and the last version |
| `access` | Optional: `unchecked-allowlist`. The server has the allowlist, but it cannot examine the accounts of the players. |
| `outgoing` | Optional: a different value for `outgoing` |
| `args` | Optional: more arguments. They are before the arguments of the start. |
| `files` | Optional: more files, or different values for a `properties` file of the definition |

- A rule cannot replace a value with a placeholder. Thus, it cannot remove the port, the password, or a setting.
- A version is a list of numbers with dots. The comparison uses the numbers, so `1.21.9` is older than `1.21.11`.

> [!IMPORTANT]
> With `unchecked-allowlist`, a person can use the name of a different player.
> Each client must show a clear warning before the installation of such a version. `GameDefinition::access_of` gives this value.

Minecraft has two rules:

| Versions | Difference | Reason |
|---|---|---|
| 1.2.5 to 1.6.4 | No examination of the accounts, and no outgoing connections | The old service of Mojang does not operate ([ADR 0006](../adr/0006-game-servers-as-data.md#old-versions-of-minecraft)) |
| 1.7.2 to 1.18.1 | A log configuration and an argument for Java | The security defect Log4Shell in the log library |

## Agreement

If the definition has an `agreement`, the core makes no start plan before the user accepts it.
Thus, a definition can contain the value that tells the game about the approval, for example `eula=true`.

## Sources

| `kind` | Other keys | Origin |
|---|---|---|
| `mojang` | `oldest_version`: the software does not offer an older version | The version list of Mojang |
| `steam-library` | `app`: the number of the game in Steam. `exclude`: the files and directories that the server does not need. `version_file`: a Windows program that contains the version of the game. | The Steam library of the user |

- The software installs the file of Mojang with the name `server.jar`.
- From Steam, the software copies all files other than `exclude`. The list of the necessary files changes between versions, so the definition does not contain it.
- Steam knows only the number of a build. Thus, the software reads the version from `version_file`.

ADR 0006 also lists the source `archive`. It is not in the format, because no game uses it.
The owner decided on 2026-12-28 that Terraria uses the server of the Steam installation. Add `archive` when a game needs it.

## Later extensions

Modpacks come in the release after the first. They need new sources, and a mod loader changes the start.
The format permits this: `source` has a `kind`, and the start is a separate table. A new kind or a new optional table does not change the present definitions.

Do not add a game with a UDP port before the relay supports UDP. See [ADR 0011](../adr/0011-game-server-isolation.md#launcher-and-relay).
