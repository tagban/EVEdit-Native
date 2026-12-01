# Notice

EVEdit-Native is MIT-licensed (`LICENSE`).

## Where the code comes from

EVEdit-Native is the plug-in editor of the EVN-Native project, <https://github.com/tagban/EVN-Native>,
by the same author and under the same licence. It reads and writes plug-in files with EVN-Native's
`evfiles` library, which it uses as a dependency (`crates/evfiles` there); none of that code is
copied here.

## Third-party parts

| Part | Author | License |
| --- | --- | --- |
| `third_party/resforge/NovaTemplates.rsrc`, ResForge's EV Nova templates, unchanged | Andrew Simmonds (andrews05), ResForge | MIT (`third_party/resforge/LICENSE`) |
| Tauri and its plug-ins, linked | the Tauri Programme within The Commons Conservancy | MIT or Apache 2.0 |
| `png` and `base64` crates, linked | the image-rs developers; Marshall Pierce and others | MIT or Apache 2.0 |

`crates/evedit-core/src/sprite.rs` enlarges sprites with Scale2x and Scale3x, the pixel-art
algorithms of Andrea Mazzoleni's AdvanceMAME project (an EPX variant). The code here is our own,
written from the published description of the algorithm.

## The games

Escape Velocity and EV Override were made by Matt Burch and published by Ambrosia Software. Escape
Velocity Nova was made by Matt Burch and ATMOS and published by Ambrosia Software.

This project is not affiliated with or endorsed by any of them. It holds none of the games' code or
data. EV Edit opens the plug-ins and game files a player already has.
