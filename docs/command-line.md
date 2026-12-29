# Command line

The program `gsm` controls your game servers from a terminal. `gsm` is a working name.
`gsm --help` shows all commands, and `gsm COMMAND --help` shows the options of one command.

The first command starts the daemon in the background. The game servers continue when you close the terminal.

## First server

This example makes a Minecraft server with the name `survival`. For Terraria, use the game `terraria`.

1. Make the server: `gsm create survival minecraft-java`
2. Install its files: `gsm install survival`
   - Minecraft has an agreement for each person who hosts a server. Read it, and then type `yes` to accept it.
   - Terraria uses the server of your Steam installation. Thus, install Terraria with Steam first.
3. If the software tells you that a program is missing, install it. See [Necessary programs](#necessary-programs).
4. Examine the settings: `gsm settings survival`
5. Start the server: `gsm start survival`
6. Permit a player:
   - Minecraft: `gsm console survival whitelist add PLAYER`
   - Terraria: give the password to the player. To see it, use `gsm password SERVER`.
7. Stop the server: `gsm stop survival`

At first, only players on this computer can connect. To permit the players in your local network, use this command:

```sh
gsm config set servers.survival.access local-network
```

A connection through the internet needs a network add-on. The software does not have the add-ons yet.

> [!IMPORTANT]
> Stop the servers before you turn off the computer. Windows gives only some seconds to save the worlds.

## Commands

| Command | Result |
|---|---|
| `gsm games` | Lists the games |
| `gsm versions GAME` | Lists the versions of a game |
| `gsm list` | Lists your servers with their status, version, and port |
| `gsm create SERVER GAME` | Adds a server to the configuration |
| `gsm install SERVER` | Gets the server files. The option `--version` selects an older version. |
| `gsm start SERVER`, `gsm stop SERVER` | Starts or stops a server |
| `gsm console SERVER` | Shows the output of the server, and sends each line that you type. Ctrl+C closes only the view. |
| `gsm console SERVER COMMAND` | Sends one command |
| `gsm log SERVER` | Shows the newest lines of the log. The option `--follow` continues. |
| `gsm password SERVER` | Shows the password for the players. The option `--new` makes a new one. |
| `gsm settings SERVER` | Shows the settings and their permitted values |
| `gsm config show`, `set`, `reset` | Shows or changes the [configuration](configuration.md) |
| `gsm backup create SERVER` | Makes a backup. Stop the server first. |
| `gsm backup list SERVER` | Lists the backups |
| `gsm backup restore SERVER` | Replaces the world with a backup. The software keeps the present world in a different directory. |
| `gsm update SERVER` | Makes a backup, and installs a newer version. It also corrects changed server files. Stop the server first. |
| `gsm remove SERVER` | Deletes a server and its world. The backups stay. |
| `gsm dependency list`, `install` | Shows the installation methods of a program, or uses one of them |
| `gsm daemon status`, `stop` | Shows the daemon, or stops it with all servers |

- If you stop a server, it stays stopped. If a server fails or stops itself, the software starts it again after ten seconds.
  A player with the rights of an operator can also stop a Minecraft server with `/stop`. The software then starts it again.
- If a server does not stop in two minutes, the software asks you. A stop by force can lose the last changes.
- The software keeps the five newest backups of each server. After a removal, delete the old backups yourself.

## Necessary programs

| Game | Program | Name for `gsm dependency` |
|---|---|---|
| Minecraft | Java 8, 17, 21, or 25. The version of Minecraft gives the version of Java. | `java-8`, `java-17`, `java-21`, `java-25` |
| Terraria on Windows | XNA Framework | `xna` |

1. List the methods: `gsm dependency list java-25`
2. Install the program: `gsm dependency install java-25`

Each method shows its source, publisher, version, and necessary rights. On Arch Linux, the software shows the command for `pacman`.

## Old Minecraft versions

The versions 1.2.5 to 1.6.4 cannot examine the accounts of the players. A stranger can thus use the name of a permitted player.
The software shows this warning before the installation, and `gsm versions` marks these versions.
Use such a server only in a network that you trust.

## Scripts

A script has no person who can answer a question. Use these options:

| Command | Option |
|---|---|
| `gsm install`, `gsm update` | `--accept-agreement URL`, with the address of the agreement that you read and accept |
| `gsm install`, `gsm update` | `--accept-unchecked-players`, for the old Minecraft versions |
| `gsm stop` | `--force`. The software first waits for a correct stop. |
| `gsm remove`, `gsm backup restore` | `--confirm SERVER`, with the name of the server |
| `gsm dependency install` | `--method METHOD` |

The exit code is 0 after a correct result, 1 after an error, and 2 after an incorrect command line.

## Linux without a screen

- The daemon needs the environment variable `XDG_RUNTIME_DIR`. A sign-in with `systemd` sets it.
- When you sign out, `systemd` stops your programs. To keep the servers, use `loginctl enable-linger` one time.
- The memory limit needs `systemd`. On a system without it, the software tells you that there is no limit.

## If something does not operate

1. Read the message. It tells you the cause and the next step.
2. Examine the log of the server: `gsm log SERVER`
3. Examine the log of the daemon. The [directories](architecture/README.md#directories) show its location.

If the software tells you that a server file changed, a program or a defect changed it. `gsm update SERVER` installs the correct file again.
