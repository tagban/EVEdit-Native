# EV Edit: the plan

EV Edit is a plug-in editor for Escape Velocity, EV Override and EV Nova. It runs on macOS first,
then Windows and Linux. It's part of EVN-Native, and evedit.net is its home.

It opens a plug-in in any form it comes in, shows each resource as a form with named fields, and
saves it in the same form. Every change can be undone. Nothing is written until you save.

Assistants such as Claude and Gemini can drive it too, through the same commands the window uses.

## Rules

- **You save.** Every change, yours or an assistant's, is an undoable step. Only the person at
  the keyboard saves. An assistant never publishes.
- **No game data here.** The repository holds code, ResForge's templates and our own art. No
  plug-ins, no sprites taken from the games, nothing generated from them.
- **Plug-ins win.** What a plug-in or TC brings beats EV Edit's defaults (EVN-Native's rule).
- **One library.** Files are read and written by EVN-Native's `evfiles`. EV Edit doesn't copy it.
- **Plain words.** Labels, notes and errors say what a player would say.

## How it's built

- `crates/evedit-core`: documents, forms, undo, saving, sprites, the type tables, and the JSON
  commands (`session.rs`) that everything else calls.
- `crates/evedit`: the `evedit` command line. `evedit json` is a session: a request a line in,
  an answer a line out.
- `app/`: the window. Tauri 2, plain HTML and JavaScript, the same JSON commands.
- `third_party/resforge`: ResForge's EV Nova templates (MIT), which name every field.
- `crates/evedit-core/templates/classic.tmpl`: EV Edit's own templates for Escape Velocity's and
  EV Override's records, written from their Bibles.
- `evfiles` comes from EVN-Native as a git dependency pinned to a commit (b982dfd, checked to
  build and pass every test with no local patch). Move the pin when EV Edit needs something
  newer. A local `.cargo/config.toml` patch builds against a checkout instead (see the README).
  A crate of its own is only worth it if a third program needs it.

## Milestones

### 1. Open, edit, undo, save (done)

- Opens `.rez`, `.evn`/`.evo`/`.ev`, and Mac plug-ins: a resource fork, MacBinary, BinHex,
  AppleDouble, or a bare resource file.
- Lists resources by type. Opens one as a form from ResForge's Nova templates: numbers, options,
  flags, bits, IDs with links, text, colours, points and rects. Types without a template show
  their bytes.
- Each change changes only its field's bytes, and is read back before it's kept.
- Undo and redo for every change. Saving writes a temporary file, reads it back, then renames it.
- `evedit info`, `read`, `set` and `json` do the same from the command line.
- Checked on the whole converted archive: 965 Nova files, 147,209 records, 391,488 fields
  written back byte for byte, 926 saved and reopened. And on the 1,500 ported EV and EV Override
  files: 328,085 records, 814,228 fields, 1,421 saves. No failures.

### 2. The type tables, sprites, themes (done)

- **Type tables.** `evedit types` writes each game's table as JSON: every type, every field in
  order, with offsets, sizes, kinds, options, notes, the types IDs name, and keyed sections. It
  comes from the same templates as the forms, so the two can't disagree.
- **Sprites.** `rlëD`, `rlë8` and `PICT` show as pictures, and sprites play. Their frames go out
  as one PNG sheet and come back from one, any size. Colours can be turned, toned and lightened.
- **HD frames.** For big screens, a sprite can have frames 2, 3 or 4 times the size. EV Edit
  makes them with Scale2x/Scale3x (smooth edges, no new colours) or by blocks, or takes a sheet
  made elsewhere: by hand, by an upscaler, or by an image model. They're kept in the `.evn`
  beside its `.rez` files, as `hd/rleD-128@2x.png`. The original game never sees them.
- **Copy In.** A ship, weapon or sprite comes in from another plug-in with the art it uses: a
  ship brings its `shän`, the `shän` its sprites, a weapon its `spïn` and sound, with their HD
  frames. An `.evn` records where it came from and who made it in `credits.json`.
- **Themes.** Black or white, with one orange accent. Auto follows the system; Dark and Light
  are a click away in the bar.

### 3. The sprite spinner

The owner: "Within EVEDIT, we also want a sprite spinner that helps take art and spin it
appropriately for the ships to use. For each Override, Original, and Nova."

One picture of a ship from straight above, facing up, becomes the frames the game turns it
with, packed the way that game reads them. Checked against each game's own data and `evfiles`:

- **Frames turn clockwise from facing up**, a full turn over the frame count (10° each for 36).
  Nova's ships, and the EV and EV Override TCs ported to Nova, all run this way.
- **EV Nova:** ships take 36 frames a turn, the biggest 64, in 1, 3 or 6 sets (banking,
  folding, animation), square frames from 24 to 192 pixels. The frames are an `rlëD`; the
  ship's `shän` names it (Base Sprite, Base Set Count, Base Frame Size, Frames Per Rotation).
  Weapons and other objects use a `spïn`.
