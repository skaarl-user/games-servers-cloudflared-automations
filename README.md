# Game server manager

This software hosts and manages game servers. It is written in Rust and has a GUI.

> [!IMPORTANT]
> This software is in development. There is no release at this time.

## What the software will do

- Install, configure, start, stop, monitor, and update game servers.
- Operate fully without a network add-on.
- Supply a command-line interface for computers without a screen.
- Update itself, and accept only updates that the owner signed.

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
- [Glossary](docs/glossary.md)
- [Changelog](CHANGELOG.md)
- [Permanent rules for Claude threads](CLAUDE.md)

## Branches

| Branch | Purpose |
|---|---|
| `main` | The default branch. Stable releases come from this branch. |
| `develop` | The integration branch. Release candidates come from this branch. |
| `claude/<thread-summarized-name>` | The branch for one thread |
