# EV Edit

A plug-in editor for Escape Velocity, EV Override and EV Nova, part of
[EVN-Native](https://github.com/tagban/EVN-Native). Its home is [evedit.net](https://evedit.net).

- Opens a plug-in in any form it comes in: `.rez`, `.evn`/`.evo`/`.ev`, or a Mac plug-in (its
  own resource fork, MacBinary, BinHex or AppleDouble). Saves it in the same form.
- Shows each resource as a form, its fields named from ResForge's EV Nova templates, and an
  Escape Velocity or EV Override plug-in in that game's own layouts, from EV Edit's templates.
  Its Finder type (`Mpïf`, `Opïf`) says whose it is, or else the sizes of its records do.
- Every change can be undone. Nothing is written until you save.
- Sprites play, go out as PNG sheets and come back from them, change colour, and get HD frames
  for big screens. Ships, weapons and sprites copy in from other plug-ins, credited.
- The sprite spinner turns one picture of a ship from above into the frames each game turns it
  with: Nova's `rlëD` and `shän`, or EV and EV Override's sprite and mask `PICT`s and `spïn`.
- Pictures go in place from a PNG or JPEG, fitted to the one they replace: a planet's landscape,
  the title, the main menu, and a new pilot's intro. The About screen's text and the intro's
  text are edited beside them, with previews.
- Black or white, following the system or set in the bar.
- Assistants (Claude, Gemini and others) drive it through the same commands as the window.

The plan is in [docs/PLAN.md](docs/PLAN.md).

## Building

You need Rust 1.85 or later. EV Edit reads and writes files with EVN-Native's `evfiles` library,
a git dependency pinned to a commit of [EVN-Native](https://github.com/tagban/EVN-Native); Cargo
fetches it on the first build. To build against a local checkout of EVN-Native instead (to work
on both at once), patch it in `.cargo/config.toml`, which git ignores:

```toml
[patch."https://github.com/tagban/EVN-Native"]
evfiles = { path = "/path/to/EVN-Native/crates/evfiles" }
```

A patch drops the `source` line from `evfiles` in `Cargo.lock`; don't commit the lock that way,
since the Windows and Linux builds use `--locked`.

Then:

```bash
cargo build --release -p evedit
```

The window needs the Tauri CLI (`cargo install tauri-cli --version "^2"`):

```bash
tools/build-app.sh
```

On a Mac the script signs the app with the keychain's Developer ID Application identity (or
`APPLE_SIGNING_IDENTITY`), so macOS remembers what you allowed EV Edit to open from one build to
the next; an app signed ad hoc is new to macOS each build, and it asks again. `--debug` builds a
debug app. Without the script: `cd app/src-tauri && cargo tauri build --bundles app`.

## The command line

```text
evedit info <file>                          the file: its form, parts and resources by type
evedit read <file> <type> <id> [--part N]   one resource's fields
evedit set <file> <type> <id> <field>=<value>... (--out <file> | --in-place)
evedit types [--game nova|override|ev] [--type <type>]
                                            the type table: every field of every type
evedit dump <file or game data> [--type <type>]... [--fields] [--lines]
                                            every resource at once, by type, ID and name; with
                                            --fields, each record's fields and what they name
evedit sprite export <file> <type> <id> <sheet.png>
evedit sprite import <file> <type> <id> <sheet.png> (--out <file> | --in-place)
evedit sprite hd <file> <type> <id> --scale 2|3|4 [--method smooth|pixel] [--sheet <png>]
                 (--out <file> | --in-place)
evedit to-evn <file> <out.evn> [--name <name>] [--author <who>] [--base <Nova Files>]
                                            saved as an EVN-Native plug-in (see below)
evedit spin <art.png> --preview <sheet.png> [--game nova|override|ev] [--frames 36] [--size N]
evedit spin <art.png> <file> (--ship <id> | --spin <id>) --sprite <id> [--mask <id>]
            [--frames 36] [--size N] [--squash 0.75] (--out <file> | --in-place)
                                            the sprite spinner (see below)
evedit new <out.evn> --name <name> [--author <who>] [--game <game>] [--base <game data>]
           [--tc [--extension <ext>]]       a new plug-in or TC on a base game (see below)
evedit free-ids <file> <type> [--count N] [--from <id>] [--base <game data>]
evedit add <file> <type> [--id <id>] [--name <name>] [--like <id>] [--base <game data>]
           (--out <file> | --in-place)      a new record, blank or like another
evedit renumber <file> <type> <id> <to> [--only] [--base <game data>] (--out <file> | --in-place)
evedit delete <file> <type> <id> [--only] (--out <file> | --in-place)
evedit json                                 a session: a JSON request a line in, an answer a line out
evedit mcp                                  an MCP server for assistants (see below)
```

For example:

```bash
evedit set "My Plug.evn" shïp 128 "Cargo Capacity=40" --out "My Plug 2.evn"
```

`evedit json` answers the same requests as the window. `{"cmd": "help"}` lists them: open, read,
set, rename, undo, redo, save, save_as, types, sprite, set_sprite, adjust_sprite, make_hd,
set_hd, hd, remove_hd, copy_from, spin, base, new, free_ids, add, delete, renumber, references,
picture, set_picture, landscape, start_screen, intro_picture, intro_text, set_text, close. A
resource is named by `type` and `id`.

```json
{"cmd": "open", "path": "My Plug.evn"}
{"cmd": "set", "type": "shïp", "id": 128, "field": "Cargo Capacity", "value": 40}
{"cmd": "make_hd", "type": "rlëD", "id": 200, "scale": 2}
{"cmd": "save"}
```

`evedit dump` reads everything at once, for a database of IDs such as evedit.net's: EV Nova's
whole data with every field takes well under a second (8,362 resources), where one `evedit read`
a resource would take minutes. `--lines` writes a line about the file, then one resource a line.
A resource a later file replaces (the game uses the last) says `"used": false`.

```bash
evedit dump "EV Nova/Nova Files" --fields --lines > nova.jsonl
```

## Assistants (MCP)

`evedit mcp` is an MCP server on standard input and output. Its tools are the same commands:
open, read, set, rename, undo, redo, types, sprite (a picture the assistant can see), set_sprite,
adjust_sprite, make_hd, set_hd, copy_from, spin, base, free_ids, add, delete, renumber,
references, picture and landscape (pictures it can see), set_picture, start_screen,
intro_picture, intro_text, set_text, and new, save and save_as, which an assistant should use
only when you ask. There's no tool to publish. Its resources are each game's type table
(`evedit://types/nova`) and the open plug-ins' summaries.

Claude Code:

```bash
claude mcp add evedit -- /path/to/evedit mcp
```

Claude Desktop, Gemini CLI and other clients take the same command in their settings:

```json
{ "mcpServers": { "evedit": { "command": "/path/to/evedit", "args": ["mcp"] } } }
```

## The sprite spinner

Draw (or render, or have an image model make) a ship from straight above, facing up, on a clear
or plain background. `evedit spin` turns it into the frames the game needs, clockwise from
facing up, and packs them the way the plug-in's game reads them:

- **EV Nova:** 36 frames (or 64) in an `rlëD`, named by the ship's `shän`. Nova's own ships are
  seen from a tilted camera, shorter facing up than sideways, so the frames are squashed top to
  bottom by 0.75 to match; `--squash 1` keeps them flat.
- **Escape Velocity and EV Override:** a `PICT` of 6 × 6 frames, its mask `PICT` (black where
  the ship shows), and the ship's `spïn` (128-191). Frames are a multiple of 8 pixels.

```bash
evedit spin raven.png "My Plug.evn" --ship 128 --sprite 1000 --out "My Plug 2.evn"
```

The art keeps its own size unless it's too big for the frame. `--preview sheet.png` shows the
frames without changing anything. In the window, Spin Art… does the same, with the frames
turning as you choose; dropping a PNG on the window starts it.

## Pictures in place

A picture (PNG or JPEG) goes in as the game's own: made the size of the one it replaces, and
fitted to it by Fill (crop evenly, the default), Fit (inside, on black) or Stretch. This is for
plug-ins in Nova's layout (`.evn` and Nova `.rez`), with the base game set so EV Edit knows the
pictures it replaces.

- **A planet's landscape:** in the window, above a `spöb`'s fields, as the game shows it when you
  land. Most planets share their landscape with others drawn alike (`PICT` 10000 + their Type), so
  Import gives the planet one of its own (its Custom Landscape) and the others keep theirs.
- **The start screen** (the bar's Start screen): the title shown while the game loads (`PICT`
  131), the main menu (8000) and the opening logo (8100); the About screen's text (`dësc` 32767)
  and the acknowledgements (32766); and each starting character's intro, its pictures one to four
  and its text, shown in a box after them. Preview rolls the About text up to read it through,
  and plays the intro.

```json
{"cmd": "landscape", "id": 137, "file": "dock.jpg"}
{"cmd": "set_picture", "id": 131, "file": "title.png", "fit": "contain"}
{"cmd": "intro_picture", "id": 128, "slot": 1, "file": "intro.png"}
{"cmd": "set_text", "id": 32767, "text": "My TC\nby me"}
```

## New plug-ins and TCs

A plug-in builds on a game: EV Nova, EV Override or Escape Velocity (played on Nova as EV
Override for Nova and EV Classic for Nova), or another TC. Give EV Edit that game's data, its
`Nova Files` folder or a TC's folder or zip (`--base`, or Base Game… in the window), and:

- **A new plug-in** is an `.evn` (`.evo` for EV Override, `.ev` for Escape Velocity, a TC's own
  extension) with one empty `.rez`, its `plugin.json` naming the base's game.
- **A new TC** (`--tc`) is a game of its own: a zip with its `Nova Files`, a `tc.json` naming it
  and its extension, and a `plugin.json`. Given a base, it starts as a copy of the base's data,
  movies, music and fonts, to change as you like.
- **Free IDs** are free in the plug-in and in the base game, inside the range each type can use
  (`gövt` 128-383, `shïp` 128-895, `oütf` 128-639...), with the resources Nova ties to them by
  number free too: a ship's `shän` at the same ID, its pictures at +2872 and +4872, its
  descriptions at +12872 and +13872.
- **New records** are their type's size with each field at its default: ID fields name nothing
  (-1), numbers with a None option take it, the rest are 0. Or one starts `--like` another (the
  plug-in's, else the base's) and brings its `shän`, pictures and descriptions to the new ID.
- **Renumbering** moves a resource and what's tied to it, and changes every field in the
  plug-in that names them, the way that field names them: a mission available at "Govt
  Stellars" 10000 (`gövt` 128) says 10012 once the government is 140. **Deleting** says which
  fields still name what's gone.

In the window: New… (⌘N) makes either, Add… or the "+" by a type adds a resource, and
Duplicate, Renumber… and Delete sit by each resource's name. The base game is remembered for
each game, and a `Nova Files` folder or TC zip dropped on the window becomes the base.

```bash
evedit new "Rebels.evo" --name "Rebel Ships" --base "EV Nova/EV Override/Nova Files"
evedit add "Rebels.evo" shïp --like 128 --base "EV Nova/EV Override/Nova Files" --in-place
```

## EVN-Native plug-ins

An `.evn` (`.evo`, `.ev`) is a zip of a plug-in's `.rez` files with a `plugin.json`, and room
for HD frames and credits. Any plug-in can be saved as one: `evedit to-evn`, or Save As… with a
name ending `.evn`. An EV or EV Override plug-in in its own layout is ported onto Nova on the
way, the same way EVN-Native's converter does it, so it needs the Nova Files folder of the TC it
plays with (EV Override for Nova or EV Classic for Nova): `--base`, or the window asks.

## HD frames

A sprite's HD frames are a PNG sheet in the `.evn`, beside its `.rez` files:
`hd/rleD-200@2x.png` holds the frames of `rlëD` 200 at twice the size, left to right, then the
next row. The original game never sees them. EVN-Native's engine will draw them when the game is
shown at a zoom of 2 or more (docs/PLAN.md, milestone 7).

## Tests

```bash
cargo test
```

The tests make their own plug-ins: no game data is in this repository. To check every plug-in
in a folder of converted files (EVN-Native's `generated/plugins`):

```bash
EVEDIT_ARCHIVE=/path/to/generated/plugins EVEDIT_ARCHIVE_SAVE=1 \
  cargo test --release -p evedit-core --test archive -- --nocapture
```

## Releasing

Windows and Linux are built on GitHub (`.github/workflows/desktop.yml`, "Desktop builds"); the Mac
zip is built and signed on a Mac. The version is `app/src-tauri/tauri.conf.json`'s (and the
workspace's `Cargo.toml`). Each release's notes are in `docs/releases/`.

1. On the Mac: `tools/package-mac.sh` makes `target/dist/EVEdit-<version>-mac.zip`, one app for
   Apple silicon and Intel, signed with the keychain's Developer ID.
2. Notarize it, so macOS opens it without a warning (an upload to Apple), with a notarytool
   profile made once by `xcrun notarytool store-credentials`. Then staple the ticket to the app
   and zip it again:

   ```bash
   xcrun notarytool submit target/dist/EVEdit-0.1.0-mac.zip --keychain-profile <profile> --wait
   xcrun stapler staple "target/universal-apple-darwin/release/bundle/macos/EV Edit.app"
   ditto -c -k --keepParent "target/universal-apple-darwin/release/bundle/macos/EV Edit.app" target/dist/EVEdit-0.1.0-mac.zip
   ```

3. Push `main`, then make the release as a draft with the Mac zip:
   `gh release create v0.1.0 --draft --title "EV Edit 0.1.0" --notes-file docs/releases/v0.1.0.md target/dist/EVEdit-0.1.0-mac.zip`
4. Run "Desktop builds" by hand with the release `v0.1.0`
   (`gh workflow run desktop.yml -f release=v0.1.0`): it tests and builds on Windows and Linux,
   and puts `EVEdit-0.1.0-windows-setup.exe`, `-linux.AppImage` and `-linux.deb` on the draft.
5. Look it over and publish it (`gh release edit v0.1.0 --draft=false`), which makes the tag.
   evedit.net links to the files at `releases/download/v0.1.0/`.

Pushing a `v*` tag runs the same builds and puts them on that tag's release.

## Licence

MIT. See [LICENSE](LICENSE) and [NOTICE.md](NOTICE.md) for the parts that come from elsewhere.
