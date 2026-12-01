# Vey UI Review Swarm — 50-agent ecosystem

Status: defined 2026-11-11; refined 2026-11-30 for the native PC shell and
narrow-window coverage. First full run: 2026-11-11.
Owner: coding agent. Scope: the Vey UI (native PC/mobile Slint shells, web
shell, controllers, browser bridge, Braccato widget, screenshots) at the
current working tree.

This file is the reusable definition of the swarm. It is not a findings
report; run results live in `docs/UI-REVIEW-<date>.md`.

## 1. Purpose

One agent cannot hold a 390 KB Slint tree, a 4500-line controller, a 44-script
browser widget and 120+ fixture screenshots in context at once. The swarm
splits the UI into about 50 single-scope review agents that run in parallel, each
grounded in the same contracts, each returning the same report shape. The
orchestrator (the main session) deduplicates and prioritises the reports into
one review document.

### 1.1 Shell map (read this before assigning a scope)

The three shell trees are separate and have diverged. A finding in one does not
automatically apply to the others.

| Target | Entry point | Use |
| --- | --- | --- |
| Windows / native desktop | `crates/vey-ui/src/pc/main.slint` | Primary target; includes header, sidebar/narrow drawer, page hosts and player stage |
| Native platform components | `ui/platform/desktop.slint`, `ui/shared/controls.slint`, `ui/views/*.slint` | Shared by the PC shell |
| Android | `crates/vey-ui/src/mobile/main.slint`, `ui/platform/android.slint` | Touch shell |
| Web / WASM shell | `ui/main.slint` | Browser shell only; **not** the Windows app |

Screenshot fixtures are produced by `cargo run --locked --bin vey -- --screenshots`
with `PLAYERVF_SCREENSHOT_DIR`; the latest review set is under
`docs/screenshots/` and the narrow regression set is `28-narrow-player`,
`29-narrow-*`, `30-narrow-*`. Do not review `ui/main.slint` as if it were the
Windows UI.

## 2. Contracts every agent must read first

| Contract | File |
| --- | --- |
| Platform contracts (Android/Windows/Web), design-system decisions, findings register | `docs/reviews/UI-REWORK-SPEC.md` |
| Design and performance contracts | `.agent/project.md` §"Design and performance contracts" |
| Known open issues and documented gaps | `.agent/issues.md` |
| Commands and fixture scope | `.agent/workflow.md` |

Agents must not report a documented, already-known gap as a new finding. They
may report that a documented gap is fixed, worse, or misunderstood.

## 3. Agent roles (52; the trigger name stays "50 agents")

### Group A — Slint shell and controllers (18)

| ID | Name | Scope |
| --- | --- | --- |
| A1 | shell-core | `crates/vey-ui/src/pc/main.slint` window state, back stack, IME reserve, breakpoints (`narrow-shell` <760, `tablet` <1180), safe-area insets, dialog focus handoff, dynamic palette wiring |
| A2 | nav-sidebar | PC shell header, sidebar/rail, narrow slide-over drawer + scrim, content canvas, page hosts; parity notes for the web shell |
| A3 | pages-home-search | PC shell Home/Explore/Search hosts, chip row, quick shelf, `ui/views/home-feed.slint` |
| A4 | pages-library | PC shell Library header (`DesktopLibraryHeader`), five collection tabs including Downloads, selection, loading/error/empty states, narrow list |
| A5 | player-stage | PC shell Now Playing stage; `ui/platform/desktop.slint` header/media/bar; lyrics stage; up-next queue; art column hidden below 820px content width |
| A6 | player-compact-dialogs | PC shell dialogs, Settings overview and subpages, dock compaction, narrow dialog sizing |
| A7 | controls | `ui/shared/controls.slint` (all): every interactive control, focus ring, touch metrics |
| A8 | home-feed | `ui/views/home-feed.slint` (shelf cards, chips, mobile quick list) |
| A9 | lyric-settings | `ui/lyrics/lyric-appearance.slint`, `ui/lyrics/lyrics-settings.slint`, `ui/lyrics/lyric-theme-picker.slint` |
| A10 | lyric-render | `ui/lyrics/native-lyrics.slint`, `ui/lyrics/braccato-lyrics.slint`, `ui/lyrics/lyric-types.slint` |
| A11 | overlays | `ui/shared/media-slot.slint`, `ui/theme/player-theme.slint`, `ui/shared/motion.slint`, `ui/platform/dock-identity.slint` |
| A12 | tokens | `ui/shared/tokens.slint`, `assets/design-tokens.json`, `assets/design-tokens.css`, `src/core/diagnostics/design_tokens.rs` |
| A13 | i18n | `locales/catalog.tsv`, `ui/shared/i18n.slint`, `src/i18n.rs` |
| A14 | controller | `src/app.rs`: back stack, view models, dialog dispatch, track actions |
| A15 | wasm-controller | `src/web.rs` |
| A16 | dialogs-android | `src/dialogs.rs`, `src/android.rs`, `android/java/app/vey/VeyBridge.java` |
| A17 | settings-model | `src/preferences.rs`, `src/themes.rs` |
| A18 | ui-tests | `tests/*.rs`, `examples/android_layout.rs`: layout fixture coverage |

