Fate Takes You Home: themes
===========================

Drop a .json theme file in this folder and it appears in the theme picker within a
second. Edit one while the app is running and the interface repaints as you save.

A theme is a patch, not a whole document. Anything you leave out is inherited, so the
smallest useful theme is about six lines:

    {
      "id": "my-theme",
      "name": "My Theme",
      "basedOn": "fate",
      "colors": { "accentDefault": "#7FD4C1" }
    }

The shipped themes are not copied here. To start from one, open Themes in the app and
press Duplicate. That writes a small file into this folder that inherits from the
original. To read a shipped theme in full, press Export.

Files here take priority over the ones shipped with the app, so a file named fate.json
replaces the built-in FATE theme entirely. Delete it to get the original back.

Colours accept #RGB, #RRGGBB, #RRGGBBAA (CSS order, alpha last), rgb(), rgba() and the
standard colour names. Durations are milliseconds. Easing accepts a preset name or a
literal cubic-bezier(x1, y1, x2, y2).

Files may hold // notes. When the app has to write over a file with notes in it, it first
leaves a copy beside it that ends in .bak.

The full reference is in docs/THEMING.md in the repository.
