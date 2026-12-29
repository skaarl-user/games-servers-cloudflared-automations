# Glossary

Use one term for one thing. Use these terms in all documents, code comments, commits, and pull requests.

| Term | Meaning |
|---|---|
| Access method | One method of an add-on to make a game server available. Cloudflared has two. |
| Add-on | An optional component that makes a game server available through a network. |
| ADR | Architecture decision record. A document that gives one design decision and its reasons. |
| Allowlist | The list of the players that a game server accepts. |
| Attestation (GitHub) | A signed statement from GitHub about the source code and the workflow of a file. |
| Authenticode signature | A signature that tells Windows the publisher of a program. |
| Backup | A `.zip` file with a copy of the world of one game server. |
| Checksum | The hash that a publisher supplies for a file. The software compares it with the hash of the download. |
| Console | The input and the output of a game server. The software sends commands to it. |
| Core | The Rust library that manages game servers. It does not depend on the GUI. |
| Daemon | The program `gsmd`. It operates in the background and owns the game servers. |
| Default | A value in the program. The software uses it when no override file replaces it. |
| Dependency | A program that an add-on or a game server needs, such as `cloudflared` or Java. |
| Development container | The Linux container that contains all the tools for the build and the checks. |
| DMZ | A router function that sends all unassigned incoming traffic to one computer. |
| Draft release | A GitHub release that the owner did not publish. |
| Feature | A part of a configuration module, for example one game server in the module `servers`. |
| FOSS | Free and open-source software. All persons can use, change, and redistribute it. |
| Game definition | The data file that describes one game to the core. |
| Game server | A program that hosts one game for its players. |
| Git key | The `ed25519-sk` key on a YubiKey that signs the commits of the owner. |
| Headless use | Operation through the command-line interface, without the GUI. |
| Helper | The program `gsm-helper`. It does one task with administrator rights on Windows. |
| Immutable release | A published GitHub release whose files and tag cannot change. |
| Installation method | One procedure that installs a dependency, for example `winget`. The user selects it. |
| Installation test | A test that installs the real dependencies on a computer for tests. |
| Installer | A file of a publisher that installs a program, for example an `.msi` file. |
| Isolation | The limits that stop a game server from reaching the files, the programs, and the network of the user. |
| Isolation test | A test that does the actions of an attacker in the isolation. Each action must fail. |
| Last good version | The last installed version that passed all checks. |
| Launcher | The program `gsm-launcher`. It operates in the isolation, starts one game server, and carries its traffic. |
| Layer | A directory with override files: one for the computer, and one for the user. |
| Local protocol | The messages between the daemon and its clients on the same computer. |
| Manifest | The signed list of the files, hashes, and version of a release. In TUF, it is the targets file with `releases.json`. |
| Metadata | The four signed files of TUF: root, targets, snapshot, and timestamp. |
| Mod | A program from a third party that changes a game. |
| Mod loader | A program that starts a game with mods, such as Fabric or NeoForge. |
| Modpack | A list of mods and settings that operate together. |
| Module | A named group of settings, for example `daemon` or `servers`. |
| Override file | A configuration file that replaces only the values that it contains. |
| Owner | The only developer. The owner makes the product, security, and release decisions. |
| Placeholder | A name in braces in a game definition. The software replaces it with a value of the server. |
| Player | A person who connects to a game server. |
| Port forwarding | A router rule that sends the traffic of one port to one computer. |
| Private file | A file that only its user can read. |
| Quick Tunnel | A temporary Cloudflare tunnel that does not need an account. |
| Relay | The connection that carries the traffic of the players from the daemon into the isolation. |
| Release candidate (RC) | A pre-release build from `develop`. |
| Release key | The Ed25519 key in PIV slot 9c of a YubiKey that signs the manifest of each release. |
| Release signature | The signature that the owner makes with the release key. The updater verifies it. |
| Resolver | The function that finds the address of a host name. |
| Root | The metadata file that lists the permitted release keys. |
| Ruleset | A named list of GitHub rules for branches or tags. |
| Server Manager only | The mode without a network add-on. The software hides all network functions. |
| Setting | A value that the user can change. A game definition lists the settings of its game. |
| Server test | A test that installs the `.msi`, and uses the real game servers from the command line. |
| Session pull request | The pull request from `develop` into `main` for one session. |
| Session | A group of threads that ends with one merge into `main`. |
| SBOM | Software bill of materials. A list of all the components in a program. |
| Source | The origin of a configuration value: the default, or a line in an override file. |
| Start plan | The program, the arguments, and the files for one start of a game server. |
| Stable release | A fully tested release from `main`. |
| Thread | One unit of work with its own branch and pull request. |
| TUF | The Update Framework. A published standard for secure updates. |
| Tunnel | An outgoing connection that carries incoming traffic to a game server. |
| Update channel | A sequence of releases that the updater follows: `stable` or `rc`. |
| UPnP | A protocol that lets software add port forwarding rules to a router. |
| User | A person who installs and operates the software. |
| Version rule | A part of a game definition that changes the start of some versions of the game. |
| Virtual drive | A drive letter that shows a directory as the root of a drive. The command `subst` also makes it. |
| World | The files of a game server that contain the progress of the players. |
| Window station | A Windows object that contains desktops and one clipboard. The user sees only the station `WinSta0`. |
| Windows Sandbox | A temporary, isolated Windows on the same computer. It deletes everything when it closes. |
