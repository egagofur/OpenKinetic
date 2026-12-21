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
   Captions (overlay and OBS) may also use `filter: blur()` and `clip-path`, limited to a word while it enters, is
   replaced or settles (at most 600 ms, never looping), to a plate's one-time reveal, and to kaca's plate outline
   (§7). Nothing flashes more than three times a second. Reduced motion drops every blur, clip and movement.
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

- Words sit on a dark rounded card (`--caption-card`: ink at 85 to 90 % in a soft top-to-bottom gradient, a white
  hairline edge `--caption-card-edge` and a soft shadow; radius 26, padding 24 by 20) that looks the same on any
  video and in both themes. The page itself stays transparent. Text is Geist 600.
- The card fades in with the first word and out after the last (opacity, 200 ms).
- Words arrive out of focus and sharpen (`ok-blur-in`, 220 ms). Unsettled words show at the engine's tentative
  opacity (0.7) and slightly soft (blur 0.03 em), and sharpen in 180 ms as they commit. The spoken word still gets
  `data-active` but no pill: the card is the template's one accent.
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

Every style is a template in `src/renderer/templates.ts`: layout (`scroll` card, `pages`, `rolling` stack), alignment, lines, words per page, weight, slant, tracking, case, highlight, plate, per-letter typing and chrome labels. The engine measures with the same template, so wraps match what is drawn. Looks live in `caption.css` under `.ok-card[data-style="<id>"]`; colours and timings are roles in `tokens.css`. Every template but the card gets 0.5 em above, 1.8 em below and 1.8 em each side of room for glows and plates (`POP_GLOW_ROOM_EM`, `SIDE_ROOM_EM` in `overlay/window.rs`); templates with a label above the plate (berita, terminal, AEL) move the stage down inside that room.

### Shared caption system

The templates read as one family through a few shared parts, following the same two layers as the panel:

- **Fonts.** Bundled in `src/assets/fonts` (SIL OFL, licence beside each file), latin only, `font-display: block`: Geist (variable 400 to 800), Geist Mono 500, Instrument Serif 400, Anton 400, Rubik 800, plus DM Mono (AEL) and Plus Jakarta Sans (kaca). A template's font is its preset's `font_family`; CaptionStage loads it and measures again once it is in. Weight, slant and tracking stay in `templates.ts` because the engine measures with a canvas.
- **Colour roles.** `--cap-text`, `--cap-plate` (ink at 85 to 92 %), `--cap-plate-edge` (white hairline at 8 %), `--cap-shadow-1/2` and `--cap-legible` (a sharp 1 px shadow plus a wide soft one, instead of four-shadow outlines). One accent per template.
- **Motion for the three word events.** Add: one named entry (`ok-rise-soft`, `ok-blur-in`, `ok-blur-slow`, `ok-spring-in`, `ok-mask-up`, `ok-roll`). Replace: card, dokumenter, aurora and fokus blur the old text out upwards while the new text sharpens, on the engine's crossfade clock (`--ok-cf`); the others crossfade. Commit: templates with a draft look (card, kelas, dokumenter) show unsettled words dimmer (the preset's `tentative_opacity`) and settle as they commit. Easing `--ease-out-quint` cubic-bezier(0.22, 1, 0.36, 1) and `--ease-spring-soft`, which overshoots only to 1.06; pop keeps its own measured spring.
- **No frosted glass.** An OBS Browser Source cannot see the video behind it, so plates are solid (75 % and up) rather than `backdrop-filter`.

