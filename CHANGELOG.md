# Changelog

This file records the important changes to the software.
It uses the [Keep a Changelog](https://keepachangelog.com/en/1.1.0/) format and [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
