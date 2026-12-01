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
- `evfiles` comes from EVN-Native as a git dependency. Until EVN-Native's `crates/evfiles` is on
  GitHub, `.cargo/config.toml` points at a local checkout (see the README). Once it's pushed, pin
  a commit. A crate of its own is only worth it if a third program needs it.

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

### 3. Assistants: MCP and an assistant in the window

So people can get creative with Claude, Gemini and others.

- **`evedit mcp`** (done): an MCP server over the same JSON commands, on standard input and
  output. Tools: open, summary, read, set, rename, undo, redo, types, sprite (a picture the
  assistant sees), set_sprite, adjust_sprite, make_hd, set_hd, hd, remove_hd, copy_from, close,
  and save and save_as, marked for use only when the person asks. Resources: each game's type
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
  frames, or, with an image model, draw new frames for a sheet laid out like the export.
- **What they can't.** Save without the person, publish ever, or reach files the person didn't
  open.

### 4. The type tables as the source of truth on evedit.net

So any assistant can look up the formats in one place.

- Publish `types/nova.json` (then `override.json` and `ev.json`) and a page a type, made from
  `evedit types` when the site builds. The site and the editor read the same tables.
- An `llms.txt` at evedit.net that points assistants to the tables, the conventions (big-endian,
  Mac Roman, how IDs and keyed sections work) and the plug-in format.
- Link each field to its place in the Bibles in the library, for people.
- The site's code lives in EVN-Native's `site/`; this repository gives it the JSON.

### 5. EV and EV Override layouts

- Write templates for Escape Velocity's and EV Override's own record layouts, from their
  Bibles, and check them on the owner's EV and EVO archives the way Nova's were checked.
- Then their plug-ins open as forms in their own layouts, and their tables publish too.
- Until then, `.evo` and `.ev` files (already ported to Nova's layouts) open as Nova plug-ins.

### 6. HD frames in the game

- EVN-Native draws a sprite's `hd/` sheet when the game is shown at a zoom of 2 or more. That's
  engine work on EVN-Native's side, after its M3.
- The sheet: cells `scale` times the frame size, frames left to right then down, as many to a
  row as the sheet's width holds. A plug-in's own sprites always beat a pack's.
- HD frames of the game's own art are still Ambrosia's art: they need the same permission as the
  game's data before they're posted.

### 7. New plug-ins and total conversions

- Start a plug-in on a base game (Nova, EV Override, Escape Velocity, or a TC). Pick free IDs.
- Make a TC: start from a base game's data, change what you like, and package its Nova Files.
- New resources from a type's table, with sensible defaults. Delete and renumber, fixing the
  IDs that point at them.
- Play-test: hand the plug-in to EVN-Native's launcher and play it.

### 8. Saving in other forms

- Save As `.evn` from any form, so any plug-in can keep HD frames and credits.
- Export to the original forms: a Mac resource fork (MacBinary or a file with a fork), and a
  `.rez` for Windows Nova.

### 9. Publish to evedit.net

- Each install makes a signing key, tied to a nickname. Only that key posts new versions of a
  plug-in it published. The server is EVN-Native's `site/api`.
- Credits from Copy In go into the plug-in's page. When `evfiles` gets a `credits` field in
  `plugin.json`, `credits.json` moves there (an EVN-Native change).

### 10. Windows, Linux, and the browser

- Builds for Windows and Linux. The window has nothing macOS-only but the Mac resource fork,
  which other systems open as MacBinary, BinHex or AppleDouble.
- The core is Rust, so it can also run in the browser at evedit.net through WebAssembly.

## Known issues

- Once, relaunching the app came up blank and didn't quit; it opened fine after that. Not seen
  again. Watch for it.
- HD frames need an `.evn` (milestone 8 adds Save As `.evn`).
- EV and EV Override plug-ins in their own layouts show bytes until milestone 5.
