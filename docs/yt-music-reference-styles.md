# YouTube Music reference styles (captured 2026-11-29)

Collected from the user's logged-in Edge (`music.youtube.com`) via live
`getComputedStyle` reads in the `browse` tab, not guessed from screenshots.

| Element | Measured value |
| --- | --- |
| `body` background | `rgb(3, 3, 3)` |
| `ytmusic-guide-renderer` (sidebar) | width 240px, transparent, white ink, 14px |
| `ytmusic-nav-bar` | height 64px |
| `ytmusic-player-bar` | height **72px**, no radius |
| Cover images in shelves | 196×196, `border-radius: 12px` |
| Search `input` | height 40px, font-size 16px, colour `rgba(255,255,255,0.5)` |
| Chip renderer | outer 103×84, margin `6px 6px 6px 0`, padding `40px 0 8px` |
| Guide playlist play button | 24×24, white `rgb(255,255,255)`, `border-radius: 50%` |
| Card overlay play button | 32–48×32–48, transparent, white glyph |
| Full-player play button | white circle, black glyph |

## Applied to Vey

- `Transport` brand button: 52px → **40px**, white fill, black glyph, 18px icon.
- `home-feed` covers: 8px → **12px** radius (matches measured YT value).
- Content surface: `neutral-100` → `neutral-50` (`#050505`, close to `#030303`).
- Sidebar stays 240px; search stays 40px; player bar stays 80px full-width
  (user explicitly requested a taller bar than YT's 72px earlier).

Previous pass (documented in `docs/UI-REVIEW-2026-11-29.md`): flat content
surface, ambient only on player, gray nav selection, outlined dark chips,
compact `mark + Vey` header.
