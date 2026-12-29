# Game server manager

This software hosts and manages game servers. It is written in Rust and has a GUI.

> [!IMPORTANT]
> This software is in development. There is no release at this time.
> The command line can host Minecraft and Terraria servers. The GUI, the network add-ons, and the updates do not exist yet.

## What the software will do

- Install, configure, start, stop, monitor, and update game servers.
- Operate fully without a network add-on.
- Supply a command-line interface for computers without a screen.
- Update itself, and accept only updates that the owner signed.

## First release

- Games: Minecraft Java Edition and Terraria (Steam version).
- Operating systems: Windows 11 and Arch Linux.

The [product decisions](docs/product-decisions.md) give the full scope and the later stages.

## Network add-ons

The add-ons are optional. The user selects them during installation.

| Add-on | Purpose | Selected by default |
|---|---|---|
| Cloudflared | Connects a game server through Cloudflare Tunnel | Yes |
| Tailscale | Connects a game server through a private network | No |
| UPnP | Adds the port forwarding rules to the router | No |
| Port forwarding | Helps the user to set the router rules | No |
| DMZ | Gives instructions and a security warning only | No |

An add-on cannot carry the traffic of all games. The software will tell the user before setup.

## Documentation

- [Documentation index](docs/README.md)
- [Product decisions](docs/product-decisions.md)
- [Command line](docs/command-line.md)
- [Configuration](docs/configuration.md)
- [Development container and checks](docs/setup/development.md)
- [Builds and releases](docs/setup/builds.md)
- [Glossary](docs/glossary.md)
- [Changelog](CHANGELOG.md)
- [Permanent rules for Claude threads](CLAUDE.md)

## Branches

| Branch | Purpose |
|---|---|
| `main` | The default branch. Stable releases come from this branch. |
| `develop` | The integration branch. Release candidates come from this branch. |
| `claude/<thread-summarized-name>` | The branch for one thread |

## License and disclaimer

Copyright (C) 2026 SkaarlK

This software is free software under the GNU Affero General Public License, version 3 or later (`AGPL-3.0-or-later`).
You can use, change, and redistribute it. If you distribute it, you must supply the source code under the same license.
If you let other people use a changed version through a network, you must also offer them its source code.
The [private play exception](LICENSE-EXCEPTION.md) removes this network rule when you play with friends and ask for nothing in exchange.
The full text is in [`LICENSE`](LICENSE).

This software has no guarantee of any kind. You use it at your own risk.
Read the [disclaimer](DISCLAIMER.md) before you use this software.
