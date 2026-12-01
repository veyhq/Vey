# UI mockups

Notes for the design-side mockups in `slint/mockups/`. They record what each
screen is trying to agree on — hierarchy, spacing and proportion — before the
behaviour is built. The shipped contracts are in `docs/UI-REWORK-SPEC.md` and
`docs/MATERIAL-STYLE.md`.

## Surface inventory

| Surface | File | Key properties |
| --- | --- | --- |
| Home | `slint/mockups/home.slint` | Header + search, sidebar, shelf rows, playback dock |
| Player | `slint/mockups/player.slint` | Artwork, transport, lyric viewport, queue |
| Settings | `slint/mockups/settings.slint` | Centered 840 px column, section groups, subpage header |

## Breakpoints

| Class | Width | Layout |
| --- | --- | --- |
| Phone | 320–430 px portrait | Bottom tabs, mini-player, sheet player |
| Phone landscape | 844×390 | Artwork + metadata left, lyrics/queue right |
| Desktop narrow | 800–1180 px | Collapsed sidebar, compact header, overflow menu |
| Desktop | ≥1180 px | Full sidebar, persistent playback dock |
| Tablet | ~900 px | Two-column settings, wrapped bulk actions |

Desktop DPI 100/125/150 % is a first-class layout, not an afterthought.

## Home

- Header: brand on desktop, one full-width search field on mobile with a
  persistent 44 px clear-action slot.
- Sidebar: auto-collapses below 1180 px. Selected state uses the brand fill
  with brand-ink text.
- Shelves: 16:9 cards, real browse/video targets, no decorative backing cards.
- Dock: one tonal surface; transport and navigation separated by a thin
  internal divider.

## Player

- Standard, expanded and focus layouts; artwork left, lyrics/queue right.
- Mobile: retained-page overlay; cover view opens first, with Cover / Lyrics /
  Queue segmented navigation.
- Transport stays in the lower thumb-reach surface; shuffle and repeat sit
  beside transport on tall phones and move to the tools panel when space is
  tight.
- Lyric viewport is borderless and shares the artwork-derived background.
- No surface collapses to a strip in landscape.

## Settings

- One centered column capped at 840 px, 32 px mobile gutters.
- Flat `SettingsRow` / `SwitchRow` groups separated by `SectionLabel`.
- Fixed subpage header with a back arrow.
- Rows are borderless; do not reintroduce card tiles.
- Every interactive row owns a `FocusScope` and shows a focus ring.

## Reading a mockup

1. Open the `.slint` file and read top to bottom: window, tokens import, then
   layout containers.
2. Check that every color and size comes from `DesignTokens`, not a literal.
3. Compare the hierarchy against this file and `GUIDELINES.md`.
4. Do not look for behaviour — callbacks are declared to show intent only.

## Adding a mockup

1. Create `slint/mockups/<surface>.slint`.
2. Inherit `Window`, import `tokens.slint` and `components.slint`.
3. Build the layout with tokens; add a short header comment naming the surface
   and the breakpoint it represents.
4. List it in the table above and in `design/README.md`.