### Group B — Browser bridge and Braccato widget (10)

| ID | Name | Scope |
| --- | --- | --- |
| B1 | widget-core | `tools/braccato-widget/widget.ts` |
| B2 | widget-ambient-clock | `tools/braccato-widget/ambient.ts`, `clock.ts`, `widget.css` |
| B3 | widget-build | `tools/braccato-widget/build.mjs`, `package.json`, `serve.mjs` |
| B4 | camera-source | `tools/braccato-widget/player-motion-source.js` + generated `web/player-motion.js` consistency |
| B5 | web-bridge | `web/bridge.js` |
| B6 | web-modules | `web/account.js`, `web/artwork-fetch.js`, `web/video-surface.js`, `web/index.html` |
| B7 | widget-tests-1 | `test.mjs`, `app-test.mjs`, `refinement-test.mjs`, `material-test.mjs` |
| B8 | widget-tests-2 | `phone-test.mjs`, `appearance-test.mjs`, `playlist-test.mjs`, `home-feed-test.mjs`, `search-input-test.mjs` |
| B9 | widget-tests-3 | `lyrics-sync-test.mjs`, `syllable-test.mjs`, `cue-boundary-test.mjs`, `clock-test.mjs`, `stability-test.mjs`, `recovery-test.mjs`, `ambient-test.mjs` |
| B10 | widget-tests-4 | `track-transition-test.mjs`, `camera-presentation-test.mjs`, `stage-navigator-test.mjs`, `custom-theme-test.mjs`, `theme-presets-test.mjs`, `lyric-appearance-test.mjs`, `player-performance-test.mjs`, `navigation-*-test.mjs`, `artwork-*-test.mjs` |

### Group C — Screenshot review (13)

Each agent reads its PNGs with the file reader and reports only visible
defects (clipping, overlap, misalignment, overflow, contrast, broken art,
wrong platform chrome, inconsistent spacing). Fixture intent is unknown to the
agent; it reports what it sees and flags uncertainty.

