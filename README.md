<p align="center"><img src="assets/icons/concat_logo_128.png" alt="F Studio icon" width="100"></p>

<h1 align="center">F Studio</h1>

F Studio is an independent video editor for Windows x64 and Android arm64. It is
based on [Concat](https://github.com/jub0t/Concat), by Jareer Abdullah and its
contributors, and is distributed under [AGPL-3.0-or-later](LICENSE).

## Downloads and updates

Published builds will be available from [F Studio Releases](https://github.com/gnntttn/F-Studio/releases).
On Windows, the app checks on startup and lists releases in **Settings → Version**.
Install there to download and verify the matching setup or MSI.
The Android app checks on startup and in **Settings → Check for updates**.
It verifies the downloaded APK and opens the Android install confirmation.

F Studio uses its own Windows installer IDs and Android application ID
(`app.fstudio.editor`). The upstream Concat app can be kept installed separately.
Android updates require the same signing key for every release.

## Development

- Follow [upstream's desktop build instructions](https://github.com/jub0t/Concat#build-from-source)
  for Rust and FFmpeg on Windows.
- See [the Android build guide](android-native/README.md) for the application and its Rust engine.
- Local builds can set `CONCAT_UPDATE_REPO=gnntttn/F-Studio` to test the release
  channel. Leave it unset to disable update requests. The release workflow sets
  it from the repository that runs the build.

## Upstream and releases

Keep the upstream remote separate from the F Studio repository:

```sh
git remote add upstream https://github.com/jub0t/Concat.git
git fetch upstream main --no-tags
git log --oneline HEAD..upstream/main
git diff HEAD...upstream/main
```

Review and test upstream changes on a separate integration branch before merging
them. The application reads releases from F Studio's channel, so an upstream
publication is never installed directly. Upstream notices and license terms are
retained.

The [release workflow](.github/workflows/release.yml) builds only Windows x64
installers and the Android arm64 APK. It verifies the tag against
`src/Cargo.toml`, packages the files and their SHA-256 manifest, and creates a
draft on GitHub. Put the long-lived Android signing key in the repository's
`ANDROID_KEYSTORE` and `ANDROID_KEYSTORE_PASSWORD` secrets before building the
first release. Use the same key for later releases. Review the draft, test the
installers, and publish it when ready.

End users need a release channel that is publicly readable without a GitHub
token. Distribute the complete corresponding source with the released binaries
as required by [AGPL-3.0-or-later](LICENSING.md).
