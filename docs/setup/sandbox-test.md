# Test the `.msi` in Windows Sandbox

Windows Sandbox is a temporary, isolated Windows on your computer. It deletes everything when it closes.
This test answers two questions about an `.msi`, before we publish it:

- Does Smart App Control block the `.msi` or one of its programs?
- Do the installation, the start, and the removal operate?

> [!IMPORTANT]
> Do not change Smart App Control on your computer for this test. The script changes it only in the Sandbox.
> On all other computers, the script stops before it changes anything.

## Before you start

- You need Windows 11 Pro, Enterprise, or Education. Windows 11 Home does not contain Windows Sandbox [1].
- You need administrator rights and one restart to turn on Windows Sandbox.

## Step 1: turn on Windows Sandbox

Do this step one time.

1. Open a PowerShell window with administrator rights.
2. Run this command:

   ```powershell
   Enable-WindowsOptionalFeature -Online -All -NoRestart -FeatureName Containers-DisposableClientVM
   ```

3. Save your work, and restart the computer.

## Step 2: make the kit

1. Open a usual PowerShell window, without administrator rights.
2. Run these commands. They put the three files of the kit into `C:\gsm-sandbox`:

   ```powershell
   $source = 'https://raw.githubusercontent.com/skaarl-user/games-servers-cloudflared-automations/develop/packaging/windows/sandbox'
   New-Item -ItemType Directory -Force C:\gsm-sandbox | Out-Null
   foreach ($file in 'gsm-test.wsb', 'gsm-test-network.wsb', 'test-in-sandbox.ps1') {
     Invoke-WebRequest -UseBasicParsing "$source/$file" -OutFile "C:\gsm-sandbox\$file"
   }
   ```

3. Copy the `.msi` into `C:\gsm-sandbox`. Keep only one `.msi` in this directory.

## Step 3: do the test

1. Open `C:\gsm-sandbox\gsm-test.wsb`. The Sandbox starts, and the test starts automatically.
2. If Windows asks for approval in the Sandbox, select **Yes**.
3. Wait for the line `END OF THE TEST`.
4. Make a screenshot of the window.
5. Close the Sandbox.

In this test, the Sandbox has no network, no clipboard, and only read access to `C:\gsm-sandbox`.

## Results

The column "Smart App Control" shows the actual state during each test: `On`, `Evaluation`, or `Off`.
`Evaluation` does not block a program. `Not known` means that Windows did not give the state.
In this condition, only the result `BLOCKED` proves that Smart App Control was on.
The test starts the programs `gsm`, `gsmd`, and `gsm-launcher`. The start of `gsmd` continues for ten seconds.

| Result | Meaning |
|---|---|
| `OK` | The function operates |
| `BLOCKED` | A Windows policy refused the `.msi` or this program |
| `FAILED` | A different defect. The code or the message shows the cause. |
| `NOT KNOWN` | The test did not run, or it proves nothing. This is not a correct result. |

Smart App Control asks a Microsoft cloud service about each program. Without a network, it cannot ask.
If a result is `BLOCKED`, do step 3 again with `gsm-test-network.wsb`. Only this result applies to a usual computer.
The window must then show `Internet: Yes`. If it shows `No`, the Sandbox did not find the internet, and the result does not count.

## Limits

- The script installs the `.msi` without windows. Thus, the test does not show the SmartScreen warning or the approval question.
- The Sandbox cannot test a restart of Windows. Use a virtual machine for this.
- The Sandbox uses the Windows version of your computer. A different version can give a different result.

## Sources

1. [Windows Sandbox, Microsoft](https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-overview)
2. [Windows Sandbox configuration, Microsoft](https://learn.microsoft.com/en-us/windows/security/application-security/application-isolation/windows-sandbox/windows-sandbox-configure-using-wsb-file)
3. [Test an app with Smart App Control, Microsoft](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/test-your-app-with-smart-app-control)
4. [Policies that Windows contains, Microsoft](https://learn.microsoft.com/en-us/windows/security/application-security/application-control/app-control-for-business/operations/inbox-appcontrol-policies)
