# Themes

Every JSON file in `themes` is a theme, and shows up in the settings by itself. To make one:

1. Copy `themes/graphite.json` to a new name.
2. Change `name` and the colours, for light and for dark.
3. Run `pnpm dev` to see it, and `pnpm test` to check that everything can be read in it.

| Colour | Where |
| --- | --- |
| `ink` | Text and icons. Lines and softer text are mixed from it |
| `paper` | The page, and text on `accent` |
| `tile` | Cards and widgets |
| `side` | The sidebar and the bar at the top |
| `menu` | What lies above the page |
| `accent` | Main buttons, switches and sliders |
| `signal` | A problem |
| `danger` | A button that removes something |
| `active` | Something at work, and the focus |
| `energy` | Something ready |
