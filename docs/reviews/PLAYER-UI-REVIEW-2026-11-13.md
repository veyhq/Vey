# Player UI review — 2026-11-13

Reviewed the persistent playback dock and Now Playing layouts: mobile and
desktop dock, cover, lyrics and queue tabs, expanded and focus modes, compact
portrait/landscape, and the lyrics-tools/appearance overlays.

## Findings and fixes

- The dock title opened Now Playing, but its artwork was passive. The two parts
  now use the same open-player action on desktop and mobile. The seek rail keeps
  its separate seek action.
- Pointer activation focused the title and seek rail. Their hover/focus gloss
  then remained over the dock after navigation or seeking. Pointer actions no
  longer retain focus or a selection fill; keyboard navigation still has a
  visible outline and the scrubber keeps its slider role and arrow/Home/End
  actions.
- The mobile controls card used fixed heights (108/152/204 px), which could
  clip rows when Android scaled the app text. Its height now follows the
  selected controls layout, with the prior sizes as minimums.
- The tools panel was already rendered above the player, while stale
  `tools-docked` calculations still reserved space in the lyrics/art layout.
  Removed that dead reservation and named the panel's overlay bounds directly.

## Verification

`cargo check --locked --lib` passed. The existing Slint deprecation warnings
come from the copied Braccato UI components. No Android device runtime check was
performed.
