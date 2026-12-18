# Android app (experimental)

## Distribution

ValkyrieSSH Android builds are experimental arm64-v8a sideload APKs, not a Google Play release. The tag-triggered CI workflow is configured to build and V2-sign `Valkyriessh(<version>).apk` and attach it to the matching GitHub Release. Download only from a successfully published release on the official [GitHub Releases page](https://github.com/mwbreur/ValkyrieSSH/releases).

The stable signing key allows a later APK signed with the same certificate to update an existing installation. Do not uninstall an existing build unless you understand the consequences for local app data.

## Installation

1. Open the official release page on the Android device.
2. Download the APK matching the published release.
3. Review Android's install-from-this-source prompt for the browser or file manager you used.
4. Install the APK and open ValkyrieSSH.
5. For future updates, install the newer APK signed with the same release key.

If no APK is attached to a release, that release has not provided the Android artifact; do not assume the artifact exists merely because a tag exists.

## Current limitations

- **Experimental status:** physical-device acceptance is not complete — tracked in [issue #182](https://github.com/mwbreur/ValkyrieSSH/issues/182) (the device-proof remainders of the closed #96 and #172 live there).
- **Background sync:** periodic push is an in-process timer and can stop when Android backgrounds or kills the process. Durable WorkManager scheduling is deferred until it can be verified on a physical device (assessment in [#169](https://github.com/mwbreur/ValkyrieSSH/issues/169), closed; proof tracked in [#182](https://github.com/mwbreur/ValkyrieSSH/issues/182)).
- **Credential vault:** core DeviceVaultLayer code exists, and the in-repo wiring has landed — app-shell JNI initialization at startup plus Keystore invalidation propagation through the Kotlin bridge (#181; issue [#172](https://github.com/mwbreur/ValkyrieSSH/issues/172) closed). Physical-device proof remains outstanding (tracked in [#182](https://github.com/mwbreur/ValkyrieSSH/issues/182)); until then, do not describe the current build as fully hardware-backed or biometric-protected.
- **Distribution:** sideload APK only; no Play Store publication is claimed.

For signing-key backup and rotation, see [Android release signing](../android-signing.md). Never ask maintainers to share keystore files or passwords in issues or chat.
