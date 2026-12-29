# Server files and modpacks

Date: 2026-12-28, with the [tests of old Minecraft versions](#tests-of-old-minecraft-versions) from 2026-12-29. This document is research, not a decision.
It shows how the software can get the server files for each version and modpack.

"Tested" means that we did the action in the cloud environment, on Linux.
In the first part, we did not start a Minecraft server, because a person must accept its agreement first. No test used Windows or our isolation.
The owner accepted the agreement for our tests on 2026-12-29.

## Result

| Source | Automatic | Account or key | Published hash | Result |
|---|---|---|---|---|
| Minecraft without mods | Yes | No | SHA-1 | Tested: the hash was correct |
| Modrinth modpack | Yes | No | SHA-1 and SHA-512 | Tested: 36 files, all hashes correct |
| FTB modpack | Yes, without the FTB installer | No | SHA-1, SHA-256, and SHA-512 | Tested: 588 of 7,301 files, all hashes correct |
| CurseForge modpack | No. The user downloads one file in the browser. | A key is necessary for the automatic method | Not found for the browser method | Terms read |
| Terraria | Yes, from the Steam library | Steam | Steam does the check | Tested with an artificial Steam library. Not tested with a real one. |
| tModLoader | Yes, from Steam | Steam | Steam does the check | Not tested |

## Minecraft without mods

The version list of Mojang gives each version, its server file, and its Java version. We read the data of all 105 releases:

- 99 releases have a server file. The oldest is 1.2.5.
- The releases 1.0 to 1.2.4 have no server file in the list.

| Minecraft | Java in the data |
|---|---|
| 26.x | 25 |
| 1.20.5 to 1.21.11 | 21 |
| 1.18 to 1.20.4 | 17 |
| 1.17 and 1.17.1 | 16 |
| 1.16.5 and older | 8. The data of some old versions has no value. |

- One computer can thus need more than one Java version. Each server must use its own version.
- Versions 1.7 to 1.18 have the Log4Shell defect. Mojang gives a start argument or a configuration file for each version [1].
- Version 1.18.1 corrects the defect [1]. It still contains the old library. See the [tests](#tests-of-old-minecraft-versions).
- The agreement permits a person to install and operate the server. It does not permit us to distribute the server file [2].
- Thus, always download the file from Mojang. Do not put it in our releases.
- 67 server files are at `piston-data.mojang.com`, and 32 older files are at `launcher.mojang.com`.

### Tests of old Minecraft versions

The versions contain these log libraries. We read them in the server files:

| Minecraft | Log4j |
|---|---|
| 1.2.5 to 1.6.4 | None |
| 1.7.2 to 1.11.2 | 2.0-beta9 |
| 1.12 to 1.16.5 | 2.8.1 |
| 1.17 to 1.18.1 | 2.14.1 |
| 1.18.2 and later | 2.17.0 or later |

We sent the text `${jndi:ldap://127.0.0.1:…}` to each server with the console command `say`. A small program counted the LDAP connections.
A player also tried to join with the name `${java:version}`.
The tests used Linux, without a network.

| Versions | Without the correction | With the correction |
|---|---|---|
| 1.7.2, 1.11.2, 1.12.2, 1.16.5 | 3 connections: the attack operates | No connection |
| 1.17.1 | 9 connections: the attack operates | No connection |
| 1.7.10, 1.8.9, 1.9.4, 1.12, 1.13.2, 1.14.4, 1.15.2, 1.18 | Not tested | No connection |
| 1.18.1 | No connection | No connection |
| 1.18.2, 26.4.1 | No connection | Not necessary |

- Each server with the correction saved its world and stopped correctly.
- 1.17.1 operates with Java 17. Mojang names Java 16.
- 1.2.5, 1.3.2, 1.4.7, 1.5.2, 1.6.1, and 1.6.4 start with Java 8, answer a status request, save, and stop.
- In the isolation, 1.2.5, 1.6.4, 1.7.2, 1.12.2, 1.16.5, 1.17.1, 1.18.1, and 26.4.1 passed all tests on Linux.
  1.16.5 and 26.4.1 also passed on Windows Server 2025.
- The versions 1.2.5 to 1.6.4 examine the accounts only through `http://session.minecraft.net`. We could not test this service from the cloud environment.

## Mod loaders

A modpack needs one mod loader. The mod loader changes how the server starts.

| Mod loader | Installation | Start | Test |
|---|---|---|---|
| Fabric | A list of files. No installer is necessary. | One Java class and a list of files | We read the list. The hashes of two files were correct. |
| NeoForge | A Java installer with the option `--installServer` [3] | Java with an argument file that the installer makes | See below |
| Forge | A Java installer, similar to NeoForge | An argument file or one file, by version | Not tested |
| Quilt | Similar to Fabric | Similar to Fabric | Not tested |

The list of Fabric has no hash for two of its eight files. The Fabric download server supplies a separate SHA-256 file for these two.

Test of the NeoForge 21.1.268 installer:

- The SHA-256 hash from the NeoForge server was correct. The hash and the file come from the same server.
- The installer downloaded the libraries and the Minecraft server. It used one process and started no other program.
- It made `run.sh`, `run.bat`, `unix_args.txt`, and `win_args.txt`.
- It did not complete, because the cloud environment blocks `launchermeta.mojang.com`. **The last steps are not tested.**

The software does not need `run.bat`. It can start Java directly with `win_args.txt` or `unix_args.txt`.

## Modrinth

- The service is open. Reading needs no key. The limit is 300 requests in one minute for each address [4].
- The software must send its name in the `User-Agent` header [4].
- A modpack is one `.mrpack` file. It contains a list of files with addresses and hashes, and a directory with settings.
- The list also gives the versions of Minecraft and the mod loader.
- Each file has a value for the server: `required`, `optional`, or `unsupported`. The software does not download the `unsupported` files.

We examined the 100 search results of the service for modpacks. We then read the newest file of 16 popular modpacks:

- 35 of the 100 modpacks say that they do not support a server. The software must hide or mark them.
- Two modpacks marked all of their more than 300 files as `required`. The author possibly did not set the values.
- One modpack marked two mods for the client as `required`. Fabric ignores such mods on a server.
- NeoForge and Forge can stop with an error in this condition [5].
- Eight of the 16 modpacks contain mods in the settings directory. These mods have no separate hash, but the hash of the `.mrpack` file includes them.

We downloaded the server files of the Cobblemon modpack: 192 MB in 3 seconds.

## FTB

The FTB installer is a small download program. Its data comes from a public service that our software can also use.

- FTB permits other launchers to use this service, and says that it will not remove this access [6].
- FTB asks for a `User-Agent` header with a name [6]. It prefers that users use its own app [6].
- The service gives the versions of Minecraft, the mod loader, and Java, and the recommended memory.
- Each file has three hashes, and a mark for files that only the client needs.

We examined StoneBlock 4, version 1.26.0, number 100682:

- The server has 7,301 files, 1.04 GB in total.
- 388 of the server mods have an address at CurseForge. All 388 also have a second address at FTB.
- We downloaded these 388 mods from FTB, and 200 other files. All SHA-512 hashes were correct.

The FTB installer for Windows contains a certificate of "Feed The Beast Ltd". We did not verify the signature.
Our software can do the same work without this program. Thus, we do not have to run it.

## CurseForge

The author of a modpack can add a server file, for example `ServerFiles-8.8.zip` for All the Mods 10. Not all authors do this.

### The automatic method has a legal problem

- The programming interface needs a key. A request without a key gave the status 403 (tested).
- From 2026-07-16, CurseForge requires the key also for downloads from its file server [7]. Our request without a key got a redirect, and we did not follow it.
- The key "is non-transferable and may not be shared with any third party" [8].
- The terms do not permit saved data, a proxy server, or a product that competes with CurseForge [8].
- CurseForge can end the access after 30 days without a cause [8].

| Method | Result |
|---|---|
| Our key in the program | Not permitted. All persons could read the key. Our rules also forbid it. |
| Our key on our own server | It needs a server, and the terms do not permit a proxy server |
| Each user gets a key and types it in our software | Possible as an option. See [below](#a-key-from-the-user). |
| **The user downloads the server file in the browser** | Permitted without a key. The user selects the file in our software. |
| Read the mods from the user's launcher | Possible for modpacks without a server file. The software must find and remove the mods for the client. Not examined. |

Some other launchers contain a key. We did not find a written permission for this.

### A key from the user

The owner proposed this method. An existing server tool uses it: each user makes a key in the CurseForge console [17].

- Our software contains no key, and we share no key.
- The service has a field for the hashes of each file [10]. The software can thus possibly verify the download.
- The user needs a developer account. This is difficult for a person who is not a coder.
- CurseForge deletes accounts of persons who are not game developers and did not ask for a key [10].
- CurseForge also has an application form for developers of other software, and it examines each application [9].
- The terms do not say clearly if a user can have a key for the software of a different person. Ask CurseForge first.
- Authors can block downloads by other software. The browser method is then still necessary.
- Keep the key in a private file, outside the isolation. Send it only to the CurseForge hosts, and not after a redirect to a different host.

The owner decided on 2026-12-28: the browser method is the default, and the key is an option. Nobody tested the key method.

### The browser method

1. The software opens the CurseForge page of the modpack.
2. The user downloads the server file.
3. The user selects this file in our software.
4. The software finds the Minecraft version and the mod loader. If it cannot find them, it asks the user.
5. The software installs the mod loader itself. It does not start `startserver.bat`.

- We found no published hash for this file. The software can only save its own hash after the import.
- `CLAUDE.md` requires a signature or a published checksum before we run a downloaded file. **The owner must decide about this exception.**
- We did not examine a real server file. CurseForge does not have one format for all authors.

## Security

Mods are programs from unknown persons. A correct hash shows only that the file did not change. It does not show that the file is safe.

- In October 2026, a security service reported 34 projects with malware on CurseForge and Modrinth [11]. This is not vendor documentation.
- The isolation of [ADR 0011](../adr/0011-game-server-isolation.md) is thus more important for mods than for the normal server.
- Do the installation of the mod loader in the isolation also. It is a downloaded program.
- Do not start scripts from a modpack. They can download and start other programs.
- The isolation does not protect the players. They install the same mods on their own computers, without our software.
- Verify the hash of each mod before each start, and not only the hash of `server.jar`.
- Examine each path in a modpack. A file must not go outside the directory of the server.

## Network

- The daemon carries only TCP. Some mods need UDP. For example, Simple Voice Chat uses UDP port 24454 [12].
- Such a mod does not operate through Cloudflared or through our relay. The game continues without it.
- Each player must have the same modpack. The software can show its name, version, and page.

## "Open to LAN"

The client of the player hosts the world. Our software only supplies a tunnel to the port on `localhost`.

- This needs no server files, no Java, and no modpack support. It operates with each launcher.
- The world is available only while the host plays.
- The game shows a port, and the user types it in our software.
- **The game is not in our isolation.** A stranger can attack a program that can read the files of the user.
- ADR 0011 applies to game servers that our software starts. The owner must decide if we permit this function.
- With Cloudflared, each player also needs `cloudflared`. A private Tailscale network is safer, because strangers cannot connect.

Nobody tested this function with a tunnel.

## Terraria

The Steam installation contains the server with the same version. [ADR 0006](../adr/0006-game-servers-as-data.md) already uses this source.

- The user selects an older version in Steam: Properties, then Betas. A third-party page lists only some old versions there [13].
- Steam updates the game and the server together. Players with a different version cannot connect.
- A new version changes the world permanently [13]. Make a backup when the version of the server file changes.
- The separate archive from `terraria.org` is not necessary if each user has the game.

### Mods for Terraria

There is an equivalent of the Minecraft modpacks. It is simpler, because almost all mods are in one place.

| Option | Facts |
|---|---|
| tModLoader | A free program on Steam. The mods come from the Steam Workshop. |
| TShock | A different server for administration. Players use the normal game. |

- tModLoader includes a server. Its "Mod Packs" menu makes `install.txt` and `enabled.json` for a server [14].
- `install.txt` lists the mods to download, and `enabled.json` lists the active mods [14].
- The user can install tModLoader and the mods in Steam. Our software then needs no download.
- The stable version of tModLoader uses Terraria 1.4.4. The normal game has version 1.4.6.2 [15].
- Thus, a player with the normal game cannot connect to a tModLoader server. Each player needs tModLoader.
- The newest TShock supports Terraria 1.4.5.8, and not 1.4.6.2 [16].

## Comparison with the approved design

These parts agree with the design:

- Java starts directly, without a script. The isolation, relay, backup, and agreement stay the same.
- The outgoing access `https` is sufficient for the downloads that we saw.
- A game definition can describe a tModLoader server.

These parts need a change of ADR 0006, and the approval of the owner:

| Change | Reason |
|---|---|
| New sources: `modrinth`, `ftb`, and `file` | A modpack is a list of many files |
| A mod loader as a separate part, with its own start arguments | The start depends on the mod loader and not on the game |
| One preparation step in the isolation | The NeoForge and Forge installers are programs |
| A hash list for each server | The present rule includes only the server file |
| New hosts in [ADR 0009](../adr/0009-http-and-dns.md) | Modrinth, FTB, Fabric, NeoForge, and Forge |
| A backup of the world and the mods together | A world can need the exact mods |

Existing tools can also install modpacks, for example `mrpack-install`. We do not recommend them.
They are additional downloaded programs, and the work is small: read a list, download, and compare the hashes.
Use the formats and the services of the providers, but not their programs.

## Recommendation

On 2026-12-28, the owner decided that modpacks come in the release after the first. The other items are recommendations.

| Stage | Contents |
|---|---|
| First release | Minecraft without mods. Terraria from the Steam library only. The owner decided on 2026-12-29 to offer all Minecraft versions with a server file. |
| Next release, part 1 | Modrinth and FTB, with Fabric and NeoForge |
| Next release, part 2 | Import of a CurseForge server file. Forge, and older Minecraft versions with the corrections of Mojang. |
| Later | tModLoader, when it supports the current game. "Open to LAN", if the owner accepts the risk. |

- Write the game definition format in Session 4 so that a mod loader can be added later. Do not write the code for it before it is necessary.
- Modrinth and FTB are first, because they are fully automatic and supply good hashes.

## Tests that are necessary

- Start a server with Fabric and a server with NeoForge in the isolation, on Windows and on Linux.
- Complete the NeoForge installer in the isolation. In AppContainer, the child process rule and the Java problem of ADR 0011 also apply.
- Import a real CurseForge server file.
- Find the server in a real Steam library, and start it in the isolation.

## Sources

Items 5, 11, 13, 15, 16, and 17 are not vendor documentation. We read items 8 to 10 directly, and the other pages only through a search service.

1. [Log4Shell, Mojang](https://www.minecraft.net/en-us/article/important-message--security-vulnerability-java-edition)
2. [Minecraft agreement](https://www.minecraft.net/en-us/eula)
3. [NeoForge server](https://docs.neoforged.net/user/docs/server/)
4. [Modrinth interface](https://docs.modrinth.com/api/)
5. [Client mods on a server](https://space-node.net/blog/modded-server-wont-start-client-side-mods-fix-2026)
6. [FTB API policy](https://www.feed-the-beast.com/blog/p/ftb-api)
7. [Keys for CurseForge downloads](https://blog.curseforge.com/introducing-api-key-authentication-for-curseforge-file-downloads/)
8. [CurseForge API terms](https://support.curseforge.com/support/solutions/articles/9000207405-curseforge-3rd-party-api-terms-and-conditions)
9. [CurseForge key application](https://support.curseforge.com/support/solutions/articles/9000208346-about-the-curseforge-api-and-how-to-apply-for-a-key)
10. [CurseForge interface](https://docs.curseforge.com/rest-api/)
11. [Malware report, October 2026](https://modgrade.com/articles/modrinth-curseforge-malware-october-2026)
12. [Simple Voice Chat](https://modrepo.de/minecraft/voicechat/wiki/troubleshooting)
13. [Old Terraria versions](https://senseos.gg/guides/terraria/retro-versions/)
14. [tModLoader server tools](https://docs.tmodloader.net/docs/stable/md__github_workspace_src_t_mod_loader__terraria_release_extras__dedicated_server_utils__r_e_a_d_m_e.html)
15. [Status of tModLoader](https://1up-servers.com/en/blog/is-tmodloader-updated-for-1-4-5/)
16. [TShock and Terraria 1.4.6](https://www.gameserverkings.com/blog/terraria-crossplay-phase-two/)
17. [CurseForge modpacks, docker-minecraft-server](https://docker-minecraft-server.readthedocs.io/en/latest/types-and-platforms/mod-platforms/auto-curseforge/)
