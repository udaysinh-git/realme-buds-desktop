# Unlinked UI plan

The first window was a dark copy of the realme Link popup: blue accent, three stacked cards, a
drawn cartoon case. It worked, and it could have been the settings screen of any earbuds app. This
plan replaced the look and trimmed the structure; the current window follows it.

## Direction

```
Product:   a tray window on Windows for one pair of realme Buds Air7.
Character: desk object, satin metal, quiet.
World:     the charging case itself: brushed metal shell, matte black interior, one green LED.
           Warm charcoal surfaces, LED green as the only accent, amber for low battery.
Moment:    noise control is one rail that shows how much of the outside gets in. A sound wave
           runs across the card and flattens as you move from Transparency to Deep.
Signature: the case's LED pill. Anything that is on, selected or connected carries that small
           green pill. Nothing else is green.
Concept:   the window is the case with its lid open. The picture at the top shows where the buds
           really are right now, and every reading sits under the object it belongs to.
```

The concept rules out a blue accent, filled accent buttons, card titles in bold, and any artwork
that doesn't change with the buds' real state.

## Hard constraints

- Dark only. No pure white anywhere, and no pixel brighter than about `#d6d1c8`. The product
  photos for the gold and purple buds are bright, so every photo is drawn under a dimming layer
  (start at 78% opacity over the page colour and check the result in a screenshot).
- No emoji. Icons are bundled Fluent UI SVGs, one size (16px), one colour role, each with a
  tooltip.
- No gradients as decoration, no glows, no drop shadows on cards, no pulsing.
- The window stays a fixed 440 wide. The home page must fit in 760 high without scrolling in
  every state. Sub pages may scroll.
- If the photos are missing the app must still run, falling back to simple drawn shapes.
- Never send anything to real buds while building the window. Work through `--preview`, which
  draws every state from fake data.

## Tokens

| Role | Value |
| --- | --- |
| Page | `#141312` |
| Surface (cards) | `#1b1a18` |
| Raised (controls, hover) | `#252321` |
| Hairline | `#2e2c29` |
| Text | `#cdc8bf` |
| Text dim | `#928c83` |
| Text faint | `#655f58` |
| LED (accent) | `#62b86a` |
| LED dim (track under an on state) | `#27402b` |
| Amber (20% or lower, warnings) | `#c8965a` |

Spacing on a 4px scale: 4, 8, 12, 16, 24, 32. Card radius 14, controls 8, pills full. One depth
cue per surface: cards are a flat fill one step above the page, no border.

Type: `Segoe UI Variable Text` for everything, `Segoe UI Variable Display` for the battery
figures only. Weights 400 and 600 at most; 600 is used for the battery figures and nothing else.
Sizes: 9pt meta, 10pt body, 20pt battery figures. Figures use tabular numerals. Section names are
9pt dim text in sentence case, never bold.

## Home page

Top to bottom, in one column, with no card titles.

### 1. Header (32px)

Left: the LED pill (green when connected, faint when not) and the device name in body text. Right:
icon buttons for Refresh and the overflow menu. The overflow menu holds "Buds colour" (Green,
Grey, Gold, Purple; saved in a settings file, default Gold) and "Find buds".

### 2. The case (about 250px)

The hero is built from the real product photos in `assets/air7/` (`img_<id>_device`, `_box`,
`_left`, `_right`, `_disconnect`; ids 3 green, 6 grey, 8 gold, 10 purple). It shows the true
state:

- Both buds in the case: the `device` photo (lid open, buds docked), centred.
- One or both buds out of the case: the closed `box` photo in the centre at a smaller size, the
  left bud photo on its left and the right bud on its right. A bud still in the case is not drawn
  beside it.
- A bud that is out of the case but not in an ear is drawn at 45% opacity.
- Disconnected: the `disconnect` photo, dimmed, with one line under it: "Not connected. Connect
  the buds to this PC over Bluetooth."

Under the photo, three columns aligned to L, case and R. Each column is the battery figure in
20pt tabular numerals with a small `%`, and under it a 9pt dim caption: "Left, in ear", "Case,
charging", "Right, in case". A figure at 20% or lower turns amber. A charging item shows the bolt
glyph before its caption. An unknown value shows a faint dash. When the case reports no battery, its
column is left out and the other two re-centre.

No battery icons, no letter chips. The number is the reading.

### 3. Noise control (the moment)

One card. Inside it:

- A wave strip, 56px high, across the full card width. It is a single painted line (1.5px, dim
  text colour) made of a few summed sines so it looks like sound and not like a logo. Its
  amplitude is the amount of outside sound: full in Transparency, about 60% for Off, then 35%,
  20%, 8% for Light, Medium, Deep. In Smart the amplitude varies along the strip (louder in one
  half, flattened in the other) to show that it adapts. The wave is still. When the mode changes
  it eases to the new amplitude over 220ms with an ease-out curve, then stops.
