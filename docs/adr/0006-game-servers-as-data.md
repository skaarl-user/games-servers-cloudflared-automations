# 0006: Game servers as data

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

- The core must not contain special code for one game.
- The first release supports Minecraft Java Edition and Terraria. The facts are in [the research](../research/network-add-ons.md).
- A new game version can arrive on each day. The players then cannot connect to an old server.
- The software must verify a publisher signature or a published checksum before it runs a downloaded file.

## Options

| Option | Advantages | Disadvantages |
|---|---|---|
| One Rust module for each game | Full freedom | Special code grows with each game |
| Scripts or plug-ins | A user can add a game | The software would run code that nobody verified |
| One data file for each game, with a small number of fixed functions | Easy to examine and test | A very different game can need a new fixed function |

## Decision

Describe each game in one TOML file, the game definition. The definitions are a part of the program.

This example shows the design. The implementation session selects the final names:

```toml
id = "minecraft-java"
name = "Minecraft Java Edition"
source = { kind = "mojang" }
runtime = { kind = "java", version = "from-source" }
start = { program = "{java}", args = ["-Xmx{memory_mib}M", "-jar", "server.jar", "--nogui"] }
stop = { console = "stop", timeout_seconds = 120 }
ready = { port = "game" }
backup = ["world"]
access = "allowlist"
outgoing = "https"
agreement = { url = "https://aka.ms/MinecraftEULA", file = "eula.txt" }

[[ports]]
id = "game"
protocol = "tcp"
default = 25565

[files."server.properties"]
format = "properties"
server-ip = "127.0.0.1"
server-port = "{ports.game}"
online-mode = "true"
white-list = "true"
enforce-whitelist = "true"
enable-rcon = "false"
```

### Fixed functions

| Function | First values |
|---|---|
| `source.kind` | `mojang`, `steam-library`, `archive` |
| `runtime.kind` | `java`, `xna`, `none` |
| `files.format` | `properties` |
| `access` | `allowlist`, `password` |
| `outgoing` | `none`, `https`. The default is `none`. |

- Each value in braces comes from a fixed list. There are no expressions and no shell.
- The software starts the program directly with a list of arguments, and always in isolation ([ADR 0011](0011-game-server-isolation.md)).
- The software rejects an unknown key in a game definition.

### Sources of the server files

| Game | Source | Verification |
|---|---|---|
| Minecraft | The version list of Mojang | The SHA-1 hash in the version list, through HTTPS |
| Terraria, with Steam | The `TerrariaServer` file in the Steam library | Steam installs and updates it |
| Terraria, without Steam | The server archive from `terraria.org` | A SHA-256 hash in the game definition |

- For Terraria, recommend the Steam library. The server then has the same version as the game of the user.
- We found no published checksum for the Terraria archive. Thus, the owner's release contains the hash.
- SHA-1 is weak against a collision that its author prepares. Mojang supplies no other hash, and HTTPS protects the list.

### Safe defaults

- A game server listens only in its isolation. The daemon opens the port for the players.
- This port is only on `127.0.0.1` until the user selects a different access.
- Minecraft uses the allowlist and online mode. Terraria gets a random password.
- The user must accept the Minecraft agreement. The software never accepts it without the user.
- The software keeps passwords in private files. It does not put them on a command line.

### Updates and backups

- Stop the server before an update. Then copy the world into a backup.
- Keep the backups outside the isolation, so that a hacked game server cannot change them.
- Reason: an older Minecraft server cannot open a world that a newer server changed [1].
- Keep the five newest backups for each server. Never delete a world without the approval of the user.

## Effects

- A new game with the same functions needs only one new file and its tests.
- A user cannot add a game in the first release.
- A new Terraria archive needs a new release of our software. The Steam source does not have this limit.
- The data of Mojang gives the Java version for each server. Minecraft 26.4.1 needs Java 25.
- On Windows, the Terraria server needs the XNA Framework of Microsoft ([research](../research/dependency-installation.md#xna-framework-on-windows-11)).
- The first release supports only the normal Minecraft server. Mods and other server types can come later.

## Sources

1. [Minecraft 26.4 for server owners](https://www.gameserverkings.com/knowledge-base/minecraft/minecraft-26-4-server-update/). This is not vendor documentation.
