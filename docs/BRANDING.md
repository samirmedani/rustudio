# What Rustudio looks like

<p align="center"><img src="../assets/brand/icon.svg" alt="The icon: a cream R made of the segments of a level meter, on a tile of rust" width="120"></p>

## The idea

Metals as they age. Iron turns to rust, copper to verdigris, then come brass and steel. The four colours of Rustudio are
those, and together they are also the scale of a level meter: steel when almost nothing plays, verdigris when all is well,
brass when it gets loud, rust near the limit.

| Metal | Colour | Used for |
| --- | --- | --- |
| Rust | `#E8603A` | Games, levels near the limit, the main action of a page (`#C94A26`) |
| Verdigris | `#3FA88F` | Chats, good levels, what works |
| Brass | `#DCA13C` | Music, loud levels, what needs a look |
| Steel | `#8F99A8` | Everything else, silence |

Around them, warm neutrals and nothing else: graphite in the dark theme (`#141312`, `#1B1A18`, text `#EFEBE4`), paper in the
light one (`#EEEBE5`, `#FAF8F4`, text `#1D1B19`).

## The mark

An R made of the segments of a level meter, five rows of them, as next to each fader of the mixer. While one waits, its level goes
up and down. It is drawn on a square of 64 (`crates/core/src/look.rs`), so that the window, the icon near the clock and
the message on screen all show the same one.

- [icon.svg](../assets/brand/icon.svg): the icon, from 64 pixels.
- [icon-small.svg](../assets/brand/icon-small.svg): the same for small sizes, whose segments keep to whole pixels.
- [mark.svg](../assets/brand/mark.svg): the mark alone, in one colour.
- [logo.svg](../assets/brand/logo.svg) and [logo-dark.svg](../assets/brand/logo-dark.svg): the mark and the name.

Leave a free space around the mark as wide as two of its rows are high. Do not tilt it, outline it or change its colours. The name is written
*Rustudio*, with a single capital.

## The letters

[Sofia Sans](https://github.com/lettersoup/Sofia-Sans), in four weights: it stays legible at 12 pixels, and its digits can all
have the same width, which matters when numbers move. Five sizes are enough: 12, 14, 16, 22 and 34.

## The window

It borrows from the desks one finds in studios, not from dashboards.

- One continuous panel cut by thin lines, instead of cards floating next to each other.
- Names are on coloured plates, like the tape sound engineers stick under their faders.
- A program is a line, and this line is its fader.
- One main action per page. Colour says something, or it is not there.
- What moves is sound. Everything else changes at once, or in less than a fifth of a second.

## Words

Short sentences, everyday words. A message says what happens, then what to do. Titles have one capital, at the start. No
exclamation, no jargon, no promise.

After a change of the drawings, `python scripts/brand.py icons` makes every file again.
