# Android app (experimental)

## Distribution

ValkyrieSSH Android builds are experimental arm64-v8a sideload APKs, not a Google Play release. The tag-triggered CI workflow is configured to build and V2-sign `Valkyriessh.<version>.apk` and attach it to the matching GitHub Release. Download only from a successfully published release on the official [GitHub Releases page](https://github.com/mwbreur/ValkyrieSSH/releases).

The stable signing key allows a later APK signed with the same certificate to update an existing installation. Do not uninstall an existing build unless you understand the consequences for local app data.

## Installation

1. Open the official release page on the Android device.
2. Download the APK matching the published release.
3. Review Android's install-from-this-source prompt for the browser or file manager you used.
4. Install the APK and open ValkyrieSSH.
5. For future updates, install the newer APK signed with the same release key.

If no APK is attached to a release, that release has not provided the Android artifact; do not assume the artifact exists merely because a tag exists.

## Current limitations

- **Experimental status:** physical-device acceptance is not complete. The tracking issue 182 is closed, but its hardware checklist (reboot-surviving sync, key-toggle deletion, airplane-mode retry) remains user-side verification on a real phone.
- **Background sync:** periodic push is scheduled through WorkManager (network-gated, 15-minute OS floor); the opt-in "Keep the session key" toggle allows headless rounds with the GUI closed. Imports stay manual (preview → confirm). End-to-end physical-device qualification with sync enabled remains outstanding; see the [device qualification matrix](../android-device-qualification.md).
- **Active SSH sessions (v2.9.10+):** while at least one terminal, SFTP session or tunnel is active, ValkyrieSSH starts a `specialUse` foreground service (declaring `PROPERTY_SPECIAL_USE_FGS_SUBTYPE` for user-initiated interactive SSH/SFTP/tunnel sessions rather than Android 15's 6-hour-limited `dataSync` type) with an ongoing low-importance notification and a partial wake lock to reduce background socket suspension when switching apps. It stops cleanly when the active-session count reaches zero, when the app is swiped away, or if the OS ever invokes `onTimeout(...)` (releasing the wake lock and removing the notification without crashing). This is not a guarantee against every OEM battery policy (e.g. HyperOS/MIUI still benefits from setting App Battery Saver to **No restrictions**), and any future Google Play release would require declaring the `specialUse` subtype in Play Console.
- **Credential vault:** core DeviceVaultLayer code exists, and the in-repo wiring has landed — app-shell JNI initialization at startup plus Keystore invalidation propagation through the Kotlin bridge (PR 181; issue 172 closed). Physical-device proof remains outstanding; until then, do not describe the current build as fully hardware-backed or biometric-protected.
- **Local network access (Android 17+):** Android 17 enforces Local Network Protection (`ACCESS_LOCAL_NETWORK`). ValkyrieSSH declares and requests this permission at startup on Android 17+ so direct LAN SSH connections (`192.168.x.x`, `10.x.x.x`, `172.16.x.x`) work without requiring a VPN like Tailscale. If denied, LAN connections will time out after 10 s until granted in **App Info → Permissions → Nearby devices / Local network**.
- **Distribution:** sideload APK only; no Play Store publication is claimed.

For signing-key backup and rotation, see [Android release signing](../android-signing.md). Never ask maintainers to share keystore files or passwords in issues or chat.
