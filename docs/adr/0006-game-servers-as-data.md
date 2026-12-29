# 0006: Game servers as data

- Status: Accepted by the owner on 2026-12-28. Changed in Session 5: the sources, the version rules, and the details of the backups. Changed in Session 6: the settings.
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

This example shows the design. The final names are in [the description of the format](../architecture/game-definitions.md):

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
| `source.kind` | `mojang`, `steam-library` |
| `runtime.kind` | `java`, `xna`, `none` |
| `files.format` | `properties`, `text` |
| `access` | `allowlist`, `password`. Only for some old versions: `unchecked-allowlist`. |
| `outgoing` | `none`, `https`. The default is `none`. |

- Each value in braces comes from a fixed list. There are no expressions and no shell.
- The software starts the program directly with a list of arguments, and always in isolation ([ADR 0011](0011-game-server-isolation.md)).
- The software rejects an unknown key in a game definition.
- The definition also lists the [settings](../architecture/game-definitions.md#settings) that the user can change. There are three types: a number, a choice, and a text.
- The user cannot change other values of the game. Each new setting needs a review, because it could decrease the security.

### Sources of the server files

| Game | Source | Verification |
|---|---|---|
| Minecraft | The version list of Mojang | The SHA-1 hash in the version list, through HTTPS |
| Terraria | The server in the Steam library of the user | Steam installs, verifies, and updates it |

- The owner decided on 2026-12-28 that Terraria uses only the Steam library. The server then has the same version as the game of the user.
- To get an older version of Terraria, the user installs it with Steam.
- The first design also had the server archive from `terraria.org`. Its publisher supplies no checksum, and the software does not use it.
- SHA-1 is weak against a collision that its author prepares. Mojang supplies no other hash, and HTTPS protects the list.

The rules for an installation and an update:

- The software copies the Terraria server into the server directory. The isolation gives no access to the Steam library.
- Refuse the files if Steam did not complete an update. Examine this again after the copy.
- Write all new files into a new directory first. Then replace the old files. Thus, a full disk does not damage the installed server.
- Never replace or delete a file in the location of a world.
- Keep the SHA-256 hash of each server file outside the isolation. Examine the files before each start.
- Refuse a version that is older than the installed one, because an older server can damage the world. The user can make a new server for it.

### Old versions of Minecraft

The owner decided on 2026-12-29 that the software offers all versions with a server file. These are the versions from 1.2.5.
Two groups of versions need a [version rule](../architecture/game-definitions.md#version-rules).

**Versions 1.7.2 to 1.18.1** contain a Log4j library with the defect Log4Shell. A text of a player in the log could start a program.
Version 1.18.1 has a different correction from Mojang, but it still contains the old library. Version 1.18.2 is the first one with a corrected library.

- Our rule combines the two methods in the instructions of Mojang [2]: a log configuration, and an argument for Java.
- We wrote one log configuration for all these versions. It ignores each line of the log that contains `${`.
- [Our tests](../research/server-files-and-modpacks.md#tests-of-old-minecraft-versions) show that the attack operates without the rule, and that it fails with the rule.
- The isolation limits the damage of other defects in old versions.

**Versions 1.2.5 to 1.6.4** examine the accounts of the players with an old service of Mojang, without encryption.
Two projects that repair old versions say that this service does not operate now [3] [4]. Thus, no player could join.

- The owner decided on 2026-12-29 to offer these versions without the examination of the accounts.
- The allowlist stays. But a person who knows a permitted name can join with it.
- The server gets no outgoing connections, because it does not need them.
- Each client must show a clear warning before the installation. Recommend a network that only the friends of the user can reach, for example Tailscale.

Mojang names Java 16 for the versions 1.17 and 1.17.1. This version of Java gets no security updates, so the software uses Java 17.

### Safe defaults

- A game server listens only in its isolation. The daemon opens the port for the players.
- This port is only on `127.0.0.1` until the user selects a different access.
- Minecraft uses the allowlist and online mode, other than in the [old versions](#old-versions-of-minecraft). Terraria gets a random password.
- The user must accept the Minecraft agreement for each server. The software never accepts it without the user.
- The software keeps passwords in private files. It does not put them on a command line.

### Updates and backups

- Stop the server before an update. Then copy the world into a backup.
- Keep the backups outside the isolation, so that a hacked game server cannot change them.
- Reason: an older Minecraft server cannot open a world that a newer server changed [1].
- Keep the five newest backups for each server. Never delete a world without the approval of the user.
- A backup is a `.zip` file, so the user can also open it without our software. Its name contains the time and the version of the server.
- A backup must contain the full world. If it is not complete, keep the old backups, and stop the update.
- A restoration does not delete the present world. The software moves it into a new directory in the server directory.
- Refuse a backup from a newer server.

## Effects

- A new game with the same functions needs only one new file and its tests.
- A user cannot add a game in the first release.
- The data of Mojang gives the Java version for each server. Minecraft 26.4.1 needs Java 25.
- On Windows, the Terraria server needs the XNA Framework of Microsoft ([research](../research/dependency-installation.md#xna-framework)).
- The first release supports only the normal Minecraft server. Mods and other server types can come later.

## Sources

1. [Minecraft 26.4 for server owners](https://www.gameserverkings.com/knowledge-base/minecraft/minecraft-26-4-server-update/). This is not vendor documentation.
2. [Log4Shell, Mojang](https://www.minecraft.net/en-us/article/important-message--security-vulnerability-java-edition)
3. [Legacy Online Fixes](https://github.com/elyby/legacy-online-fixes). This is not vendor documentation.
4. [OnlineModeFix](https://github.com/craftycodie/OnlineModeFix). This is not vendor documentation.
