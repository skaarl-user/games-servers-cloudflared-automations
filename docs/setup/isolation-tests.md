# Isolation tests

The program `gsm-isolation-test` starts itself as a hacked game server. This server tries to reach the files, programs, and networks of the user.
Each action must fail. The list is in [ADR 0011](../adr/0011-game-server-isolation.md#isolation-tests).

The program does these tests in this order:

1. The attacks without isolation. Each action must be possible, because an attack that cannot operate proves nothing.
2. The attacks in the isolation, without and with outgoing connections.
3. The start and the stop: the stop command, the time limit, a stop by force, the end of the daemon, and the memory limit.
4. With the option `--java`: a small Java server.
5. With the options `--java` and `--minecraft`: the real Minecraft server. The start and the files come from its [definition](../architecture/game-definitions.md).
   The test asks for the status as a player, and then stops the server. The server must save its world.
   Then the test makes a backup, deletes the world, and restores it. The server must operate again with this world.
   The test also writes a text with a lookup into the log. The server must not replace it ([Log4Shell](../adr/0006-game-servers-as-data.md#old-versions-of-minecraft)).
6. With the option `--terraria`: the real Terraria server with the same steps.

On Windows, a script starts the program two times. The second time, it uses Minecraft 1.16.5 with Java 8, as an example of the old versions.

A release does not contain this program. The Cargo feature `isolation-test` adds it.

## Results

| Result | Meaning |
|---|---|
| `PASS` | The result is correct |
| `FAIL` | The isolation or the test is not correct. The program ends with an error. |
| `NOTE` | A known limit of this computer. Read the text. |

The last line of a correct test is `The isolation operates correctly on this computer.`

## Linux

`cargo test` does the tests 1, 2, and 3. Thus, `scripts/check.sh test` also does them:

```sh
cargo test --package gsm-launcher --all-features --test isolation
```

To test Java and the real servers also, download them first. Then run these commands with the paths of your directories.
Use `--minecraft` only if you accept the [Minecraft EULA](https://aka.ms/MinecraftEULA), because the test writes your approval into `eula.txt`.

```sh
cargo build --package gsm-launcher --all-features
target/debug/gsm-isolation-test --java <directory of a JDK> --minecraft <directory with server.jar> \
  --terraria <directory with TerrariaServer.bin.x86_64>
```

The normal version of Minecraft is 26.4.1, with Java 25. To test a different version, add `--minecraft-version`, and use the correct Java version:

| Minecraft | Java |
|---|---|
| 26.x | 25 |
| 1.20.5 to 1.21.11 | 21 |
| 1.17 to 1.20.4 | 17 |
| 1.2.5 to 1.16.5 | 8 |

With `--only games`, the program does only the tests 4 to 6. Use it for one more version of a game, after a complete test on the same computer.

The Linux kernel must be version 6.12 or later. In the development container, use the options from [its page](development.md#use-the-container).

## Windows Sandbox

[Windows Sandbox](sandbox-test.md) tests the isolation on Windows 11 before a merge. It does not change your computer.

The tests need Java, the XNA Framework, and the servers of Minecraft and Terraria. The Sandbox can be without internet access.
Thus, download these files to your computer first. The script verifies the hash of each file.
Smart App Control blocks programs without a signature. Thus, the kit turns it off in the Sandbox only.

The Sandbox gives administrator rights to each program, but our software usually operates without them.
Thus, the script does all tests two times: with administrator rights, and as a new user without them.

> [!IMPORTANT]
> Do not change Smart App Control on your computer for this test.
> The script stops on each computer that is not Windows Sandbox or a build computer of GitHub.

### Steps

> [!IMPORTANT]
> The test starts the real Minecraft server. Do it only if you accept the [Minecraft EULA](https://aka.ms/MinecraftEULA).

1. Turn on Windows Sandbox. This is [step 1](sandbox-test.md#step-1-turn-on-windows-sandbox) of the `.msi` test. Do it one time only.
2. Get the kit from Claude. It is one `.zip` file with a block of PowerShell commands.
3. Paste the block into a usual PowerShell window. It verifies the kit, and extracts it to `C:\gsm-isolation`.
   Then it downloads the six files into the same directory.
4. The block opens `gsm-isolation.wsb`. The Sandbox starts, and the test starts automatically.
5. If Windows asks for approval in the Sandbox, select **Yes**. If it asks about the firewall, select **Cancel**.
6. Wait for the line `END OF THE TEST`. A second window opens for the tests of the new user. It stays empty, and it closes at the end.
7. Close the Sandbox.
8. Send the file `C:\gsm-isolation\results\results.txt` to Claude.

The Sandbox can read `C:\gsm-isolation`, and it can write only into its directory `results`. It cannot read the clipboard of your computer.

### Contents of the kit

| File | Source |
|---|---|
| `gsm-launcher.exe`, `gsm-isolation-test.exe` | The first command below |
| `gsm-os-tests.exe`, `gsm-games-tests.exe` | The unit tests of `gsm-os` and `gsm-games`. The second command below makes them with different names. |
| `test-isolation.ps1` | [`packaging/windows/`](../../packaging/windows/test-isolation.ps1) |
| `gsm-isolation.wsb`, `isolation-in-sandbox.ps1` | [`packaging/windows/sandbox/`](../../packaging/windows/sandbox) |
| `results` | An empty directory |

```sh
cargo build --release --locked --package gsm-launcher --features isolation-test --target x86_64-pc-windows-gnu
cargo test --release --locked --no-run --package gsm-os --package gsm-games --all-features --target x86_64-pc-windows-gnu
```

The addresses, names, and hashes of the six downloads are in `test-isolation.ps1`. A file in the kit directory must have the name from the script.

## GitHub

The job "Isolation tests on Windows" of `rc.yml` and `release.yml` uses the same script on Windows Server 2025. It also does the tests with and without administrator rights.
The job "Windows build" makes the test programs, also the unit tests of `gsm-os` and `gsm-games`.
`rc.yml` does not repeat the job if it passed before with the same files. See [tests that passed before](builds.md#tests-that-passed-before).
If this job fails, the workflow makes no draft release. See [builds](builds.md#workflows).

## Limits

- No test signs in as a player. The test asks the Minecraft server only for its status.
- Without internet access, Minecraft cannot get its keys from Mojang. It continues, but no player can sign in.
- On Windows, Java cannot get the properties of the drive. The program shows this as a `NOTE`, because Minecraft continues without this data.
- The test of the keys holds the key F24, which usual keyboards do not have. It releases this key at the end.
  Windows can block this key if a window with administrator rights is active. The program then shows a `NOTE`.
- The attacker copies the screen with the older Windows functions. The test does not examine other methods, such as the Desktop Duplication API.
- The program replaces the text in the clipboard before the attack "read the clipboard". Copy your text again after the test.
