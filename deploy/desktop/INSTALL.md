### Install

Download the file for your computer below. These builds aren't signed by
Apple or Microsoft yet, so the system asks once before the first launch.

| Computer | File |
|---|---|
| Mac with Apple silicon (M1 or later) | `…-macos-arm64.dmg` |
| Windows PC (most) | `…-windows-x64-setup.exe` |
| Windows on Arm (Snapdragon) | `…-windows-arm64-setup.exe` |
| Ubuntu, Debian | `…-linux-x86_64.deb` |
| Other Linux | `…-linux-x86_64.AppImage` |
| Linux on Arm (Raspberry Pi 4/5, Ampere, Snapdragon) | `…-linux-aarch64.deb`, `…-linux-aarch64.AppImage` |

- **macOS:** open the .dmg and drag the app to Applications. The first time,
  macOS says it can't check the app: choose **Done**, then open **System
  Settings → Privacy & Security**, scroll down, and choose **Open Anyway**.
  Or, in Terminal, clear the download mark once and open it as usual:

  ```sh
  xattr -dr com.apple.quarantine "/Applications/Kizuna Dev.app"
  ```

  (For the stable build, the app is `/Applications/Kizuna.app`.)
- **Windows:** run the installer (no administrator needed). If SmartScreen
  says it protected your PC, choose **More info → Run anyway**. The
  `-portable.zip` runs without installing.
- **Linux:** `sudo apt install ./Kizuna-….deb`, or make the AppImage
  executable (`chmod +x`) and run it. Works on Wayland and X11.

Kizuna Dev and Kizuna install side by side, each with its own settings.
On macOS, invite links open in the app once it is installed (Kizuna takes
`kizuna://` links and Kizuna Dev `kizuna-dev://` ones, so each opens its own).
On Linux and Windows, open the link in a browser and use the code it shows
with **Join with an invite**; the app will take links there too once a second
launch can hand them to the copy already running.
`SHA256SUMS.txt` lists every file's checksum.
