# Pick look: AI Dock (deck keys and the OpenDeck window)

## Fonts and colours
- Deck keys: Segoe UI (falls back to system-ui), bold 700 values, 600 body. Source: `plugins/com.guybnd.aideck.claude.sdPlugin/src/render_home.rs` and `src/pages/draw.rs`.
- Key ground `#0b0d10`, text `#eef0f4`, dim `#9aa3b3`.
- State colours (`render_home.rs`): done `#2fcf7f`, error/recording `#ff5a5a`, waiting/amber `WAIT` `#ffb02e`, working blue `#4c8dff`, violet `#a78bfa`, idle grey `#5d6677`.
- OpenDeck window: Obsidian + Instrument design system (PR 39), see `src/app.css`.

## Component styles
- A key: 144 px square drawn, ~64 px on the N3, radius 18, black. Value big and white, label small and dim on top, coloured 8 px outline for alerts.
- Strip: the 3 top keys read as one wide screen (talk, prompts): coloured label row on top, body text, coloured bar at the bottom.
- Round buttons (row 3) have no screen: never mock pictures on them, only words beside them.

## Screen tags
- "Deck · AI Dock page", "Deck · Media page", "Deck · PC stats page", "Deck · Windows page", "Deck · talk strip", "OpenDeck window".

## How to screenshot
- Live key images: `aideck-claude.exe pages <dir>` writes the page keys as SVG; open them in a grid page and use `E:\Git\tools\pick-page\shot.mjs`.
- No camera on the real deck.

## Words
- Deck, key, round button, big knob (left), right knob, page (AI Dock, PC stats, Media, Windows), page mode, strip, push-to-talk / Talk key, Send key.

## Where to link a pick page
- The AIDECK ticket on the Event Horizon board, and the project thread.
