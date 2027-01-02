# ui

What a screen is made of, and everything that can be known about it without a window: where things lie, what a tap
means, what it looks like, and which pixels that gives. The base for the test screen and the controls, not the final framework.

```rust
let mut ui = Ui::new();
let tree = column(vec![text("Mum"), button("Answer", Action::Answer).fill(Tone::Accept)]);
let mut frame = ui.show(&Screen::A30, tree);          // layout
let action = ui.input(&mut frame, Input::Down { x, y }); // Some(action) after a tap. Change the state, then show again
let picture = ui.draw(&frame);                        // pixels, and picture.png()
frame.tree(true);                                     // meaning and style, as sim-api wants it
frame.violations();                                   // rules that this screen breaks
ui.tap(&mut frame, &Target::Label("Answer".into()));   // for `sim tap "Answer"`
```

## Handles
- **Tree:** row, column, stack (layers), list (scrolls up and down), text, button, field, spacer. Built anew from the state each time.
- **Layout** in whole pixels for any size and scale. Lengths are for 100 %. The A30 has 150 %, 1080x2400 has 300 %.
- **Themes:** colours by what they are for, such as `accept` and `danger`. Light and dark.
- **Input:** finger, wheel, text, keys. At most one action of the owner comes out of each.
- **Tap by label,** if needed with a role: scrolls there first, also out from under something that floats over the list. Or says why not, and changes nothing: nothing
  or several with this label, only text, disabled, covered, off the screen.
- **Finding** an element to look at, by label and if needed by role.
- **Description** of the tree in the types of [sim-api](../sim-api/README.md).
- **Rules** for every screen, see below.
- **Drawing:** a list of things to draw, pixels, and PNG as bytes.

## Does not handle
- Showing the pixels, and the mouse and keys of the laptop: `window`.
- Sockets, files, and the commands of `sim-api`: the shells of `test-screen` and `controls`.
- Comparing an element with what is expected, such as `height >= 48`: [scenario](../scenario/README.md).
- Not yet: moving the cursor in a field (it is always at the end), fields with several lines, lists that go on rolling, long presses,
  two fingers, animation, pictures, sliders. A switch is a button with a role and a value.
- Letters that the font doesn't have, such as emoji. They are drawn as a box.

## Good to know
- **Nothing can lie outside its parent**, except in a list. What has no room gets smaller, down to nothing, and breaks the rule `Room`.
  The first child gets its room first, so give `Size::Fill` to what may shrink.
- **A list that has more than can be seen has a bar** at its right edge, 3 wide. It only shows where one is: it is drawn on top, takes no taps, and isn't
  in the described tree.
- **Identity:** focus, scrolling and a finger that is down belong to an element, not to a place. A button and a field are known by their
  label, everything else by its place among its siblings. Use `key` for what comes and goes. What isn't in the tree is forgotten.
- **Covering:** what has a fill, and what can be tapped, stops a tap. Text alone lets it through.
- **Keys only get to where a finger would.** What is covered takes no text, Enter or Backspace, and isn't `focused` in the described tree. But it
  keeps the focus, and has it back when what lies on top is gone. Escape and a tap next to everything don't change that, while Tab
  and a tap on another field do. What is only scrolled away still takes keys.
- **Label twice:** `find` and `tap` first take those that a finger can get at, maybe after scrolling. Text inside a button means the button.
  If several are left, both say so. For a tap only what can be tapped counts, even if it is covered and text with the same label isn't. So a screen that
  reports taps asks `would_tap` what a finger will tap, and `find_to_tap` whether the label is enough. With a role, `find` can also mean the text inside a button.
- **Tapping text that is no button** is an error by label. By position it isn't: the answer has the label `None`, and callers
  should look at it.
- **Text is at most 2000 pixels high.** Larger sizes are taken as that.
- **Opacity** counts for each element on its own, not for a group as one picture.
- **Pressed** is shown by opacity, so its colour keeps its name.
- **Lengths in a described tree are pixels of the screen**, but those that a scenario names are for 100 %. So 48 means 72 pixels on the A30,
  rounded as in layout.

## Rules
Checking them took 20 s for a list of 500 contacts, which is 3000 elements, in the debug build that `sim` uses. Now it takes 43 ms, as
`Frame::within` looks only at what lies at a place. Whoever needs to know what is there should ask that, and not go through all elements.

