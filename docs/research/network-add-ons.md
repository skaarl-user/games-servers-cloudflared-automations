# Network add-ons

Date: 2026-12-28. This document is research, not a decision.
Some facts come from two PowerShell scripts that an earlier project used for Terraria. They are prototypes, and their tests are not recorded.

## Protocols and player software

| Add-on | Protocols | Software for each player | Confirmed |
|---|---|---|---|
| Cloudflare Tunnel, public hostname | HTTP, HTTPS, and TCP. UDP is not in the list. | For TCP: `cloudflared` | Yes [1][2] |
| Tailscale Funnel | TLS only, on ports 443, 8443, and 10000 | Not confirmed | In part [3] |
| Tailscale private network | Not confirmed | Not confirmed | No |
| UPnP and port forwarding | Not confirmed | Not confirmed | No |

Tailscale Funnel also has bandwidth limits that the user cannot change [3].

## Quick Tunnels

A Quick Tunnel is a temporary Cloudflare tunnel. The user does not need an account or a domain.

- Cloudflare supplies Quick Tunnels only for tests and development. There is no uptime guarantee [4].
- The hostname changes each time that the tunnel starts [4].
- One tunnel permits a maximum of 200 requests at the same time [4].
- All persons who have the address can connect to the service [4]. The game server thus needs a password.
- The documentation of Quick Tunnels does not describe TCP. The prototype used it, so test this before you depend on it.

A permanent TCP hostname needs a Cloudflare account and a domain on Cloudflare [2].

## Player steps for a TCP tunnel

1. The player installs `cloudflared`.
2. The player starts `cloudflared access tcp --hostname <hostname> --url 127.0.0.1:<port>`.
3. The player connects the game to `127.0.0.1` and the same port.
4. The player keeps `cloudflared` open during the game.

If a different program uses the port on the player's computer, the player must select another port.
The Minecraft mod Modflared says that a player does not have to install `cloudflared` separately. The mod Cloudflared shares a world. Nobody examined them.

## Terraria server

- The default port is TCP 7777 [5].
- The configuration file accepts `world`, `port`, `maxplayers`, `password`, `upnp`, and `secure` [5].
- The parameter `-config <file>` selects the configuration file. The parameter `-noupnp` stops the UPnP function [5].
- The command `exit` saves the world and stops the server. The command `exit-nosave` does not save [5].
- The Steam installation includes the server. A separate download is also available, and there is a Linux server [5].

The prototype also used these facts. Confirm them:

- The default server path is `C:\Program Files (x86)\Steam\steamapps\common\Terraria\TerrariaServer.exe`.
- The user can put Steam games in a different library. The file `steamapps\libraryfolders.vdf` lists the libraries.
- The local worlds are in `Documents\My Games\Terraria\Worlds`. A Steam Cloud world is not in this folder.

## Design ideas from the prototype

- Wait until the server listens on its port. Then start the tunnel.
- Use the local metrics address of `cloudflared` to find the hostname and the tunnel status.
- Use a separate configuration file for the tunnel, so that a user configuration cannot change it.
- Require a server password. Make a strong one if the user does not type one.
- The configuration file contains the password. Delete the temporary file after the server reads it.
- Keep UPnP off until the user selects it. Show that it opens a port on the router to the internet.
- Do not stop the server by force, because the world can lose data. Send `exit`, and then close the tunnel.
- Give the address and the password to the user separately.

## Minecraft Java Edition

- If a server needs a mod, the player must also have this mod. If not, the connection stops with a list of the missing mods.
- Nobody recorded the ports, the server types, and the start procedure at this time.

## Sources

1. [Cloudflare Tunnel routing](https://developers.cloudflare.com/tunnel/concepts/routing/)
2. [Cloudflare arbitrary TCP](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/non-http/cloudflared-authentication/arbitrary-tcp/)
3. [Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel)
4. [Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/)
5. [Terraria server, Terraria Wiki](https://terraria.wiki.gg/wiki/Server). This is not vendor documentation.
