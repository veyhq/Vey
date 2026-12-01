# Slint design files

The `slint/` folder holds the design-side Slint sources. They are a reference
for how the shipped UI is built; they are **not** part of the app compile graph
(`crates/vey-ui/build.rs` compiles `ui/main.slint` only).

```
slint/
├── tokens.slint     Design token global, mirrors assets/design-tokens.json
├── components.slint Reusable design-system components
└── mockups/         Standalone screens: home, player, settings
```

## tokens.slint

`DesignTokens` is a design-side copy of the runtime token global
(`ui/tokens.slint`). Keep the values equal to `assets/design-tokens.json`; the
mockups import this file so the folder is self-contained and can be previewed
without the app build.

The runtime file is generated from the JSON and checked by
`src/design_tokens.rs`. Never hand-edit `ui/tokens.slint` or
`assets/design-tokens.css`; change the JSON and regenerate.

## components.slint

Design-system components that mirror the shipped `ui/controls.slint`:

| Component | Purpose |
| --- | --- |
| `AppButton` | Bordered or primary action, pill radius |
| `IconButton` | 44 px circular icon action |
| `Chip` | Filter/segmented choice |
| `SettingsRow` | Borderless settings line with title and optional subtitle |
| `SwitchRow` | Settings line with a trailing switch |
| `SectionLabel` | Group heading |
| `Card` | Raised surface with a border and `radius-md` |
| `SongRow` | List row with cover, title, secondary text and badges |

Each component follows the same contract as the shipped controls:

- A `TouchArea` with a `FocusScope` below it.
- `focus-on-click: false`, Enter/Space activation.
- A visible ring from `DesignTokens.focus-ring` when focused.
- Sizes from the token scale, never hardcoded literals.

## mockups/

Each mockup is a standalone `Window` that imports `tokens.slint` and
`components.slint`:

| File | Shows |
| --- | --- |
| `home.slint` | Home shelves, header, sidebar and playback dock |
| `player.slint` | Player surface: artwork, transport, lyrics and queue |
| `settings.slint` | Centered settings column, section groups, subpage header |

Mockups are static: no callbacks, models or data. They exist to agree on
hierarchy, spacing and proportion before the behaviour is built.

## Previewing

The design files are not in the app include path, so they are not compiled by
`cargo build`. To preview one, open it with a Slint viewer that supports
standalone files, for example:

```powershell
slint-viewer design/slint/mockups/home.slint
```

If the viewer is not installed, the files can still be read as the design
reference. Do not add `design/slint/` to the app build; the shipped UI lives in
`ui/`.

## Conventions

1. **Import tokens, not literals.** Use `DesignTokens.*` for every color,
   length, radius and duration.
2. **Use `rem` for type.** The shipped UI derives sizes from the 14 px
   baseline; keep mockups in `rem` so the Android font scale is represented.
3. **Name callbacks as documented actions.** A mockup may declare
   `callback play-clicked()` to show intent, but it has no handler.
4. **Keep it illustrative.** Do not copy runtime-only concerns (retained
   models, async state, platform insets) into a mockup.
5. **Stay in sync.** After a token change, re-run
   `pwsh design/scripts/bootstrap.ps1 -Tokens` and update `tokens.slint` from
   the JSON.
