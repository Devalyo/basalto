# Safety: what Basalto writes and where

Basalto writes in its own data directory and, during a Gamescope launch, in
Gamescope's effect directory. It never changes a game's files, your original
shader files or system files, and it needs no administrator rights.

## Where

The data directory is `${XDG_DATA_HOME:-$HOME/.local/share}/br.edu.ifrs.basalto/`
(named after the application identifier in `src-tauri/tauri.conf.json`).

| Path in the data directory | Contents |
|---|---|
| `catalog.json` | Games, shaders, presets and hidden shaders, in one JSON document |
| `basalto.instance.lock` | Keeps a second Basalto from opening the same data |
| `library/shaders/<shader id>/` | Copies of the shader files you import |
| `library/basalto-starter/<revision>/` | The included effects ([INCLUDED_CONTENT.md](INCLUDED_CONTENT.md)) |
| `backends/vkbasalt/` | The included vkBasalt build, one directory per revision, and `selection.json` |
| `preview-tools/vkmark/<revision>/` | The bundled preview tool ([PREVIEW.md](PREVIEW.md)) |
| `generated/vkbasalt/<game id>/` | `vkBasalt.conf`, `presets/<id>.conf` and `vkBasalt.conf.overlay`, which the game writes |
| `logs/launches/` | Each launch's `<id>.stdout.log` and `<id>.stderr.log` |
| `previews/<run id>/` | Each preview run's plan, result, logs and frames |

Outside it: `~/.local/share/gamescope/reshade/Shaders/basalto_<shader id>.fx`,
for the duration of a Gamescope launch ([BACKENDS.md](BACKENDS.md#the-effect-copy)).

## What protects your files

- **Write roots.** A launch plan may write only under the directories the
  backends declare (`generated/vkbasalt/` and Gamescope's `Shaders`) and the
  log directory. A symbolic link in the directories below a root is refused.
- **Whole files.** Generated files and the catalog are written to a temporary
  file and renamed into place, so an interrupted write never leaves a partial
  file.
- **Payloads are never replaced.** The included effects, vkBasalt build and
  vkmark files are placed only where no file exists, and compared with the
  embedded bytes on use. A file that differs is kept and blocks its use.
- **The catalog is checked.** It is validated on load and before every save,
  and must be a regular file of at most 32 MiB. Anything else is refused and the
  existing file is kept; the error screen offers **Retry loading**.
- **Imported shaders.** Basalto copies the source file into its library;
  include and texture folders are only referenced. Deleting a shader removes
  the copy after the catalog update succeeds. Deleting a game removes only its
  registration.
- **One operation at a time.** Catalog, backend, launch and preview operations
  share one guard. A second one fails at once ("another catalog, backend or
  launch operation is in progress; wait for it to finish and retry"). The guard
  covers Basalto's own operations, not a running game.
- **One instance.** A second Basalto on the same data refuses to start ("another
  Basalto instance is already using this catalog"). Do not delete the lock file
  to get around it.
- **No shell.** Games and tools start with their arguments as given; no command
  line is assembled.
- **Files another process writes.** The overlay's state file comes from the
  game. It is read only if it is a regular file of at most 64 KiB.
- **Confirmations.** Removals and other destructive actions need an explicit
  yes, unsaved edits are guarded, and closing the window with unsaved work asks
  first.

Changes made to these files by other programs while Basalto runs are not
coordinated with it.

## What stays behind

Basalto deletes none of these by itself: launch logs, preview runs, the files of
earlier revisions of the payloads, configurations of deleted games and presets,
and the Gamescope directories it created. A Gamescope copy stays if Basalto is
closed before the game. Removing the package removes the program, its desktop
entry, icons and license notices, not the data directory; delete that directory
to remove your catalog and everything above.
