# Isolation tests

The program `gsm-isolation-test` starts itself as a hacked game server. This server tries to reach the files, programs, and networks of the user.
Each action must fail. The list is in [ADR 0011](../adr/0011-game-server-isolation.md#isolation-tests).

The program does these tests in this order:

1. The attacks without isolation. Each action must be possible, because an attack that cannot operate proves nothing.
2. The attacks in the isolation, without and with outgoing connections.
3. The start and the stop: the stop command, the time limit, a stop by force, the end of the daemon, and the memory limit.
4. With the option `--java`: a small Java server.
5. With the option `--terraria`: the real Terraria server with a player connection, a saved world, and a stop.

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

To test Java and Terraria also, download them first. Then run these commands with the paths of your directories:

```sh
cargo build --package gsm-launcher --all-features
target/debug/gsm-isolation-test --java <directory of a Java 25 JDK> --terraria <directory with TerrariaServer.bin.x86_64>
```

The Linux kernel must be version 6.12 or later. In the development container, use the options from [its page](development.md#use-the-container).

## Windows Sandbox

[Windows Sandbox](sandbox-test.md) tests the isolation on Windows 11 before a merge. It does not change your computer.

The test needs a network, because it downloads Java, the XNA Framework, and the Terraria server. The script verifies the hash of each file.
Smart App Control blocks programs without a signature. Thus, the kit turns it off in the Sandbox only.

The Sandbox gives administrator rights to each program, but our software usually operates without them.
Thus, the script does all tests two times: with administrator rights, and as a new user without them.

> [!IMPORTANT]
> Do not change Smart App Control on your computer for this test.
> The script stops on each computer that is not Windows Sandbox or a build computer of GitHub.

### Steps

1. Turn on Windows Sandbox. This is [step 1](sandbox-test.md#step-1-turn-on-windows-sandbox) of the `.msi` test. Do it one time only.
2. Get the kit from Claude. It is one `.zip` file.
3. Extract the kit to `C:\gsm-isolation`. The file `gsm-isolation.wsb` must be directly in this directory.
4. Open `C:\gsm-isolation\gsm-isolation.wsb`. The Sandbox starts, and the test starts automatically.
5. If Windows asks for approval in the Sandbox, select **Yes**. If it asks about the firewall, select **Cancel**.
6. Wait for the line `END OF THE TEST`. A second window opens for the tests of the new user, and it closes at the end.
7. Close the Sandbox.
8. Send the file `C:\gsm-isolation\results\results.txt` to Claude.

The Sandbox can read `C:\gsm-isolation`, and it can write only into its directory `results`. It cannot read the clipboard of your computer.

### Contents of the kit

| File | Source |
|---|---|
| `gsm-launcher.exe`, `gsm-isolation-test.exe` | The command below |
| `test-isolation.ps1` | [`packaging/windows/`](../../packaging/windows/test-isolation.ps1) |
| `gsm-isolation.wsb`, `isolation-in-sandbox.ps1` | [`packaging/windows/sandbox/`](../../packaging/windows/sandbox) |
| `results` | An empty directory |

```sh
cargo build --release --locked --package gsm-launcher --features isolation-test --target x86_64-pc-windows-gnu
```

## GitHub

The job "Isolation tests on Windows" of `rc.yml` and `release.yml` uses the same script on Windows Server 2025. It also does the tests with and without administrator rights.
If this job fails, the workflow makes no draft release. See [builds](builds.md#workflows).

## Limits

- The Minecraft server is not in these tests, because the owner must accept its agreement first. Session 5 adds it.
- The Java test shows only that Java starts, accepts a connection, and writes a file.
- The program replaces the text in the clipboard before the attack "read the clipboard". Copy your text again after the test.