- **Escape Velocity and EV Override:** a ship's sprite is a `PICT` of 6 × 6 frames, row by row,
  with a mask `PICT` the same size, black where the ship shows. The ship's `spïn` (128-191)
  names both, with the frame size and the grid. Of the 3,207 ship `spïn`s in the archive's EV
  plug-ins, 3,183 are 6 × 6; of the 543 in EV Override's, 538. Frame sizes run 16 to 200, nearly
  all a multiple of 8, as the Bibles ask.
- **The camera.** EV and EV Override ships are seen from straight above: a long ship is as long
  facing up as facing right (median 1.0 over 160 EV and 116 EV Override ships). Nova's are
  rendered from a tilted camera: facing up they're about three quarters as long (median 0.745
  over 19 long ships in Nova Ships 1 and 2). So for Nova the turned frames are squashed top to
  bottom by 0.75, the look of Nova's own ships; `squash` 1 turns that off.
- **Size.** Art keeps its own size, pixel for pixel facing up, unless it's too big to turn in
  the frame; then it's made smaller to fit. Left out, the frame is what the art needs (a
  multiple of 8, up to 128). A picture with no see-through parts loses its background colour.

Done:

- `evedit spin`, the `spin` JSON command and the `spin` MCP tool. A Nova ship gets an `rlëD` and
  its `shän` (made if it has none, its other layers left alone, with notes about the layers
  drawn for the old art and the extra-set flags turned off); a `spïn` for anything else. An EV
  or EV Override ship gets the sprite `PICT`, the mask `PICT` and its `spïn`. One undoable step.
  `--preview` only shows the frames.
- **Spin Art in the window**: pick a picture (or drop a PNG on the window, or open EV Edit with
  a plug-in and a PNG), watch the frames turn, choose the ship or `spïn`, the sprite's ID
  (suggested from 9000 up, clear of Nova's own art, which runs to 8080), frames, size and
  camera, and spin. Notes about old layers come up after.
- New resources go in the part beside the ship they're for, else the first part that isn't in
  an "Optional" folder, so they load whether or not a player picks the options. Copy In
  follows the same rule.
- Checked on Nova's own ships: the spun frames' areas match the game's (4,142 pixels against
  4,117 for a 128-pixel ship), and facing up, squashing by 0.75 matches Nova's frames best.
- **The TCs for Nova.** A plug-in for EV Override for Nova or EV Classic for Nova is in Nova's
  layout (an `rlëD` and its `shän`), but its game's ships are seen from straight above, so its
  frames aren't squashed (its `plugin.json` names the game; the window also goes by the base).
- Checked in the game (EVN-Native, 2026-12-01): a ship spun into a new pilot's starting ship
  (128) flies and turns in EV Nova, EV Override for Nova and EV Classic for Nova.

Next:

- **Sets**: banking frames (three sets) from three pictures, and engine-glow and lights layers
  spun with the ship so they stay lined up.
- **From a 3D model**: a model (OBJ or glTF) rendered with a light that stays put, as the
  games' own ships were made, at each game's camera. That needs a renderer: our own, or a
  crate the owner clears.

### 4. Assistants: MCP and an assistant in the window

So people can get creative with Claude, Gemini and others.

- **`evedit mcp`** (done): an MCP server over the same JSON commands, on standard input and
  output. Tools: open, summary, read, set, rename, undo, redo, types, sprite (a picture the
  assistant sees), set_sprite, adjust_sprite, make_hd, set_hd, hd, remove_hd, copy_from, spin,
  close, and save and save_as, marked for use only when the person asks. Resources: each game's type
  table, the conventions, and each open plug-in's summary. No new libraries: the protocol is
  written out in `crates/evedit/src/mcp.rs`.
- **Next: the window as the server.** Today `evedit mcp` edits its own copy of a file. The window
  will serve the same tools on a local socket, so an assistant's changes show in the window as
  they happen, and the person sees, undoes and saves them there.
- **An assistant panel in the window.** The person picks Claude, Gemini, or another model, and
  uses their own key. The key stays in the system's keychain and goes only to that model's
  company, never to evedit.net. The panel shows each change the assistant makes as a step; Undo
  takes it back.
- **What they can do.** Write missions and descriptions in a plug-in's voice. Balance ships and
  weapons from the numbers. Build a new ship from a description. Recolour a sprite, make HD
  frames, or, with an image model, draw a ship from above and spin it, or draw new frames for a
  sheet laid out like the export.
- **What they can't.** Save without the person, publish ever, or reach files the person didn't
  open.

### 5. The type tables as the source of truth on evedit.net

So any assistant can look up the formats in one place.