| ID | Name | Images (under `docs/screenshots/`) |
| --- | --- | --- |
| C1 | desktop-pages | `ui-review/01-home, 03-explore, 04-library, 05-liked, 06-search, 08-settings, 09-playlist` |
| C2 | desktop-player | `ui-review/10-nowplaying, 11-nowplaying-standard, 12-nowplaying-tools, 13-lyrics-stage, 14-lyrics-instrumental, 15-lyrics-editor, 49-lyrics-expanded` |
| C3 | desktop-detail | `ui-review/30-home-playing, 31-explore-catalog, 32-home-layout-1, 33-library-albums, 34-library-artists, 35-library-playlists, 36-library-downloads, 37-library-selection` |
| C4 | desktop-queue-settings | `ui-review/38-queue, 39-queue-mobile, 40-settings-account, 41-settings-language, 42-settings-appearance, 43-settings-appearance-static, 44-settings-audio, 45-settings-lyrics` |
| C5 | desktop-settings-crops | `ui-review/46-settings-library, 47-settings-data, 48-settings-about` + `_crop_ls_player, _crop_ls_player2, _crop_ls_top, _crop_tab_bottom, _crop_tab_dots, _crop_tab_tabs` |
| C6 | mobile-pages | `ui-review/19-mobile-home, 20-mobile-library, 21-mobile-settings, 27-mobile-lyrics, 50-mobile-explore, 51-mobile-liked, 52-mobile-search, 56-mobile-playlist, 59-mobile-library-albums` |
| C7 | mobile-settings-lyrics | `ui-review/53-mobile-settings-account, 54-mobile-settings-appearance, 55-mobile-settings-data, 57-mobile-lyrics-tools, 58-mobile-lyrics-editor` |
| C8 | tablet-landscape | `ui-review/25-tablet-home, 60-landscape-home, 61-landscape-library, 62-landscape-settings, 63-landscape-lyrics, 64-tablet-library, 65-tablet-settings, 66-tablet-lyrics, 67-tablet-wide-home, 68-tablet-wide-settings` |
| C9 | desktop-dialogs-1 | `ui-review/70-dialog-add, 71-dialog-auth, 72-dialog-bulk-add, 73-dialog-confirm-delete-playlist, 74-dialog-confirm-library-remove, 75-dialog-connections, 76-dialog-create, 77-dialog-home-layout` |
| C10 | desktop-dialogs-2 | `ui-review/78-dialog-lyric-style, 79-dialog-match, 80-dialog-music-import, 81-dialog-paste, 82-dialog-rename-playlist, 83-dialog-source, 84-dialog-track-actions` |
| C11 | mobile-dialogs | `ui-review/85-mobile-dialog-add, 86-mobile-dialog-track-actions, 87-mobile-dialog-create, 88-mobile-dialog-confirm-remove, 89-mobile-dialog-lyric-style, 90-mobile-dialog-home-layout, 91-mobile-dialog-source, 92-mobile-dialog-music-import, 93-mobile-dialog-rename-playlist` |
| C12 | android-insets-1 | `android-insets-home, -library, -search, -search-wide, -search-narrow, -search-landscape, -player, -player-narrow, -player-compact, -player-desktop, -playlist, -playlist-desktop` |
| C13 | android-insets-2 | `android-insets-settings, -tablet, -tablet-wide, -tablet-dialog, -tablet-settings, -landscape, -landscape-settings, -account-basic, -account-login, -account-premium, -appearance, -audio, -language, -dialog, -dialog-ime, -page-ime, -player-landscape, -desktop-compact` |
| C14 | narrow-desktop | `28-narrow-player, 29-narrow-home, 29-narrow-explore, 29-narrow-search, 29-narrow-library, 29-narrow-liked, 29-narrow-queue, 29-narrow-playlist, 29-narrow-settings, 30-narrow-menu, 30-narrow-dialog` — 480×1013 PC shell: drawer, clipped labels, overflow, dock crowding |

### Group D — Cross-cutting (9)

| ID | Name | Scope |
| --- | --- | --- |
| D1 | token-discipline | Hardcoded px/rgba/gradients in `ui/` bypassing tokens; unused `space-*`/`metric-*` tokens; literal drift across files |
| D2 | focus-keyboard | Every interactive control: focusable, Enter/Space, visible ring, FocusScope nesting, keyboard traps |
| D3 | i18n-coverage | Hardcoded user-visible strings in `ui/` + `web/`; catalog row completeness; plural forms; missing keys per locale |
| D4 | contrast-a11y | Token palette contrast (body ≥4.5:1, large/UI ≥3:1); touch target ≥44 px; hit bands; font scale behaviour |
| D5 | dead-code | Unreachable branches, unused states/properties/components, leftover dead code, duplication that should be shared |
| D6 | performance | Per-tick UI work, model rebuilds, hidden-surface work, image decode on UI thread, unbounded lists, missing clip/cache |
| D7 | state-persistence | Settings persistence/restoration, back-stack edge cases, dialog state, queue/like consistency, navigation interruption |
| D8 | coverage-gaps | Map UI-REWORK-SPEC §3/§5 contracts to existing tests; list untested contracts; review `examples/android_layout.rs` case coverage |
| D9 | consistency | Spacing/radii/type-scale violations, component API and naming consistency, duplicated layout logic |
| D10 | dynamic-color | Dynamic hue/cover palette reaches every page and both shells; no hardcoded page surfaces; accent contrast on Home/Library/Search/Settings/player |

## 4. Run protocol

1. Orchestrator reads `.agent/` notes and `docs/reviews/UI-REWORK-SPEC.md`, refreshes
   this file if the surface changed, then checks `git status --short`.
