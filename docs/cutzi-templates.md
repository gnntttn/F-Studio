# Cutzi Templates

On Android choose Templates on the projects page. Tap the illustration to play a transition sample. On Windows choose Templates on the home screen and hover over a card. Search by the localized name. The star on a card saves it locally. The star above the list filters the gallery.

Choose **Use template**, then select the indicated number of photos or videos in one pass. The order follows the picker result. A new project contains editable clips, movement keys and transition clips. Short videos shorten their slots. Video sound stays with the clip. Beat Sync uses a fixed 120 BPM grid without audio analysis or a bundled soundtrack.

## Sharing

Export on a Cutzi card saves a portable UTF-8 JSON file with extension `.cutzi-template`. Import adds the recipe separately from project bundles. No source footage, keys, file paths or audio are exported. To remix a design, edit the recipe in a text editor, give it a unique id and name, then import it. The existing Save as template feature still handles local project bundles.

```json
{"id":"my-weekend","name":"My Weekend","format":"reel","beats":[2000,1500,2500],"transition":"diamond-wave","blend":400,"motion":"alternate","zoom":115}
```

- Use 1–48 lowercase ASCII letters, digits or hyphens for the id. Names accept letters, digits, spaces and hyphens up to 50 UTF-8 bytes.
- Formats are reel, wide and square. Motion can be push, pull, alternate, pulse or drift. Zoom is a percentage from 102 to 150.
- Beats holds 2–20 shot durations in milliseconds, each between 500 and 15000. Blend runs from 100 to 1000 ms, no more than half the shortest shot.
- Use only transitions allowed by the catalog. Imports are limited to 8192 bytes and cannot replace an existing imported id.

## Publishing additions

Review recipes before appending them with unique ids to [collection.json](../src/crates/concat-host/src/templates/collection.json) on main. Existing installations with this gallery can read additions with supported operations. The list is limited to 100 entries and 128 KiB. Stock recipes are bundled. Remote additions are session-only unless a user exports and imports them. A new transition engine or localization key requires a new application build. The illustrations in the gallery are stylized samples, not renders of the user's project. To regenerate them run `node scripts/templates/previews.cjs` with Playwright and Chromium.
