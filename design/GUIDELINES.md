# Vey design guidelines

These are the design-side rules for Vey's interface. They summarise what the
shipped UI already does so mockups and reviews have a stable reference. The
authoritative runtime contract is `docs/MATERIAL-STYLE.md`; this file is the
design workspace view of the same rules.

## Canvas and surfaces

- Dark-only. `color-scheme: dark`; there is no light theme.
- Open canvas: page backgrounds are flat and uncarded. Do not add decorative
  backing cards to page canvases, home shortcuts, settings sections or album
  cards.
- Restrained near-neutral surfaces. Interaction boundaries (search fields,
  mobile dock, modal surfaces) may carry a surface fill; content surfaces stay
  open.
- One accent. The brand lime ramp is the only saturated color. Static blue is
  the default fixed accent; Dynamic derives the accent from artwork.
- Artwork placeholders share one neutral tone. Covers use consistent rounded
  corners (`radius-md`, 12 px).

## Color roles

| Role | Token | Use |
| --- | --- | --- |
| Canvas | `neutral-0` | App background |
| Surface | `neutral-100` | Dock, header, raised panels |
| Surface raised | `neutral-150` | Cards, popovers |
| Surface overlay | `neutral-200` | Menus, dialogs |
| Surface sunken | `neutral-50` | Inputs, wells |
| Text | `ink-100` | Primary copy |
| Text muted | `ink-200` | Secondary copy |
| Text soft | `ink-150` | Tertiary copy |
| Text faint | `ink-300` | Placeholders, hints |
| Accent | `brand-500` | Primary actions, focus, progress |
| Accent hover | `brand-300` | Hover/selected accent |
| On accent | `brand-ink` | Label on a brand fill |
| Focus ring | `brand-300` | Keyboard focus indicator |
| Status | `status-ok` / `status-warn` / `status-danger` | Feedback only |

Contrast floors (checked by `src/design_tokens.rs`):

- Body text (`ink-100`, `ink-200`, `ink-300`) ≥ **4.5:1** on `neutral-0/100/150/200`.
- Accent text (`brand-300`, `brand-500`) ≥ **3:1** on the same surfaces.
- Brand pill labels (`brand-ink` on `brand-500/300`) ≥ **4.5:1**.

Neutral artwork produces a neutral dynamic palette; transparent artwork uses the
lime seed. Palette extraction runs on artwork change only, never per frame.

## Typography

- Interface font: Roboto / Segoe UI / system-ui. Monospace: DM Mono.
- Japanese glyphs: Noto Sans JP. Lyric display: Satoshi 500/700.
- Scale (px): micro 11, xs 12, sm 13, md 14, card 15, lg 16, xl 20, 2xl 24,
  3xl 28.
- Shipped UI sizes are `rem` literals on a 14 px baseline so the Android system
  font scale applies. `ui/tokens.slint` stays in px because `rem` is rejected
  inside a Slint global component.
- Muted copy is used at 12–13 px, so it must meet the 4.5:1 body floor.

## Spacing, radius, metrics

- Space scale: 4, 8, 12, 16, 20, 24, 32, 48 px.
- Radii: xs 4, sm 8, md 12, lg 16, pill 999.
- Metrics: sidebar 240 / rail 72, top bar 64, player bar 72.
- Control heights: 2xs 24, xs 28, sm 32, md 36, lg 40, xl 44.
- Every interactive control is at least **44×44 dp** on touch platforms. A
  slider exposes a ≥44 px hit band, not a 3 px strip.

## Motion

- One easing family: `cubic-bezier(0.2, 0, 0, 1)` standard, 120/180/280 ms.
- Page travel: `cubic-bezier(0.45, 0, 0.55, 1)`, 240–520 ms by distance.
- Palette fades: one second, smootherstep, interrupted fades start from the
  displayed palette.
- Reduced motion applies changes immediately and disables travel, waves and
  focus crossfade while retaining timed lyric fill.
- Pause freezes ambient motion. No artwork decoding or blur runs per frame.

## Focus and input

- Every interactive control owns a `FocusScope` below its `TouchArea`, with
  `focus-on-click: false`, Enter/Space activation and a visible
  `Tokens.focus-ring`.
- Keyboard traversal is complete; focus is never trapped by a sibling scope.
- Back is an in-app stack action; only the root may leave the app.
- When the soft keyboard is visible, the viewport, dock and dialogs stay above
  it.

## Layout contracts

- Desktop header collapses below ~1180 px; sidebar auto-collapses below 1180 px;
  player header collapses below 1120 px of content width.
- Settings is one centered column capped at 840 px with 32 px mobile gutters.
  Rows are borderless; groups are separated by a section label.
- Mobile dock is one tonal surface with playback and navigation; a thin
  internal divider separates the rows.
- Landscape is an explicit layout branch, not a compact phone.
- Player surfaces are borderless and open; artwork and lyrics stay borderless.

## Voice

- Ukrainian is the source language; other locales come from
  `locales/catalog.tsv`. Source text is never translated in place.
- Plurals go through `I18n.np(count, one, few, many)`; call sites never assemble
  the suffix.
- Labels are short and literal. No marketing tone in the interface.
