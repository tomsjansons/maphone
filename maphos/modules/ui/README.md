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
- **Tap by label:** scrolls there first. Or says why not: nothing or several with this label, disabled, covered, off the screen.
- **Description** of the tree in the types of [sim-api](../sim-api/README.md), and **comparing** an element with what is expected.
- **Rules** for every screen, see below.
- **Drawing:** a list of things to draw, pixels, and PNG as bytes.

## Does not handle
- Showing the pixels, and the mouse and keys of the laptop: `window`.
- Sockets, files, and the commands of `sim-api`: the shells of `test-screen` and `controls`.
- Words such as `height >= 48`: `scenario`. It makes an `Expect` of them and calls `compare`.
- Not yet: moving the cursor in a field (it is always at the end), fields with several lines, lists that go on rolling, long presses,
  two fingers, animation, pictures, sliders. A switch is a button with a role and a value.
- Letters that the font doesn't have, such as emoji. They are drawn as a box.

## Good to know
- **Nothing can lie outside its parent**, except in a list. What has no room gets smaller, down to nothing, and breaks the rule `Room`.
  The first child gets its room first, so give `Size::Fill` to what may shrink.
- **Identity:** focus, scrolling and a finger that is down belong to an element, not to a place. A button and a field are known by their
  label, everything else by its place among its siblings. Use `key` for what comes and goes. What isn't in the tree is forgotten.
- **Covering:** what has a fill, and what can be tapped, stops a tap. Text alone lets it through.
- **Label twice:** if only one of them can be tapped, that one is meant. Text inside a button means the button.
- **Tapping text that is no button** is no error. The answer has the label `None`, and callers should look at it.
- **Opacity** counts for each element on its own, not for a group as one picture.
- **Pressed** is shown by opacity, so its colour keeps its name.
- `Part::Whole` is what `expect "Answer" color = theme.accept` means: the fill, or the text if there is none. In a `Style`, `color` is
  only the text.
- **Lengths in a described tree are pixels of the screen**, also in `compare`. So 48 on the A30 is 72 there.

## Rules
| Rule | Holds when |
|---|---|
| `Contrast` | Text has 4.5 to 1 against what is behind it, from size 24 on 3 to 1. As in WCAG 2. Not if something lies on top |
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

## Tests
`cargo test -p ui`, about 6 seconds.

- `tests/screen.rs`: layout, tapping, typing, comparing, rules.
- `tests/pictures.rs`: two stored pictures. When one has changed, the test says where the new one is. To store new ones, run this and
  look at them before the commit:
  `RENEW_PICTURES=1 cargo test -p ui --test pictures`
- `tests/fuzzing.rs`: 3000 random trees, screens and inputs. More with `RUNS=40000`. The target works out pixels from the described tree
  alone and looks for them in the picture, so the two can't disagree.
