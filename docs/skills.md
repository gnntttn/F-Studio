# Cutzi Skills

Skills are reusable editing recipes. Open **Settings → Skills** on Windows or
**Skills** in the Android editor toolbar. Choose a recipe, review its steps, and
apply it to the current timeline. A cut uses the selected media clip or a clip
under the playhead. The edit can be undone in one step.

## Make and share a recipe

Save the following as `skill.json` in UTF-8. Compress that file into a ZIP so
`skill.json` is at the archive root. Share the ZIP for others to import from
Skills. Use a unique lowercase ID made up of letters, numbers, and hyphens.

```json
{
  "version": 1,
  "id": "your-name-vertical-opening",
  "name": "Vertical opening",
  "steps": [
    { "type": "frame", "width": 1080, "height": 1920 },
    { "type": "title", "text": "The story begins", "seconds": 3, "color": "#ffe36c", "size": 0.065 }
  ]
}
```

- `frame` sets the timeline dimensions in pixels. Use even dimensions from 16 to 7680.
- `title` starts at the playhead. `size` is a fraction of the frame height.
- `shape` adds a colored overlay at the playhead. Specify `kind` as `rectangle`, `circle`, `triangle`, or `star`, plus `seconds`, `color`, `width`, and `height`. Dimensions are fractions of the frame height.
- `split` divides a clip at the playhead.
- `cut` removes an interior range. For example, `{"type":"cut","from":2,"to":4,"ripple":true}` removes seconds 2–4 measured from the beginning of the clip and closes the gap. Set `ripple` to false to leave the gap.

Version 1 accepts up to 16 steps with at most one split or cut per ZIP. The
archive contains only the recipe, and recipes run locally with editor commands.

### Motion recipes

- `{"type":"pushIn","factor":1.2}` adds two eased scale keys over the visible clip. The factor ranges from 1.01 to 2. Existing scale keys are protected.
- `{"type":"speedDip","minimum":0.5}` slows the middle of a normal-speed clip and compensates at both ends. The minimum ranges from 0.25 to 0.95. Existing speed curves are protected.
