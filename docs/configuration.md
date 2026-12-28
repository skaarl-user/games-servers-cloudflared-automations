# Configuration

The software has safe defaults. An override file replaces only the values that it contains.
The design is in [ADR 0008](adr/0008-configuration-layers.md). `gsm` is a working name.

## Show the configuration

```sh
gsm config show            # The final values
gsm config show --sources  # The final values, and the file and the line of each value
```

If a file contains an error, the command shows the file, the line, and the key of each error. It then shows no values.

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
| `servers.<name>` | `memory_mib` | 512 to 1048576 | 2048 |

- Each game server is one feature of the module `servers`.
- A server name has a maximum of 32 characters: `a` to `z`, `0` to `9`, and hyphens. Windows device names such as `con` are not permitted.
- At this time, the software only reads and shows these settings. The functions that use them come in later sessions.

Do not write a password or a token into these files.

## Example

The file `servers.d/survival.d/50-local.conf` contains the settings of one game server:

```toml
game = "minecraft-java"
memory_mib = 4096
```

The file `servers.d/50-local.conf` with a table gives the same result:

```toml
[survival]
game = "minecraft-java"
memory_mib = 4096
```