| Rule | Holds when |
|---|---|
| `Contrast` | Text has 4.5 to 1 against what is behind it, from size 24 on 3 to 1. As in WCAG 2. Five points of the text are tried, without those that have something on top. In a list, also where it is after scrolling there |
| `Finger` | What can be tapped is at least 48x48, for a scale of 100 % |
| `CutOff` | No text is cut off. `shorten` allows "…" after a number of lines. A value may be longer than its field |
| `Outside` | Everything is on the screen, or can be scrolled there. Layout sees to that, and fuzzing checks it |
| `Room` | Everything got the size it asked for |
| `Depth` | Not more than 50 elements inside each other. Deeper ones are left out |

## Why not AccessKit and kittest themselves?
Looked at: accesskit 0.24, kittest 0.1 to 0.5.

- **AccessKit's roles are used**, by way of `sim_api::Role`. Each has its counterpart, so passing the tree on to a screen reader later is a
  plain table:

  | Here | AccessKit |
  |---|---|
  | `Group` | `GenericContainer` |
  | `TextField` | `TextInput` |
  | All others | The same name |

  One thing differs: AccessKit keeps the words of a `Label` in `value`, and we in `label`.
- **Its format isn't**, as `sim-api` already has one that also holds the style. Two trees of the same screen could disagree.
- **kittest isn't:** it panics when nothing or too much is found, where `sim` needs an answer that says why. It knows
  nothing of covered, scrolled away or cut off. It needs std, and its newest version needs Rust 1.95.
- Its idea is used: find by label, tap, look again.

## Drawing
- **Everything here is `no_std`**, drawing and text too. tiny-skia and cosmic-text take their mathematics from `libm` then, so it doesn't
  depend on the system's C library.
- The crate `png` needs std, so writing PNG is done here, with `miniz_oxide`. Tests read it back with `png`.
- **The font** is Inter, in `font/`, under the SIL Open Font License 1.1, whose text lies next to it. It is the unchanged file from
  [Google Fonts](https://github.com/google/fonts/tree/main/ofl/inter), with all weights in one file. System fonts are never used.
- **Same input, same pixels**, in debug and release builds on x86-64. ARM uses other instructions in tiny-skia, and hasn't been compared.

| Full screen | 540x1132 debug | release | 1080x2400 debug | release |
|---|---|---|---|---|
| Tree to layout | 0.1 | 0.1 | 0.2 | 0.1 |
| Picture | 3.6 | 2.3 | 17 | 12 |
| PNG | 26 | 12 | 113 | 44 |

In milliseconds, on the laptop, for a screen full of texts. The first picture takes a few more, as the letters
aren't known yet. Measure with `cargo run -p ui --example speed`. In debug builds this crate and those that draw are optimised all the same, see the end of `Cargo.toml` of the workspace. Without that a picture takes 30 and 194 ms.

### Licences
Of everything `ui` needs, with what comes along. Where there is a choice, MIT is one of them, except as named here:

| Licence | Crates |
|---|---|
| MIT, or a choice with it | All others |
| Apache-2.0 | `unicode-linebreak`. `self_cell` too, or else GPL-2.0 |
| BSD-3-Clause | `tiny-skia`, `tiny-skia-path` |
| BSD-2-Clause | `arrayref` |
| Zlib | `slotmap`. For tests only, `zlib-rs` |
| Unicode-3.0 | `yoke`, `zerofrom` and their `-derive`. `unicode-ident` too, besides MIT, only while building |

All of them can go into a program under GPL-3.0. They want their text to be passed on with it. This is a task for whoever makes an image.

## Tests
`cargo test -p ui`, about 6 seconds. `maphos/check fuzz ui` fuzzes for long.

- `tests/screen.rs`: layout, tapping, typing, rules.
- `tests/pictures.rs`: two stored pictures. When one has changed, the test says where the new one is. To store new ones, run this and
  look at them before the commit:
  `RENEW_PICTURES=1 cargo test -p ui --test pictures`
- `tests/fuzzing.rs`: 3000 random trees, screens and inputs. More with `RUNS=40000`. The quick search must find the same as the simple one. From the described tree alone, the target works out
  pixels and looks for them in the picture, and works out what a tap or a key may reach. So the two can't disagree.