- Under the strip, one rail with six stops in this order: Transparency, Off, Light, Medium, Deep,
  Smart. Each stop is a label in 9pt. The selected stop has body-colour text and the LED pill
  under it; the rest are dim. Clicking or dragging along the rail selects a stop. Arrow keys move
  it when focused.
- On the wire every stop is one `0x0404` set: Transparency `02`, Off `01`, and the four strengths
  `04`, `10`, `08`, `20`. One call per stop: a strength code turns noise cancelling on at that strength.
- If neither bud is in an ear the rail is disabled and a 9pt line says "Put a bud in to change
  noise control." (The buds refuse the change otherwise.)

This replaces the three round mode buttons, the four chips and the help icon.

### 4. Sound

One card, no title.

- EQ as a single row of text options: Original, Deep Bass, Serenade, Clear Bass, plus any custom
  EQ names from the state. Same treatment as the rail stops: selected one in body colour with the
  LED pill under it. If the names overflow the width, the row scrolls sideways by drag or wheel;
  no scrollbar. Clicking calls `set_eq`. This replaces the EQ sub page.
- A row "Dynamic audio" with a switch. When it is on, the EQ row is replaced by three band
  sliders (Low, Mid, High, -5 to 5) since the buds treat them as alternatives.
- Band slider: a thin 2px track with eleven tick marks, a 14px round knob in the text colour, the
  value as a tabular figure at the right end (`+2`, `0`, `-3`). The filled part of the track is
  LED dim, never a fat blue bar.

### 5. Toggles

A grid of icon tiles, three per row, two rows: Game mode, HD sound, Volume enhancer, Dual
connection, Auto play/pause, Auto-answer. Each tile is 56px high: a 16px Fluent icon, a one or
two word caption in 9pt under it, and the LED pill at the top right corner when on. Off tiles sit
on the raised colour with dim icon and text; on tiles keep the same fill and get body-colour icon
and text plus the pill. The whole tile is the hit target. The long explanations that are captions
today move into tooltips.

Volume enhancer keeps its hearing warning before turning on. A tile whose value the buds didn't
report is disabled at 40% opacity.

This replaces the "Other" card, the "More" page and three hint paragraphs.

### 6. Footer (40px)

Two icon buttons with tooltips, left aligned: Button settings and Devices. Right aligned in faint
9pt: `firmware 1.1.0.66`.

## Button settings page

Header with a back icon and the title. Then the left and right bud photos side by side, each about
120px high, each heading a column. Under each bud, three rows: Double tap, Triple tap, Press and
hold. A row is the gesture name in dim 9pt with the current action under it in body text. Clicking
a row opens a menu at the row with the allowed actions for that gesture, the current one
checked. Choosing calls `set_touch`. The separate choice page goes away.

## Devices page

Back icon and title. A "Dual-device connection" row with a switch. Then the remembered devices as
plain rows: a PC or phone icon, the name ("this PC" appended for our own), and the LED pill at the
right when connected. No "Paired" label for the rest; absence of the pill says it.

## Controls

- Switch: 36x20, track in the raised colour, knob in dim text colour at the left when off; knob in
  LED green at the right with the track in LED dim when on. 120ms ease-out slide.
- Icon button: 28x28 hit area, glyph in dim text, raised fill on hover, body-colour glyph when
  pressed. Keyboard focus shows a 1px hairline ring in the text-dim colour.
- Rows have a hover fill (raised) only when the whole row is clickable.
- Disabled is 40% opacity everywhere, with no other change.
- Tooltips: raised fill, hairline border, body text.

## Copy

Sentence case, no exclamation marks, no "please". Captions state the fact ("Left, in ear"), errors
say what to do next. Tooltip text for the toggles keeps the meaning of the current hint lines in
one sentence each. The window title and the tray tooltip say "Unlinked".

## Motion

Three animations and no more: the wave easing to a new amplitude (220ms), the switch knob slide
(120ms), the LED pill moving between stops on the rail and the EQ row (160ms). All ease-out, none
loop, none bounce.

## Build and check

- `--preview` renders these states to PNG: connected with both in ear,
  connected with both in case and case charging, one bud out of ear with 18% battery, Dynamic
  audio on, disconnected, the button settings page, the devices page, and each of the four
  colours.
- Look at every PNG. Check for clipped text, overlap, anything brighter than the limit, uneven
  gaps, and that the home page needs no scrolling.
- The tray menu lists the noise control stops in the same order as the rail.
