# 0008: Configuration layers

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

- Each module has safe defaults, and override files replace only the values that they contain.
- The path formats are `<module>.d/NN-name.conf` and `<module>.d/<feature>.d/NN-name.conf`.
- The installer, the GUI, and the user write settings. They must not change the files of each other.

## Options

| Option | Advantages | Disadvantages |
|---|---|---|
| The crate `figment` or `config` | Less code | It has more functions than we need. We must adapt it to our path and error rules. |
| Our own function with the `toml` crate | Small and pure. It gives exact error locations. | We must test it |

## Decision

Write a small pure function in `gsm-core`. The files use the TOML format.

### Order

Later values replace earlier values:

1. The defaults in the program.
2. The computer directory: `%ProgramData%\<product>\config` or `/etc/<product>`.
3. The user directory: `%APPDATA%\<product>\config` or `$XDG_CONFIG_HOME/<product>`.

In each directory, read `<module>.d/*.conf` first. Then read each `<feature>.d` directory. Use the byte order of the names.

### Rules

- A table merges with the earlier table. All other values, also lists, replace the earlier value.
- A file in `<feature>.d` contains only the values of this feature.
- A `.conf` file name must agree with `NN-name.conf`. If it does not, report an error.
- Reject an unknown key, a wrong type, and a value that is out of range.
- Each error contains the file, the line, and the key.
- If the configuration has an error, do not start a game server. Tell the user.
- The GUI writes only `50-gui.conf` in the user directory. The installer writes only `10-installer.conf` in the computer directory.
- If a later file replaces a value of the GUI, the GUI shows the name of this file.
- Never write a password or a token into a configuration file. Put it into a private file.

### Modules

| Module | Contents |
|---|---|
| `daemon` | Start with the system, log level |
| `network` | DNS |
| `updates` | Update channel |
| `addons` | Selected add-ons. Each add-on is one feature. |
| `servers` | Each server is one feature, for example `servers.d/survival.d/50-gui.conf` |

The command `gsm config show --sources` shows the final values and the file of each value.

## Effects

- The same function reads all settings, and a test can use it without files.
- A setting in the computer directory is a default. The user can replace it, because it is not a security limit.
- There is no setting that disables a signature check.
