# Installation tests

These tests install Java, the XNA Framework, `cloudflared`, and Tailscale with the real installers. They change the computer.
Thus, they operate only in Windows Sandbox and on a build computer of GitHub. On all other computers, they stop before they change anything.

The Cargo feature `installation-test` of `gsm-deps` adds them. A release does not contain them.

| Test | Computer | Installers |
|---|---|---|
| `installs_from_files` | Windows Sandbox, without internet access | Files that you downloaded before |
| `installs_from_the_internet` | GitHub | `winget` and the installers of the publishers. First one method, and then the other method. |

After each installation, the test finds the program and starts it.

## Windows Sandbox

[Windows Sandbox](sandbox-test.md) does not change your computer. The kit turns off Smart App Control in the Sandbox only.

1. Turn on Windows Sandbox. This is [step 1](sandbox-test.md#step-1-turn-on-windows-sandbox) of the `.msi` test. Do it one time only.
2. Get the kit from Claude. It is one `.zip` file with a block of PowerShell commands.
3. Paste the block into a usual PowerShell window. It verifies the kit, and extracts it to `C:\gsm-installation`.
   Then it downloads the seven installers and verifies their checksums. It does not start them on your computer.
   It also asks `winget` for the versions of the packages. This changes nothing on your computer.
4. The block opens `gsm-installation.wsb`. The Sandbox starts, and the test starts automatically.
5. If Windows asks for approval in the Sandbox, select **Yes**.
6. The last installer is the XNA Framework. It shows its license, because our software never accepts a license for you.
   Accept it in the Sandbox if you agree, and then complete the installation.
7. Wait for the line `END OF THE TEST`. Then close the Sandbox.
8. Send the file `C:\gsm-installation\results\results.txt` to Claude.

### Contents of the kit

| File | Source |
|---|---|
| `gsm-deps-tests.exe`, `gsm-os-tests.exe` | The command below makes them with different names |
| `gsm-installation.wsb`, `installation-in-sandbox.ps1` | [`packaging/windows/sandbox/`](../../packaging/windows/sandbox) |
| `installers\checksums.txt` | One line for each installer: the SHA-256 hash, two spaces, and the name. The order is in `installation_test.rs`. |
| `sources.txt` | One line for each installer: the SHA-256 hash and the address of the publisher. The PowerShell block reads it. |
| `results` | An empty directory |

```sh
cargo test --release --locked --no-run --package gsm-os --package gsm-deps --all-features --target x86_64-pc-windows-gnu
```

## GitHub

The job "Installation tests on Windows" of `rc.yml` and `release.yml` does the second test on Windows Server 2025.
`rc.yml` does not repeat the job if it passed before with the same files. See [tests that passed before](builds.md#tests-that-passed-before).
If this job fails, the workflow makes no draft release. See [builds](builds.md#workflows).

GitHub permits only 60 requests in one hour from one address without an account [1]. Other users can have the same address as the build computer.
If the test shows the status 403 or 429 for `api.github.com`, start only the failed job again.

## Limits

- GitHub does not install the XNA Framework, because a person must accept its license. The test only lists its methods.
- The build computer of GitHub does not ask for administrator rights. Thus, no test selects **No** in this question.

## Sources

1. [Rate limits for the REST API, GitHub](https://docs.github.com/en/rest/using-the-rest-api/rate-limits-for-the-rest-api)
