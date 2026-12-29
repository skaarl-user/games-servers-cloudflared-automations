# Changelog

This file records the important changes to the software.
It uses the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

### Added

- The daemon `gsmd`. It owns the game servers, and they continue when the user closes the terminal.
- The commands of `gsm` that install, start, use, stop, back up, update, and remove game servers. See the [user guide](docs/command-line.md).
- The settings of each game, for example the number of players and the difficulty.
- A question before the installation of a game with an agreement, and a warning for Minecraft versions without account checks.
- The daemon saves the worlds when Windows stops.
- The configuration layers, with an error message for each incorrect value.
- The commands `gsm config show`, `set`, and `reset`. The option `--sources` shows the file of each value.
- The isolation of game servers on Windows and Linux.
- The definitions of Minecraft Java Edition (1.2.5 to the newest version) and Terraria.
- The installation of the server files from Mojang and from the Steam library, with a check of each file.
- The backups of the worlds, and their restoration.
- A correction for the security defect Log4Shell in Minecraft 1.7.2 to 1.18.1.
- The installation methods for Java, the XNA Framework, `cloudflared`, and Tailscale.
- An early test installer for Windows. It contains the command line, the daemon, and the launcher.
