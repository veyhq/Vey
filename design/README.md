# Vey design folder

This is the design-side workspace for Vey's look: the token scale, Slint design
files, brand assets, UI mockup notes and the boot/splash generator.

Nothing in this folder is compiled into the app. The runtime copies stay where
the build expects them, and this folder mirrors them so design work has one
place to read from.

| Runtime file | Role | Design copy |
| --- | --- | --- |
| `assets/design-tokens.json` | Source of truth for the token scale | `slint/tokens.slint`, `mockups/token-preview.html` |
| `ui/tokens.slint` | Native Slint token global | `slint/tokens.slint` |
| `assets/design-tokens.css` | Web token mirror | `mockups/token-preview.html` |
| `ui/controls.slint`, `ui/main.slint` | Shipped components and layout | `slint/components.slint`, `slint/mockups/` |
| `assets/vey-logo*.png`, `assets/icons/`, `assets/fonts/` | Shipped brand assets | `assets/` |

`src/design_tokens.rs` checks that the three runtime token copies agree and that
the dark palette meets the contrast floors. Run it after any token change:

```powershell
cargo test --locked --lib design_tokens
```

## Layout

```
design/
├── README.md            This file — index and workflow.
├── index.html           Live animated design specimen (open in a browser).
├── GUIDELINES.md        Vey design guidelines: color, type, space, motion, focus.
├── SLINT.md             How to read and edit the Slint design files.
├── MOCKUPS.md           UI mockup notes: surfaces, breakpoints, layout contracts.
├── BOOT.md              Boot/splash screen spec and regeneration.
├── scripts/
│   ├── bootstrap.ps1    Scaffold + copy assets + generate splash and token preview.
│   └── boot-splash.ps1  Boot splash generator only.
├── slint/
│   ├── tokens.slint     Design-side token global (mirrors the runtime scale).
│   ├── components.slint Reusable design-system components.
│   └── mockups/         Standalone mockup screens (home, player, settings).
├── assets/
│   ├── logo/            Vey logo, opaque and transparent.
│   ├── icons/           Lucide icon set used by the UI.
│   ├── fonts/           Font licences and README; binaries via bootstrap.
│   └── splash/          Generated boot/splash images.
└── mockups/
    └── token-preview.html  Generated token swatch sheet.
```

## Specimen page

Open `design/index.html` in a browser to see the whole system live:

```powershell
start design/index.html
```

It is self-contained: tokens, type, space, motion demos, interactive
components, the generated boot splash and CSS mockup illustrations. Click any
colour swatch to copy its value. The page references the logo, icons and
splash images from `design/assets/`, so open it from the folder rather than a
remote host.

## Bootstrap

Run the bootstrap script from the repository root:

```powershell
pwsh design/scripts/bootstrap.ps1
```

It performs four steps, each also available on its own:

```powershell
pwsh design/scripts/bootstrap.ps1 -Scaffold   # create/repair the folder tree
pwsh design/scripts/bootstrap.ps1 -Assets     # copy logo, icons and fonts
pwsh design/scripts/bootstrap.ps1 -Splash     # generate design/assets/splash/*.png
pwsh design/scripts/bootstrap.ps1 -Tokens     # regenerate mockups/token-preview.html
pwsh design/scripts/bootstrap.ps1 -Verify     # run the Rust token sync test
```

`-Assets` copies the font binaries from `assets/fonts/` into
`design/assets/fonts/`. The binaries are ignored by git (see
`design/assets/fonts/.gitignore`); the licences and README are tracked. Delete
the local copies and re-run `-Assets` to refresh them.

`-Splash` and `-Tokens` write generated files. Re-run them after changing the
logo or `assets/design-tokens.json`.

## Editing rules

1. **Tokens first.** Change `assets/design-tokens.json`, then re-run
   `-Tokens` and the Rust sync test. Do not hand-edit `ui/tokens.slint` or the
   CSS mirror.
2. **Design files are illustrative.** `slint/` files are a design reference and
   are not part of the Slint compile graph. Keep their values equal to the
   runtime tokens so the reference stays honest.
3. **Mockups are static.** They show layout and hierarchy, not behaviour. Real
   interaction lives in `ui/`.
4. **Assets are copies.** Edit the canonical file under `assets/` first, then
   re-run `-Assets`. The design copies are regenerated, not authored.
5. **Generated files say so.** Every generated file carries a header comment;
   do not edit it by hand.

## Related documents

- `docs/MATERIAL-STYLE.md` — the shipped tonal interface contract.
- `docs/APPEARANCE.md` — color modes, palette animation and checks.
- `docs/UI-REWORK-SPEC.md` — platform layout contracts and the token decision.
- `docs/LOGO.md` — logo provenance and usage.
- `.agent/project.md` — where the runtime counterparts live.
