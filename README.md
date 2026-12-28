<p align="center"><img src="assets/icons/concat_logo_128.png" alt="Cutzi icon" width="100"></p>

<h1 align="center">Cutzi</h1>

Cutzi is an independent video editor for Windows x64 and Android. It is
based on [Concat](https://github.com/jub0t/Concat), by Jareer Abdullah and its
contributors, and is distributed under [AGPL-3.0-or-later](LICENSE).

[Upstream licensing options](LICENSING.md) cover the original Concat code. Cutzi-specific changes remain under AGPL-3.0-or-later.

## Editing with Cutzi

- Edit a video through its transcript. Remove a word to cut the corresponding audio and video, or review pauses before cutting them.
- Turn a longer recording into vertical shorts with captions and automatic framing.
- Arrange clips on the beat, apply a text style or crop directly in the preview.
- On Windows, drag a folder into Media to organize clips. On Android, turn your device to edit in landscape.
- Export up to 4K on supported hardware.

For more background, see the [original Concat documentation](https://github.com/jub0t/Concat/tree/81012e14545df3854928043e831df9d190dc02ff) and its [translations](docs/README.ar.md). Those pages describe upstream builds and services.

## Downloads and updates

Download the [latest Cutzi release](https://github.com/gnntttn/F-Studio/releases/latest) for Windows x64 or Android ARM64.
On Windows, the app checks on startup and lists releases in **Settings → Version**.
Install there to download and verify the matching setup or MSI.
Cutzi uses its own Windows installer IDs and can be installed alongside Concat.

Windows installers are currently unsigned. SmartScreen may display a warning and Smart App Control may block installation. For Android, use the signed ARM64 APK. Check for updates in **Settings → About** and confirm installation when Android asks.

## Privacy

The [Concat privacy policy](https://concatapp.com/privacy) describes the upstream app. Cutzi checks GitHub for updates. Downloading models or effects contacts their hosts. Optional online features such as GIF search and image generation send requests to the selected service.

## Development

- Follow [upstream's desktop build instructions](https://github.com/jub0t/Concat#build-from-source)
  for Rust and FFmpeg on Windows.
- Local builds can set `CONCAT_UPDATE_REPO=gnntttn/F-Studio` to test the release
  channel. Leave it unset to disable update requests. The release workflow sets
  it from the repository that runs the build.

## Upstream and releases

[Review Concat updates](https://github.com/gnntttn/F-Studio/actions/workflows/upstream-review.yml)
checks upstream `main` daily at 07:23 UTC and can also be started with **Run workflow**.
When there are new commits, the run summary links to the upstream comparison and
the `concat-upstream-review` artifact contains the commit list, patch and Git
bundle. The workflow only reads the repositories. It leaves integration and
publishing to the release owner.

To review the changes locally, keep the upstream remote separate from Cutzi:

```sh
git remote add upstream https://github.com/jub0t/Concat.git
git fetch upstream main --no-tags
git log --oneline HEAD..upstream/main
git diff HEAD...upstream/main
```

Review and test upstream changes on a separate integration branch before merging
them. The application reads releases from Cutzi's channel, so an upstream
publication is never installed directly. Upstream notices and license terms are
retained.

For a combined release, run [Windows](.github/workflows/build-app.yml) and
[Android](.github/workflows/mobile.yml) on the same tested commit. Use
[Publish tested Windows build](.github/workflows/publish-tested-windows.yml)
with the Android build and signed APK details. The [Android publish step](.github/workflows/publish-tested-android.yml)
verifies the APK against the tested payload and updates the manifest and
checksums before publishing the release.

End users need a release channel that is publicly readable without a GitHub
token. Distribute the complete corresponding source with the released binaries
as required by [AGPL-3.0-or-later](LICENSE).
