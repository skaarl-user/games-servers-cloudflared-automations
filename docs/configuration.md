# Configuration

The software has safe defaults. An override file replaces only the values that it contains.
The design is in [ADR 0008](adr/0008-configuration-layers.md). `gsm` is a working name.

## Show the configuration

```sh
gsm config show            # The final values
gsm config show --sources  # The final values, and the file and the line of each value
```

If a file contains an error, the command shows the file, the line, and the key of each error. It then shows no values.

## Change the configuration

```sh
gsm config set servers.survival.memory_mib 4096  # Writes one value
gsm config reset servers.survival.memory_mib     # Uses the default or the value of a different file again
```

- These commands write only the files `50-gui.conf` in the layer of the user. The GUI also uses these files.
- The software examines the full configuration first. If the new value is not correct, it does not change the file.
- If a later file replaces the value, the command shows the name of this file.
- A server that operates uses the new value after its next start.

You can also change the files with a text editor. The software reads them again before each operation.

## Location of the files

| Layer | Windows | Linux |
|---|---|---|
| Computer | `%ProgramData%\gsm\config` | `/etc/gsm` |
| User | `%APPDATA%\gsm\config` | `$XDG_CONFIG_HOME/gsm`, or `~/.config/gsm` |

Each layer accepts these two paths:

- `<module>.d/NN-name.conf`
- `<module>.d/<feature>.d/NN-name.conf`

`NN` is two digits. A name can contain letters, digits, hyphens, and underscores.

## Order

The last value wins. The software reads the files in this order:

1. The layer of the computer, and then the layer of the user.
2. In each layer, the files of a module, and then the files of its features.
3. In each directory, the byte order of the file names.

A list replaces the earlier list. The software does not combine lists.

## Settings

| Module | Key | Values | Default |
|---|---|---|---|
| `daemon` | `start_with_system` | `true`, `false` | `false` |
| `daemon` | `log_level` | `"error"`, `"warn"`, `"info"`, `"debug"`, `"trace"` | `"info"` |
| `network` | `dns` | `"quad9"`, `"system"` | `"quad9"` |
| `updates` | `channel` | `"stable"`, `"rc"` | `"stable"` |
| `addons` | `selected` | A list of `"cloudflared"`, `"tailscale"`, `"upnp"`, `"port-forwarding"`, `"dmz"` | `["cloudflared"]` |
| `servers.<name>` | `game` | The identifier of a game, for example `"minecraft-java"` | None. This value is necessary. |
| `servers.<name>` | `access` | `"this-computer"`, `"local-network"` | `"this-computer"` |
| `servers.<name>` | `port` | 1024 to 65535 | The usual port of the game |
| `servers.<name>` | `memory_mib` | 512 to 1048576 | 2048 |
| `servers.<name>.settings` | See [below](#settings-of-the-games) | | |

- Each game server is one feature of the module `servers`.
- A server name has a maximum of 32 characters: `a` to `z`, `0` to `9`, and hyphens. Windows device names such as `con` are not permitted.
- `gsm create` writes `game`, and also `port` if a different server already uses the usual port.
- At this time, no function uses `start_with_system`, `channel`, and `selected`. Later sessions add these functions.

Do not write a password or a token into these files.

## Settings of the games

`gsm settings SERVER` shows the settings of a server with their permitted values.

| Game | Key | Values | Default |
|---|---|---|---|
| Minecraft | `max_players` | 1 to 1000 | 20 |
| Minecraft | `difficulty` | `"peaceful"`, `"easy"`, `"normal"`, `"hard"` | `"easy"` |
| Minecraft | `game_mode` | `"survival"`, `"creative"`, `"adventure"` | `"survival"` |
| Minecraft | `description` | A text with a maximum of 59 characters | `"A Minecraft Server"` |
| Minecraft | `view_distance` | 3 to 15 | 10 |
| Minecraft | `seed` | A text with a maximum of 64 characters. Only for a new world. | Empty: a random world |
| Terraria | `max_players` | 1 to 255 | 8 |
| Terraria | `world_size` | `"small"`, `"medium"`, `"large"`. Only for a new world. | `"medium"` |
| Terraria | `difficulty` | `"classic"`, `"expert"`, `"master"`, `"journey"`. Only for a new world. | `"classic"` |
| Terraria | `seed` | A text with a maximum of 64 characters. Only for a new world. | Empty: a random world |

A text can contain letters without accents, digits, spaces, and symbols of the English keyboard, but not `\`.

## Example

The file `servers.d/survival.d/50-local.conf` contains the settings of one game server:

```toml
game = "minecraft-java"
memory_mib = 4096
```

The same file can contain the settings of the game:

```toml
[settings]
max_players = 10
difficulty = "normal"
```

The file `servers.d/50-local.conf` with a table gives the same result:

```toml
[survival]
game = "minecraft-java"
memory_mib = 4096
```
