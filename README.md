<p align="center"><img src="assets/icons/concat_logo_128.png" alt="Cutzi icon" width="100"></p>

<h1 align="center">Cutzi</h1>

Cutzi is an independent video editor for Windows x64. It is
based on [Concat](https://github.com/jub0t/Concat), by Jareer Abdullah and its
contributors, and is distributed under [AGPL-3.0-or-later](LICENSE).

[Upstream licensing options](LICENSING.md) cover the original Concat code. Cutzi-specific changes remain under AGPL-3.0-or-later.

## Downloads and updates

Published builds will be available from [Cutzi Releases](https://github.com/gnntttn/F-Studio/releases).
On Windows, the app checks on startup and lists releases in **Settings → Version**.
Install there to download and verify the matching setup or MSI.
Cutzi uses its own Windows installer IDs and can be installed alongside Concat.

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

The [release workflow](.github/workflows/release.yml) builds only Windows x64
installers. It verifies the tag against `src/Cargo.toml`, packages the files and
their SHA-256 manifest, and creates a draft on GitHub. Review the draft, test the
installers, and publish it when ready.

End users need a release channel that is publicly readable without a GitHub
token. Distribute the complete corresponding source with the released binaries
as required by [AGPL-3.0-or-later](LICENSE).