- Publish `types/nova.json` (then `override.json` and `ev.json`) and a page a type, made from
  `evedit types` when the site builds. The site and the editor read the same tables.
- An `llms.txt` at evedit.net that points assistants to the tables, the conventions (big-endian,
  Mac Roman, how IDs and keyed sections work) and the plug-in format.
- Link each field to its place in the Bibles in the library, for people.
- The site's code lives in EVN-Native's `site/`; this repository gives it the JSON.

### 6. EV and EV Override layouts (done)

- EV Edit's templates for both games' records (`templates/classic.tmpl`), written from their
  Bibles and checked against classic EV-Edit's templates. A field the game counts from 0 (a
  weapon's graphic, a mission's reward government) still names the record it means.
- A plug-in opens in its game's layouts by its Finder type (`Mpïf`, `Opïf`), or else by its
  records' sizes: a `.rez` has no type. Records both older games store alike go by the base
  game, else Escape Velocity's.
- Records from the games' earlier versions are shorter (EV 1.0's systems, EV Override 1.0's
  ships and the rest): they read whole too.
- Checked on Ambrosia's archive of unported plug-ins: 86,725 of 86,733 records in the EV
  plug-ins and 15,076 of 15,087 in the EVO ones read whole; the rest are sizes no editor of
  their game made (`EVEDIT_UNPORTED` runs it, in `tests/classic.rs`).
- `evedit types --game ev` and `--game evo` give their type tables, for evedit.net to publish.
- `.evo` and `.ev` files already ported to Nova's layouts stay Nova plug-ins, as before.
- Making records (new, duplicate) and copying sprites in still work in Nova's layouts only: save
  an EV or EV Override plug-in as an EVN-Native one first, which ports it.

### 7. HD frames in the game

- EVN-Native draws a sprite's `hd/` sheet when the game is shown at a zoom of 2 or more. That's
  engine work on EVN-Native's side, after its M3.
- The sheet: cells `scale` times the frame size, frames left to right then down, as many to a
  row as the sheet's width holds. A plug-in's own sprites always beat a pack's.
- HD frames of the game's own art are still Ambrosia's art: they need the same permission as the
  game's data before they're posted.

### 8. New plug-ins and total conversions

- **A base game (done).** A `Nova Files` folder, or a TC's folder or zip: EV Nova, EV Override
  for Nova, EV Classic for Nova, or another. Its game is its `tc.json`'s (EV Override for Nova's
  extension `evo` means its plug-ins are EV Override's), else its data files' (`Nova Data`,
  `Override Data`, `EV Data`), else its folder's name. `base` in the session, `--base` on the
  command line.
- **New plug-ins (done).** An `.evn` with one empty `.rez` and a `plugin.json` naming the base's
  game. Checked on EV Override for Nova's data: a ship like its Shuttle came with its `shän`,
  pictures and descriptions at the first free ID (175).
- **New TCs (done).** A zip with `Nova Files/`, `tc.json` (name, version, extension: the name's
  initials unless given) and `plugin.json` (`tc`, its game its own name). From a base, the
  base's `.rez` files, movies, music and fonts come in to change; from nothing, one empty data
  file. Made from EV Classic for Nova: 5 data files, 2,076 resources, in 6 seconds. Whether the
  launcher and the shell take it as an edition is EVN-Native's side: the shell finds a TC by its
  `Nova Files` folder, in a folder or a zip.
- **Free IDs (done).** Free in the plug-in and the base, with Nova's tied resources free too.
  The range each type can use comes from the templates' coded ranges (every range naming
  `gövt` reaches 128-383) and, where none says, the Nova Bible (outfits 128-639 and missions
  128-1127, from their description IDs).
- **New records (done).** The type's size, each field at its default: -1 for ID fields and for
  numbers with a None option, else 0. Or `like` another, with what's tied to it.
- **References (done).** `ids.rs` reads what each field names: ID fields (with their base,
  `'spïn' 3000`) and coded ranges (`10000..10255 ~128 'gövt'`, high-to-low ones too). On Nova's
  own data it finds 22,045 references Nova has, and 1,040 it doesn't: 889 are mask PICTs Nova
  no longer uses, 147 an advice field left at 0, and 4 are real dangling references in Nova.
  ResForge's `'STR ' 9100+99` is a string in an `STR#` list, not a resource, so it's skipped.
- **Renumber and delete (done).** Renumbering moves the resource and what's tied to it, and
  rewrites each field naming them in its own way; it refuses when a field can't hold the new ID,
  or the file has it. HD frames move with a sprite. Deleting takes what's tied too, and says
  which fields still name it. Both are one undoable step.
