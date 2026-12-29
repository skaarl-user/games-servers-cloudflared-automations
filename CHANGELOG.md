# Changelog

This file records the important changes to the software.
It uses the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0-rc]

### Added

- The daemon `gsmd`. It owns the game servers, and they continue when the user closes the terminal.
- The commands of `gsm` that install, start, use, stop, back up, update, and remove game servers. See the [user guide](docs/command-line.md).
- The commands of `gsm` that install Java and the XNA Framework.
- The commands `gsm config set` and `gsm config reset`.
- The settings of each game, for example the number of players and the difficulty.
- A question before the installation of a game with an agreement, and a warning for Minecraft versions without account checks.
- The daemon saves the worlds when Windows stops.

### Changed

- The early test installer for Windows also contains the daemon and the launcher. Its shortcut opens a window for the commands.

## [0.1.0-rc]

### Added

- The configuration layers, with an error message for each incorrect value.
- The command `gsm config show`, and the option `--sources` that shows the file of each value.
- The isolation of game servers on Windows and Linux. No command uses it yet.
- The definitions of Minecraft Java Edition (1.2.5 to the newest version) and Terraria. No command uses them yet.
- The installation of the server files from Mojang and from the Steam library, with a check of each file.
- The backups of the worlds, and their restoration.
- A correction for the security defect Log4Shell in Minecraft 1.7.2 to 1.18.1.
- The installation methods for Java, the XNA Framework, `cloudflared`, and Tailscale. No command uses them yet.
- An early test installer for Windows. It contains only the program `gsm`.