| Group | Template | Look | Motion |
|---|---|---|---|
| Dasar | pop | white words, newest on an orange pill with glow (unchanged) | spring bounce from below |
| Dasar | kaca | dark glass slab with a glossy rim behind centred lines; connecting words small and italic, words in capitals larger and yellow (`--kaca-*`) | each word sharpens from a blur in 3 frames; the slab springs like jelly to each new page size and a new word appears only once the slab has reached its width; the old page blurs out in 70 ms |
| Dasar | card | ink card with a hairline edge, Geist 600, left aligned | blur to sharp; drafts soft, sharpen on commit; scroll |
| Dasar | fokus | no plate, Geist 600 at 50 px; the newest word and the one before it sharp, older words at 50 % | slow blur to sharp (420 ms); older words dim in 350 ms |
| Formal | streaming ("bersih") | white Geist 600 on a 66 % ribbon behind each line, rounded only at the line ends | rise 0.12 em in 160 ms |
| Formal | berita | dark plate (92 %) with a hairline, red "LANGSUNG" tag above its left corner, left aligned | plate opens from the left once per page (clip-path, 300 ms); words rise from behind a line |
| Formal | kelas | light slide-like plate (94 %), ink Geist 500, pastel blue-to-teal mark under the newest word; drafts at 55 % | words rise; the mark grows from the left |
| Formal | dokumenter | Instrument Serif 400 upright at 52 px, ivory, two-layer shadow; drafts at 70 % | slow blur to sharp (600 ms) |
| Kreator | creator | Anton capitals at 84 px, 3 words a page, thin stroke and short hard shadow, newest lime and 1.06× | soft spring 0.7 → 1.06 → 1 through a brief blur |
| Kreator | kapsul | one line of at most 4 words in a white capsule, newest word on an ink pill inside | capsule springs in per page; the pill pops onto each new word |
| Kreator | karaoke | Geist 800 at 38 % white until committed | on commit a mint-to-warm-yellow fill sweeps left to right (clip-path, 320 ms) |
| Kreator | komik | cream bubble, ink line, hard offset shadow and a joined tail, Rubik 800 | bubble springs in tilted once per page; words drop in tilting ±3° in turn |
| Kreator | terminal | editor window (#0D1117) with three dots and a title, Geist Mono, light blue prompt, newest word soft green | letters type in (24 ms each); a thin bar caret blinks gently, about once a second |
| Ekspresif | neon ("aurora") | white Geist 700; only the newest word filled with a pink, amber and sky gradient and a soft glow | lights once: blur to sharp with one small dip (300 ms) |
| Ekspresif | tumpuk | 3 Anton words stacked; newest solid white, older ones smaller and outline only | newest rolls up like an odometer; the stack shrinks smoothly |
| Ekspresif | stabilo | lime marker with uneven edges behind the newest word; marked words keep a 28 % trace until the page changes | marker strokes in from the left (clip-path, 220 ms) |
| Live (AEL) | ael-run | ink panel with a hard orange block offset behind it, "LIVE · 01 / CAPTION" header and session timer, newest word orange with a block caret | words arrive through a short blur (AEL ease); the caret blinks eased |
| Live (AEL) | ael-receipt | off-white paper card with an ink border and a soft shadow under it, header over a dashed rule, newest in dark orange | words arrive through a short blur |
| Live (AEL) | ael-headline | no panel, large DM Mono with tight tracking, newest word orange, a "/ LIVE" mark above | slow blur to sharp |

The ids `neon` and `streaming` stay so saved settings and presets keep working; only their labels changed. `glitch` was removed (it overlapped creator and its shaking was the hardest on the eyes); a saved glitch falls back like any unknown style. The overlay picker lists 16 styles in four groups, the TokenPill limit; the AEL looks are offered for OBS only.

Reduced motion: every template only fades (120 ms; pop keeps 220 ms), with no blur, clip, sweep, roll or tilt; carets stay steady and letters appear whole. CaptionStage follows the setting when it changes while the overlay is open.

### Caption style "kaca" (liquid glass)

Picked in the panel ("tampilkan sebagai [kaca cair]"), preset `presets/kaca.json`. Rebuilt from a reference video the owner supplied, traced frame by frame at 30 fps.

| Property | Value |
|---|---|
| Text | Plus Jakarta Sans 700 (bundled, SIL OFL), tracking −0.02 em, `--kaca-text` (#F2F1F4); two centred lines, line height 1.6 |
| Roles | `wordRole` in `templates.ts`: Indonesian connecting words (`FILLER_WORDS`) 500 italic at 0.8×; a word the recognizer wrote in capitals ("AI", "UI") 1.12× in `--kaca-key` (#EDCB35). The engine measures each role with its own font (`roleFont`), and every role keeps the shared line box (`--ok-line`) |
| Plate | `JellyPlate` (`src/renderer/view/jelly.ts`): `--kaca-plate` (ink at 82 %), radius 0.75 em, 0.9 em by 0.45 em around the lines, a 0.065 em rim brightest along the top with a soft inner light. Every outline point springs from the old size to the new one (width: damping 0.52, 16 rad/s; height: damping 0.3, 15 rad/s), the left end first and the middle a little later; a wide bulge runs across and the edges breathe, all slowed 1.6× by eye. A new page wobbles fully and starts once the old page has blurred out; a word that only widens the page wobbles at a quarter and moves twice as fast (`WORD_PACE`) |
| Motion | `ok-kaca-in` (100 ms): about 30 % and very soft, then 85 %, then sharp. When a new page starts the old page blurs out where it stood in 70 ms (`pageExitMs`). The plate leads, the text follows: a new word stays hidden (`--ok-wait`) until the plate has come 90 % of the way to its new size (`arrivalS`), about 150 ms for a word that widens the page and about 370 ms for a new page (70 ms exit, then the plate). Never earlier than the word before it, and no wait with reduced motion |

Beyond the shared caption allowance in §1 rule 3, kaca alone uses a `clip-path` for the plate's outline and an SVG path redrawn on animation frames while the plate moves (it stops once the plate is at rest). In the reference the background behind the plate is blurred; an overlay window or an OBS Browser Source cannot see the video behind it, so the plate is a solid 82 % instead of frosted glass.

### OBS style (live stream)

OBS Browser Sources can look different from the overlay window. The panel's "Di OBS tampil sebagai" pill picks an AEL template (`ael-run` by default) or "sama seperti overlay". The choice travels as `obs_config` in `session_started`; the OBS page draws it, the overlay ignores it. The AEL templates follow ael.egagofur.studio: DM Mono (bundled in `src/assets/fonts`, SIL OFL), ink `--ael-ink-900`, off-white `--ael-ground-50`, one orange `--ael-orange-500` (`-600` on paper), square corners, numbered mono labels. They are only offered for OBS, so each picker stays within the TokenPill limit.

## 8. Not adopted from OpenShortcuts

- The 76 px side Rail and the TabBar: the panel is a single 440 px window with one screen.
- Haptics and spring navigation: desktop web has neither.

Credit: palette, type scale, radii and component names come from OpenShortcuts by egagofur.