- **In the window (done).** New… (a plug-in or a TC, on the base or on nothing), Base Game…
  (a folder or a TC's zip, remembered for each game and found again when a plug-in of that
  game opens), Add… (a "+" by each type, a free ID, blank or like another), and Duplicate,
  Renumber (in place, on the ID) and Delete (it says what still names it) on a resource. A
  folder or zip dropped on the window, or given at launch, that isn't a plug-in becomes the
  base. Checked by clicks on a copy, building on EV Override for Nova: add, duplicate, the
  renumber box, delete, undo, and the New and Base dialogs; typing and the save panel weren't
  reachable from a background test.
- Next: references from the base game's records into a plug-in (a plug-in that renumbers a
  ship the base's missions name); renumbering several at once (a block of IDs, to make room).
- Play-test: hand the plug-in to EVN-Native's launcher and play it.

### 9. Saving in other forms

- **Save As `.evn` (done).** Any plug-in saves as an EVN-Native plug-in and editing goes on in
  the new file: `evedit to-evn`, `save_as` with `evn`, or Save As… with a name ending `.evn`,
  `.evo` or `.ev` (and a button where HD frames need one). A Nova plug-in in any form becomes
  one `.rez` inside, its resources as they are, undo history kept. An EV or EV Override plug-in
  in its own layout is ported onto Nova by `evfiles`' porter against its TC's own records
  (EV Override for Nova's or EV Classic for Nova's Nova Files, which EV Edit asks for): checked
  on the 306 single-file EV and EV Override plug-ins in the archive, every resource the same as
  EVN-Native's converter makes. The original file is never changed.
- Export to the original forms: a Mac resource fork (MacBinary or a file with a fork), and a
  `.rez` for Windows Nova.

### 10. Publish to evedit.net

- Each install makes a signing key, tied to a nickname. Only that key posts new versions of a
  plug-in it published. The server is EVN-Native's `site/api`.
- Credits from Copy In go into the plug-in's page. When `evfiles` gets a `credits` field in
  `plugin.json`, `credits.json` moves there (an EVN-Native change).

### 11. Windows, Linux, and the browser

- Builds for Windows and Linux. The window has nothing macOS-only but the Mac resource fork,
  which other systems open as MacBinary, BinHex or AppleDouble.
- **Written:** `.github/workflows/desktop.yml` tests and builds on GitHub's Windows and Linux
  machines (an NSIS installer, an AppImage and a .deb) and puts them on a release, named
  `EVEdit-<version>-windows-setup.exe`, `-linux.AppImage` and `-linux.deb`. The library, the
  command line and the tests compile for both from the Mac; the workflow hasn't run on GitHub
  yet. The Mac zip is `tools/package-mac.sh` (universal, Developer ID); README.md's Releasing
  has the steps, notarizing among them.
- The core is Rust, so it can also run in the browser at evedit.net through WebAssembly.

### 12. Pictures in place (done)

The owner: "allow visual custom changes IE importing a picture for a planetary background" and
"make it easier to customize the start screen, text scrolling, etc."

- A PNG or JPEG goes in as the game's own `PICT` (32-bit, as Nova's), made the size of the one
  it replaces: Fill crops evenly, Fit puts it on black, Stretch stretches.
- **Landscapes.** A planet shows its Custom Landscape, else `PICT` 10000 + its Type, which
  planets drawn alike share (all 147 of Nova's landable, inhabited planets on -1 follow this).
  Importing gives the planet its own, at a free ID clear of the shared ones, so the others keep
  theirs. Nova's are 612 × 285; EV's and EV Override's 333 × 271. In the window, above a
  `spöb`'s fields.
- **The start screen.** The title while the game loads (`PICT` 131, 832 × 624 in all three), the
  main menu (8000: Nova 1024 × 768, EV and EVO 832 × 760; Nova's buttons and animated logo stay
  on top of it), the opening logo (8100), the About screen's text (`dësc` 32767) and the
  acknowledgements (32766), and each starting character's intro: pictures one to four (`chär`
  Picts and Delays) and its text (`Intro Text`), which EVN-Native shows in a box after the
  pictures. In the window, the bar's Start screen, with previews of the About text (rolled up
  to read through) and the intro playing.
- Checked in the game (EVN-Native, 2026-12-01): in EV Nova the title, the main menu, intro
  picture 1, the intro text and Port Kane's landscape; in EV Override for Nova the title, the
  main menu and Earth's landscape; in EV Classic for Nova the title, the main menu and Levo's.
  A plug-in's About text shows in Nova's About box. There EVN-Native runs its lines together,
  Nova's own About text too (the carriage returns don't break lines), and it stays still: an
  engine matter, told to EVN-Native. Text EV Edit writes keeps the games' carriage returns.

## Known issues

- Once, relaunching the app came up blank and didn't quit; it opened fine after that. Not seen
  again. Watch for it.
- A few records in Ambrosia's EV and EVO archives are sizes no editor of their game made (an
  EV plug-in's 80-byte systems, 116-byte ships): they read with a note, their extra bytes shown.
