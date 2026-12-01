# Boot / splash screen

Design spec and generator for the Vey boot splash: the image shown while the
app starts and the store/UI are preparing.

The splash is a design asset. It is generated, not hand-drawn, so it always
matches the current logo and canvas token.

## Spec

| Property | Value |
| --- | --- |
| Canvas | `neutral-0` `#101110` |
| Logo | `assets/logo/vey-logo-transparent.png` |
| Placement | Centered, both axes |
| Logo width | 38% of the canvas width |
| Clear space | One logo width on all sides |
| Text | None |
| Motion | None (static image; the app controls any fade) |
| Format | PNG, RGBA where the canvas is not painted |

Two outputs are generated:

| File | Size | Use |
| --- | --- | --- |
| `assets/splash/vey-splash-square.png` | 1024×1024 | Mobile, centered window |
| `assets/splash/vey-splash-wide.png` | 1920×1080 | Desktop, letterboxed window |

## Generate

```powershell
pwsh design/scripts/boot-splash.ps1
```

Or as part of the full bootstrap:

```powershell
pwsh design/scripts/bootstrap.ps1 -Splash
```

The script reads the transparent logo, paints the canvas color, centers the
logo at the specified width and writes both PNGs. It uses `System.Drawing`, so
it runs on Windows PowerShell and PowerShell 7 on Windows.

Re-run after changing the logo or the `neutral-0` token.

## Wiring into the app

The splash is not yet wired into the native shell. When it is:

- Show it before the Slint window is ready; hide it on the first frame.
- Keep the window borderless and centered while it is visible.
- On reduced-motion or slow startup, hold the image without adding a spinner —
  the interface itself is the progress signal once it appears.
- Do not use the splash as a placeholder for missing artwork; artwork
  placeholders stay neutral and in-surface.

## Files

```
design/
├── BOOT.md                      This file
├── assets/logo/vey-logo-transparent.png   Source logo
├── assets/splash/vey-splash-square.png    Generated
├── assets/splash/vey-splash-wide.png      Generated
└── scripts/boot-splash.ps1               Generator
```
