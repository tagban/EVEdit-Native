# ResForge's Nova templates

`NovaTemplates.rsrc` is `Plugins/Sources/NovaTools/Templates.rsrc` from
[ResForge](https://github.com/andrews05/ResForge) by Andrew Simmonds, MIT licence (`LICENSE` here).

- Taken from commit `74edf492142e9f54c43e4b48f06aa4113b8e29e2`, on 2026-12-01.
- SHA-256 `f5b6777cb30390bbd2d4df0e393ae83b933ababedcb70554bfd239dfcd1b9334`.
- Unchanged. It's a resource file in the data fork: one `TMPL` resource for each of EV Nova's 23
  data types, a few shared parts (`oütf.ModTypes`, `wëap.Projectile1`...), and templates for
  pilot files.

EV Edit builds its forms from these templates (`crates/evedit-core/src/tmpl.rs`). EVN-Native's
`tools/nova_types.py` reads the same file to write `docs/plugin-types-nova.md`.
