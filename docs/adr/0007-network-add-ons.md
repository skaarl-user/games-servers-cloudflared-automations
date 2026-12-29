# 0007: Network add-ons

- Status: Accepted by the owner on 2026-12-28
- Date: 2026-12-28

## Context

- The add-ons are optional, and the core must operate without them.
- The software must tell the user before setup if an add-on cannot carry the game traffic.
- The facts and sources are in [the research](../research/network-add-ons.md).

## Options

| Option | Advantages | Disadvantages |
|---|---|---|
| Dynamic plug-ins | An add-on is a separate file | The software would load code while it operates. This is a large attack surface. |
| One module for each add-on in one crate | Simple, and the compiler examines it | The code of all add-ons is in the program |

## Decision

Put all add-ons in the crate `gsm-addons`. Each add-on has a data record and a small number of functions.

### Data record

| Access method | Protocols | Each player needs | Account of the user | Open to the internet |
|---|---|---|---|---|
| Cloudflared, permanent hostname | TCP, HTTP | `cloudflared` for TCP | Cloudflare account and a domain | Yes, through Cloudflare |
| Cloudflared, Quick Tunnel | HTTP. TCP is not in the documentation. | `cloudflared` for TCP | None | Yes, through Cloudflare |
| Tailscale, private network | TCP, UDP | Tailscale and an account | Tailscale account | No |
| UPnP | TCP, UDP | Nothing | None | Yes, directly |
| Port forwarding | TCP, UDP | Nothing | None | Yes, directly |
| DMZ | TCP, UDP | Nothing | None | Yes, all ports |

- A pure function in the core compares this table with the ports of the game. The two games use only TCP.
- Do not supply Tailscale Funnel in the first release. It carries only TLS, and the two games do not use TLS.
- Show Quick Tunnels as "for tests only". Offer them for TCP only after a test shows that they operate.
- The source code of `cloudflared` accepts TCP for a Quick Tunnel, but nobody tested the Cloudflare service.

### Functions

Each add-on supplies: `check`, `start`, `status`, `stop`, and `player_steps`.

- The add-on connects to the port of the daemon, not to the game server ([ADR 0011](0011-game-server-isolation.md)).
- The add-on starts after the server listens on its port. The add-on stops before the server stops.
- The daemon removes the UPnP mappings when the server stops. Each mapping also has a limited lease time.
- At its start, the daemon removes mappings that stayed after a failure.
- For port forwarding and DMZ, the software gives instructions only. DMZ also shows a security warning.
- The software gives the Cloudflare token to `cloudflared` through a private file (`--token-file`).
- The software uses its own configuration for `cloudflared`. It does not read or change the configuration of the user.

### Selection

- The installer writes the selection. On Linux, the software asks at the first start.
- If an add-on is not selected, the GUI and the command line do not show it. The daemon refuses its commands.
- If no add-on is selected, the software shows the alert one time and uses "Server Manager only" mode.
- In this mode, the software shows no tunnel and no network function. The user can select only "this computer" or "local network".
- The user can change the selection later in the settings.

### Dependencies

The crate `gsm-deps` finds the installation methods for `cloudflared`, Tailscale, Java, and the XNA Framework.

- Each method is a data record: source, publisher, version, administrator requirement, and update method.
- On Windows 11, recommend `winget`. On Arch Linux, show the `pacman` command, and do not start it.
- For a direct download, verify the publisher signature or the published checksum. If the check fails, stop.
- Never install a package manager.

The thread that built `gsm-deps` added these rules. The facts are in [the research](../research/dependency-installation.md).

- On Windows, offer `winget` and the Windows Installer file of the publisher. Do not offer Chocolatey, Scoop, or Docker.
- Keep the verified file open until the installation ends. Thus, no local program can change it after the check.
- Windows Installer asks for administrator rights. Our software never has them, and it never accepts a license for the user.
- Look for a dependency only in the protected directory that its installer uses. Do not search in `PATH`.

## Effects

- A Minecraft or Terraria player must install a program for Cloudflared and for Tailscale.
- Cloudflared is the default, but a permanent TCP hostname needs a domain. Tell the user this before setup.
- The code of an add-on that is not selected stays in the program, but it does not start.
