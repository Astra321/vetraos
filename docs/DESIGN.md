# How VetraOS looks and speaks

Every program of VetraOS uses the same colours, sizes, controls and words. The values are in
[`theme.rs`](../crates/vibe-shell/src/theme.rs), the ready-made pieces in
[`ui.rs`](../crates/vibe-shell/src/ui.rs). A screen that needs something new gets it there, not in its own file.

## Colours

| Role | Value | For |
|---|---|---|
| Canvas | `#0A0A0C` | The back of a window |
| Sidebar | `#0F0F12` | Rails and side columns |
| Surface | `#16161A` | Cards and groups |
| Raised | `#212127` | Menus and tooltips |
| Line | white, 8% | Between rows and around cards |
| Text | `#F4F4F7` | Names and values |
| Second text | `#B8BAC5` | Explanations that matter |
| Quiet text | `#8F929F` | Hints, dates, sizes |
| Accent | `#5CC2FA` | Selected, switched on, focused, a link. Nothing else |
| Good, careful, danger | `#3DD994`, `#F5BD47`, `#FF7378` | Always with an icon or a word |

- Text reads at 4.5:1 or better on every surface. A test in `theme.rs` checks it.
- The white button is the one thing to do on a page. There is at most one.
- The same colours are in the files for other programs: `labwc/themerc-override`, `mako/config`, `alacritty.toml`,
  `gtk-3.0/gtk.css`, `gtk-4.0/gtk.css` and `koda-lock`. Change them together.

### Jarvis

Jarvis is the one exception to the single accent. Its hologram (`jarvis_orb.rs`), its state and the readings around it are
amber, `#FFB547`. The colour never changes: what Jarvis is doing shows in the movement and always also in a word.

| State | Movement |
|---|---|
| Ready | Turns slowly |
| Listening, speaking | Rings, sphere and heart follow the voice |
| Thinking | Turns fast |
| Working | Pieces leave the sphere and return |

It is an original drawing in the manner of film holograms. No film footage, logo or voice may be added.
The buttons, the text and the settings of Jarvis follow the same rules as everything else.

## Type

Inter in four sizes: 22 for the name of a page, 16 for a title, 13 for text, 12 for hints. Nothing is smaller.
JetBrains Mono is for code and addresses only.

## Pieces

| Need | Use |
|---|---|
| A setting: name, short explanation, one control | `ui::setting`, several together in `ui::titled` |
| On or off | `ui::switch` |
| Two to four values | `ui::segmented` |
| More values | `ui::select` |
| Places in a program | `ui::nav` in a column on the left |
| An action on a file, a row or a window | `ui::icon_button`. It always has a name, shown as a tooltip |
| The main action | `ui::primary` |
| Another action | `ui::secondary`, or `ui::ghost` where it is less important |
| Something that is lost afterwards | `ui::danger`. It asks for a second press or for a typed word |
| Nothing there yet | `ui::empty`: what belongs here and how to get it |
| A name of any length | `ui::one_line`. It ends in "…" when there is no room |
| A field with a long value | `ui::framed(ui::field(..))` |

Icons come from Lucide, as the font `assets/vetra-icons.ttf`. To add one, put its name into
`scripts/build-icon-font.py`, run it, and use the new name from `glyphs.rs`. No emoji: many systems draw an empty box.

## Words

- Say what it does for the person, not how it is built: "Voice on this computer", not "faster-whisper STT".
- Sentence case. No capitals for emphasis, no arrows, no "&".
- A button names what happens: "Empty the trash", not "OK".
- An error says what happened and what to do next.
- One name for one thing. Hub, Files, AI Studio, Jarvis, Control center, Task manager, Windows programs.

## Behaviour

- Reading files, starting programs and network work never run on the drawing thread: `spawn_bg`.
- A page keeps its shape while it loads.
- What can be done with the mouse in Files, the start menu and the lists also works with the keyboard.
- A window has an application id (`ui::window_named`). The dock and the window rules use it, because titles change.

## Limits today

- Iced 0.13 does not tell a button that the keyboard has reached it, so buttons show no focus ring. Fields do.
- Iced 0.13 has no screen reader support.
- There is no light theme.
