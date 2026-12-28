# Network add-ons

Date: 2026-12-28. This document is research, not a decision.
Some facts come from two PowerShell scripts that an earlier project used for Terraria. They are prototypes, and their tests are not recorded.

## Protocols and player software

| Add-on | Protocols | Software for each player | Confirmed |
|---|---|---|---|
| Cloudflare Tunnel, public hostname | HTTP, HTTPS, and TCP. UDP is not in the list. | For TCP: `cloudflared` | Yes [1][2] |
| Tailscale Funnel | TLS only, on ports 443, 8443, and 10000 | Not confirmed | In part [3] |
| Tailscale private network | TCP and UDP | Tailscale and an account | Yes [6][12] |
| UPnP and port forwarding | TCP and UDP | None | Not confirmed in vendor documentation |

- Tailscale Funnel also has bandwidth limits that the user cannot change [3].
- A visitor of Tailscale Funnel does not need Tailscale [3]. The game must use TLS, and the two games do not.
- The free Tailscale plan permits six users. The user can also share one computer with other Tailscale users [6][7].

## Quick Tunnels

A Quick Tunnel is a temporary Cloudflare tunnel. The user does not need an account or a domain.

- Cloudflare supplies Quick Tunnels only for tests and development. There is no uptime guarantee [4].
- The hostname changes each time that the tunnel starts [4].
- One tunnel permits a maximum of 200 requests at the same time [4].
- All persons who have the address can connect to the service [4]. The game server thus needs a password.
- The documentation of Quick Tunnels does not describe TCP. The prototype used it, and the source code accepts it. Test it before you depend on it.

A permanent TCP hostname needs a Cloudflare account and a domain on Cloudflare [2].
`cloudflared` 2025.4.0 or later can read the tunnel token from a private file with `--token-file` [8].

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
- On 2026-12-27, the separate download had version 1.4.6.2 [5]. The page gives no checksum.
- The parameter `-ip <address>` selects the listen address [5]. The game uses TCP [5].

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
- The default port is TCP 25565 [13].
- Version 26.4 is from 2026-12-08 [14]. It needs Java 25 [9]. Version 26.4.1 is from 2026-12-17.
- An older server cannot open a world that a newer server changed [9].
- From version 26.3, a new server uses the allowlist by default [10].
- The console command `stop` stops the server. Make sure in a test that it saves the world.
- The Management Protocol is a different control method. It is off by default, and it needs a TLS certificate file [11].
- Nobody examined other server types, such as Paper or Fabric.

## Sources

1. [Cloudflare Tunnel routing](https://developers.cloudflare.com/tunnel/concepts/routing/)
2. [Cloudflare arbitrary TCP](https://developers.cloudflare.com/cloudflare-one/access-controls/applications/non-http/cloudflared-authentication/arbitrary-tcp/)
3. [Tailscale Funnel](https://tailscale.com/docs/features/tailscale-funnel)
4. [Cloudflare Quick Tunnels](https://developers.cloudflare.com/tunnel/get-started/quick-tunnels/)
5. [Terraria server, Terraria Wiki](https://terraria.wiki.gg/wiki/Server). This is not vendor documentation.
6. [Share a private game server, Tailscale](https://tailscale.com/docs/use-cases/personal-or-at-home-use/share-private-game-server)
7. [Free plans, Tailscale](https://tailscale.com/docs/account/manage-plans/free-plans-discounts)
8. [Tunnel run parameters, Cloudflare](https://developers.cloudflare.com/tunnel/advanced/run-parameters/)
9. [Minecraft 26.4 for server owners](https://www.gameserverkings.com/knowledge-base/minecraft/minecraft-26-4-server-update/). This is not vendor documentation.
10. [Minecraft 26.3 for servers](https://space-node.net/blog/minecraft-26-3-server-update-guide-2026). This is not vendor documentation.
11. [Minecraft Java Edition 1.21.9, Mojang](https://minecraft.net/en-us/article/minecraft-java-edition-1-21-9)
12. [Grants syntax, Tailscale](https://tailscale.com/docs/reference/syntax/grants)
13. [Port 25565, ZAP-Hosting](https://zap-hosting.com/en/tools/network/common-ports/25565). This is not vendor documentation.
14. [Release of Minecraft 26.4](https://www.feed-the-mods.com/minecraft-deep-freeze-update-ships-as-java-26/). This is not vendor documentation.