2. Launch all review agents as **background** subagents from the primary
   session, in batches of ~12–16. Code agents use `explore`; screenshot and
   cross-cutting agents use `general`.
   - `general`, `explore` and the other built-ins are **leaf** subagents: they
     cannot spawn more subagents. The swarm is intentionally flat — the primary
     session is the only coordinator. A recursive swarm adds cost and duplicate
     findings without extra coverage.
   - A custom agent can be granted `subagent` permission in `.opencode/agents/`.
     The supported hierarchical pattern is `swarm-lead`
     (`~/.config/opencode/agents/swarm-lead.md`): it may launch `explore` and
     the read-only `ui-reviewer` leaf, but it cannot launch itself or `general`,
     so recursion stops at depth two and a review cannot edit files. Nested
     launches also require `experimental.subagent_depth` >= 2 in
     `opencode.json`; this environment uses 3. Use the lead only when the user
     explicitly asks for nested agents; the default swarm stays flat.
3. Each prompt carries: the shared preamble (§5), the role row, and a
   scope-specific checklist.
4. Orchestrator collects reports as notifications arrive, deduplicates by
   file:line + problem, assigns a final severity, and writes
   `docs/UI-REVIEW-<date>.md` with: summary counts, P0/P1/P2 tables, verified
   strengths, and explicit "needs runtime" items.
5. New actionable findings are proposed to `.agent/tasks.md` as backlog rows;
   the review swarm never edits product code. The user decides what to implement.

### 4.1 Fix pass (separate from the review)

Fixes are not a 50-agent free-for-all. After the user authorises a set of
findings:

1. Group fixes by file, not by finding. Only one writer may touch a given Slint
   or Rust file at a time; parallel writers are what create conflicting edits.
2. The primary session applies small fixes directly, or launches up to one
   writer subagent per disjoint file group (for example PC shell, shared
   controls, desktop platform, views, controllers).
3. Each writer reads the review row and the source, makes the smallest change,
   and reports the exact files changed. It does not rerun the whole review and
   does not approve its own fix.
4. The primary rebuilds, regenerates the affected fixtures and inspects the PNGs
   before calling the fix done. A build that only compiles is not visual proof.
5. Keep the review report read-only; record applied fixes in the follow-up
   section or a new dated report.

## 5. Shared prompt preamble

```text
You are agent <ID> ("<name>") in a 50-agent read-only UI review swarm for Vey,
a Rust/Slint music player with synchronized lyrics. Project root:
C:\Users\superstilist\3D Objects\lemon-ay\vey

Read first: docs/reviews/UI-REWORK-SPEC.md (platform contracts §3, design-system
decisions §5, findings register §4), .agent/project.md §"Design and performance
contracts", .agent/issues.md (known gaps). Do not report a documented,
already-known gap as a new finding; do report if one is fixed, worse, or
misunderstood. The native Windows target is crates/vey-ui/src/pc/main.slint and
the Android target is crates/vey-ui/src/mobile/main.slint; ui/main.slint is the
web shell only. Widget test filenames in B7–B10 are relative to
tools/braccato-widget/tests/. Source is reorganised into ui/shared/ and ui/theme/;
src/core/diagnostics/design_tokens.rs replaces the old src/design_tokens.rs.
Narrow-window rows are the 28/29/30 fixtures at 480×1013.

Rules:
- READ-ONLY. Do not edit/create/delete files. Do not run builds or tests.
  Reading files and read-only search commands are fine.
- Ground every finding in file:line evidence you actually read. No speculation,
  no style opinions.
- Severity: P0 ship blocker, P1 high, P2 polish.
- Output exactly this markdown, no preamble, under 500 words:

## <ID> — <name>
**Scope:** <files/sections>
**Findings:**
| # | Severity | Location | Finding | Evidence | Suggested fix |
|---|---|---|---|---|---|
**Strengths:** 1-3 bullets.
**Unverified/needs runtime:** bullets.
```

Screenshot agents replace the Location column with the image filename and
describe the visible defect in Evidence.

## 6. Output contract

`docs/UI-REVIEW-<date>.md`:

- Header: date, commit/working-tree state, agent count, contracts read.
- Summary: findings per severity, per group, deduplicated.
- P0 table, P1 table, P2 table: ID | Sev | Location | Finding | Suggested fix
  | Source agents.
- Strengths verified by the swarm.
- Needs-runtime list (device, IME, live network, audio).
- Follow-up backlog proposals (not applied without user authorization).

## 7. Triggers

`ui swarm`, `50 agents`, `full ui review` → run this swarm, then report what
actually ran. See `.agent/ricardo.md`.
