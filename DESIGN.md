# OpenKinetic design system (`DESIGN.md`)

The control panel, the Chrome speech page and the caption template follow the design system of
[OpenShortcuts](https://github.com/egagofur/OpenShortcuts) (Apple Shortcuts style tactile minimalism),
translated from Jetpack Compose to CSS. It uses the Loth pattern: two-layer tokens, component contracts
(`*.meta.json`), and a validator (`pnpm validate:ui`).

## 1. Rules

1. **Sentence first.** Settings read as one sentence inside a card, with each choice as a blue `TokenPill`:
   "Dengarkan [Mikrofon] lewat [Default sistem], lalu kenali dengan [Whisper.cpp]." No form rows of labels and dropdowns.
2. **Tokens only.** Every color, font, radius and size comes from `src/styles/tokens.css`. Features read Layer 2 roles.
3. **Motion is felt, not seen.** Only `transform` and `opacity` move. Press scales are 0.97 (buttons) and 0.95 (pills).
   Hover sits inside `@media (hover: hover) and (pointer: fine)`. Every animation has a `prefers-reduced-motion` path.
4. **Cards never nest.** One card per sentence or status row.
5. **State is written out.** Color and icons only repeat what the text says.

## 2. Layer 1: primitives

| Group | Tokens |
|---|---|
| Neutral light | `gray-50 #F1F1F5`, `white-99 #FDFDFE`, `gray-200 #E4E4EA`, `ink-950 #0C0C10`, `ink-600 #66666D`, `ink-400 #9C9CA3` |
| Neutral dark | `black-950 #0A0A0C`, `gray-900 #1C1C1F`, `gray-850 #26262A`, `gray-800 #2E2E33`, `white-95 #F3F3F6`, `gray-400 #9E9EA6`, `gray-600 #6E6E76` |
| Accent and status | `blue-600 #0062E0`, `blue-50 #E6EFFD`, `blue-400 #5AA2FF`, `blue-950 #14284A`, `green-600/400`, `red-600/400`, `orange-700/300` with washes |
| Alpha | `black-8`, `white-10`, `black-32`, `black-55`, `black-15`, `gray-900-94` (caption card) |
| Category hues | blue, green, indigo, orange, red, gray, teal, pink, purple (IconTile) |

## 3. Layer 2: semantic roles

| Role | Light | Dark | Use |
|---|---|---|---|
| `--surface-primary` | gray-50 | black-950 | Page background |
| `--surface-card` | white-99 | gray-900 | Cards |
| `--surface-secondary` | gray-200 | gray-800 | Quiet button, meter track, neutral pill |
| `--content-primary/secondary/tertiary` | ink-950 / ink-600 / ink-400 | white-95 / gray-400 / gray-600 | Text |
| `--action-primary` / `--action-wash` | blue-600 / blue-50 | blue-400 / blue-950 | Primary button, TokenPill |
| `--status-positive/danger/warning` | green-600 / red-600 / orange-700 | green-400 / red-400 / orange-300 | Status |
| `--tint-*` | category hues | same | IconTile fill, white glyph |
| `--caption-*` | dark card, white-95 text, blue-400 on blue-950 highlight | same | Overlay and OBS |

Type scale (system font): large 30/34 bold −0.02em, title 22/26 semibold, action 17/24, body 16/23,
label 15/20 medium, small 13/18. Radii: card 26, token 9, button 25. Gutter 20. Button height 50.

Motion: `--ease-out cubic-bezier(0.23, 1, 0.32, 1)`, `--ease-drawer cubic-bezier(0.32, 0.72, 0, 1)`.
Press 150 ms. Content entrance: opacity 0 and `translateY(8px)` to rest, 200 ms, 40 ms stagger, once per mount.
Reduced motion keeps the fade and drops the movement.

## 4. Components

| Component | File | Contract |
|---|---|---|
| Card | `src/components/ui/card.tsx` | `card.meta.json` |
| TokenPill | `src/components/ui/token-pill.tsx` | `token-pill.meta.json`. A transparent native `<select>` covers the pill, so the OS menu and keyboard work unchanged. |
| IconTile | `src/components/ui/icon-tile.tsx` | `icon-tile.meta.json` |
| Button (primary, quiet) | `src/components/ui/button.tsx` | `button.meta.json`, at most one primary per view |
| StatusPill | `src/components/ui/status-pill.tsx` | `status-pill.meta.json` |
| LevelMeter | `src/components/ui/level-meter.tsx` | `level-meter.meta.json` |
| CaptionView | `src/renderer/view/CaptionView.tsx` | `CaptionView.meta.json` |

## 5. Caption template (overlay and OBS)

- Words sit on a dark rounded card (`--caption-card`, radius 26, padding 24 by 20) that looks the same on any
  video and in both themes. The page itself stays transparent.
- The card fades in with the first word and out after the last (opacity, 200 ms).
- The word being spoken (the last entering or tentative word) gets a pill like a TokenPill:
  blue-400 text on blue-950. Other unsettled words show at the engine's tentative opacity (0.7).
- Two lines (`max_height_px` 120 at 48 px, line height 1.25). Older lines scroll away.
- The engine measures with `CAPTION_FONT_WEIGHT` (`src/renderer/engine/font.ts`) and the view draws with it,
  so word wrap matches what is shown. No letter spacing on caption words, because the canvas measure ignores it.
- Word timing (150 / 100 / 300 ms) comes from Requirement 10 and is exempt from the frequency gate (D16).

## 6. Caption style "pop" (orange highlight)

Picked in the panel ("tampilkan sebagai [sorotan oranye]"), preset `presets/pop.json`. Measured from the
reference video `ref/WhatsApp Video 2026-12-09 at 13.43.47.mp4` (filmed screen, colors corrected for the
camera's white point):

| Property | Value |
|---|---|
| Text | white, system font 700, 58 px, line pitch 1.78, word gap 0.86 em, no card |
| Lines | at most two, each centred; the word that would open a third line starts a new page and the old page leaves at once |
| Highlight | the newest word: pill `--pop-pill` (#FF9E32), text `--pop-pill-text` (#540A00, dark maroon), radius 0.22 em, padding 0.34 em; glow `--pop-glow` (#FF7012 at 96 %) as `box-shadow: 0 0.35em 1.05em 0.04em`, fitted to the glow in `ref/ref animasi.mp4` |
| Motion | measured from `ref/ref animasi.mp4`: the new word and its pill jump in as one unit with a squash-and-stretch bounce (from translateY 1.2 em, scale 1.25 × 0.55, opacity 0.7; spring `--ease-pop-spring` overshoots to 1.23, i.e. 0.25 em high and 1.1 tall, at about 85 ms; at rest by 200 ms); the old pill disappears instantly; lines re-centre with a 200 ms spring |
| End | the whole page fades (300 ms) 6 s after its last word was committed |

A faint dark text shadow is added for legibility on bright video; it is invisible on a dark background.

## 7. Caption templates

Every style is a template in `src/renderer/templates.ts`: layout (`scroll` card, `pages`, `rolling` stack), alignment, lines, words per page, weight, slant, tracking, case, highlight, plate and per-letter typing. The engine measures with the same template, so wraps match what is drawn. Looks live in `caption.css` under `.ok-card[data-style="<id>"]`; colours and timings are `--<id>-*` roles in `tokens.css`. Every template but the card gets 0.5 em above, 1.8 em below and 1.8 em each side of room for glows and plates (`POP_GLOW_ROOM_EM`, `SIDE_ROOM_EM` in `overlay/window.rs`).

| Group | Template | Look | Motion |
|---|---|---|---|
| Dasar | pop | white words, newest on an orange pill with glow | spring bounce from below |
| Dasar | kaca | dark glass slab with a glossy rim behind centred lines; connecting words small and italic, words in capitals larger and yellow (`--kaca-*`) | each word sharpens from a blur in 3 frames; the slab springs like jelly to each new page size; the old page blurs out in 70 ms |
| Dasar | card | dark card, spoken word washed blue | scroll, short fade |
| Formal | streaming | white, thin dark outline | short fade only |
| Formal | berita | lower-third light bar with red tab, left aligned | bar wipes in, words slide |
| Formal | kelas | dark translucent box, blue underline under the newest word | words rise, underline draws |
| Formal | dokumenter | warm serif italic, wide tracking | slow drift up |
| Gimmick | creator | huge black-stroked capitals, 3 words a page, newest yellow | bounce |
| Gimmick | karaoke | grey until committed, then green | crossfade to green |
| Gimmick | komik | white speech bubble with tail | bubble and words bounce, tilt |
| Gimmick | terminal | green mono on dark panel with prompt | letters type in, caret blinks |
| Wow | neon | pale text, pink neon glow | newest flickers on |
| Wow | tumpuk | 3 words stacked, newest white, older grey and smaller | newest drops in tipped back in 3D |
| Wow | glitch | heavy capitals | newest shakes, red and cyan copies split |
| Wow | stabilo | yellow marker behind the newest word | marker swipes in |
| Live (AEL) | ael-run | ink panel with a hard orange block offset behind it, "LIVE · 01 / CAPTION" header and session timer, newest word orange with a block caret | words rise in (AEL ease) |
| Live (AEL) | ael-receipt | off-white paper card with an ink border, header over a dashed rule, ink words, newest in dark orange | words rise in |
| Live (AEL) | ael-headline | no panel, large DM Mono with tight tracking, newest word orange, a "/ LIVE" mark above | words rise slowly |

Reduced motion: every template fades only; the caret stays steady and letters appear whole.

### Caption style "kaca" (liquid glass)

Picked in the panel ("tampilkan sebagai [kaca cair]"), preset `presets/kaca.json`. Rebuilt from a reference video the owner supplied, traced frame by frame at 30 fps.

| Property | Value |
|---|---|
| Text | Plus Jakarta Sans 700 (bundled, SIL OFL), tracking −0.02 em, `--kaca-text` (#F2F1F4); two centred lines, line height 1.6 |
| Roles | `wordRole` in `templates.ts`: Indonesian connecting words (`FILLER_WORDS`) 500 italic at 0.8×; a word the recognizer wrote in capitals ("AI", "UI") 1.12× in `--kaca-key` (#EDCB35). The engine measures each role with its own font (`roleFont`), and every role keeps the shared line box (`--ok-line`) |
| Plate | `JellyPlate` (`src/renderer/view/jelly.ts`): `--kaca-plate` (ink at 82 %), radius 0.75 em, 0.9 em by 0.45 em around the lines, a 0.065 em rim brightest along the top with a soft inner light. Every outline point springs from the old size to the new one (width: damping 0.52, 16 rad/s; height: damping 0.3, 15 rad/s), the left end first and the middle a little later; a wide bulge runs across and the edges breathe, all slowed 1.6× by eye. A new page wobbles fully, a word that only widens the page at a quarter |
| Motion | `ok-kaca-in` (100 ms): about 30 % and very soft, then 85 %, then sharp. When a new page starts the old page blurs out where it stood in 70 ms (`pageExitMs`) |

Kaca needs three things rule 3 of §1 does not cover yet, all limited to this template: `filter: blur()` on a word while it enters or leaves, a `clip-path` for the plate's outline, and an SVG path redrawn on animation frames while the plate moves (it stops once the plate is at rest). In the reference the background behind the plate is blurred; an overlay window or an OBS Browser Source cannot see the video behind it, so the plate is a solid 82 % instead of frosted glass.

### OBS style (live stream)

OBS Browser Sources can look different from the overlay window. The panel's "Di OBS tampil sebagai" pill picks an AEL template (`ael-run` by default) or "sama seperti overlay". The choice travels as `obs_config` in `session_started`; the OBS page draws it, the overlay ignores it. The AEL templates follow ael.egagofur.studio: DM Mono (bundled in `src/assets/fonts`, SIL OFL), ink `--ael-ink-900`, off-white `--ael-ground-50`, one orange `--ael-orange-500` (`-600` on paper), square corners, numbered mono labels. They are only offered for OBS, so each picker stays within the TokenPill limit.

## 8. Not adopted from OpenShortcuts

- The 76 px side Rail and the TabBar: the panel is a single 440 px window with one screen.
- Haptics and spring navigation: desktop web has neither.

Credit: palette, type scale, radii and component names come from OpenShortcuts by egagofur.
