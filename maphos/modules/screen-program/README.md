# screen-program

What every program with a screen has in common, so that `test-screen` and `controls` differ only in what they show. A program is an
`App`: what it knows, how that looks, and what it asks of the program it is connected to.

```rust
impl App for TestScreen {
    type Action = Action;            // what can be tapped
    type Protocol = PhoneProtocol;   // what is spoken with the other program
    fn view(&self) -> Element<Action> { … }
    fn step(&mut self, event: EventOf<Self>) -> Vec<Ask> { … }
}

fn main() -> ExitCode {
    let look = Look::Device { title: "maphOS phone" };
    let names = Names { program: "test-screen", other: "phone", own: "screen", look };
    screen_program::shell::main(names, TestScreen::default())
}
```

## Handles
- **Core:** `Program<A>`, an app with its screen. Takes what the other program says, commands of [sim-api](../sim-api/README.md), and mouse
  and keys of a window. Gives requests for the other program, replies, and reports for who watches.
- All commands for a screen: tree, rules, screenshot, tap, type, press, watch.
- The command line: `--instance FOLDER`, `--size a30`, `modern` or `540x1132@150`, `--theme light` or `dark`. Without a scale the screen counts
  as 360 wide at 100 %, like most phones.
- **`--window`:** the same program with a window around it, in `src/window.rs`. `Look::Device` keeps the size of its screen whatever the window
  does, as a phone. `Look::Filled` is laid out anew for each size of the window, as the controls.
- **Shell**, behind the feature `std`: both sockets, the files of pictures, `log/<program>.jsonl`.

## Does not handle
- What is on the screen, and what it means: the app.
- Layout, drawing, finding: [ui](../ui/README.md).
- Showing pixels, and what mouse and keys of the desktop mean: [window](../window/README.md).
- What a closed window means for the others. The program ends with 0, and `sim` decides. A desktop that has ended has closed the window too.

## Good to know
- **A picture is drawn only if `Program::revision` has grown**, so a window in which nothing happens costs nothing.
- F12 is `press power` for an app that has such a button.
- **The app hears each answer together with its request**, so it needs no numbers. What isn't answered when the connection is lost never will
  be: `Event::Lost`.
- **A request that can't be read there,** or is too long to be sent, comes back as `Event::Unanswered`. Don't wait for it any more, and say so.
- **`App::is_connected`:** say `false` while there is nothing to show without the other program. Then a tap, text and the power button fail
  with `NoConnection`. While something can still be tapped, taps and text work as always. On a screen that is off, taps and text fail with `Off`. By hand
  nothing happens either, and nobody is told.
- **A tree has to fit into one line, 1 MiB.** With style that is enough for about 2800 elements, or 470 contacts on the test screen, and without style
  for about 8000. Above that the answer is `TreeTooLong`, which says what to ask for instead: the tree without style, the rules or a
  screenshot. `expect` of `sim` always asks for the style, but for `expect rules`, so it fails then too.
- **`Connected` is the moment to ask for something**, such as `watch` of the world. The phone shows itself without.
- **Watching:** each tap, text and key is told, by hand or by command. A tap by hand is told by its label if that is enough to find the
  button again, or else by position. Nobody is told of scrolling by hand, and a tap by label scrolls as far as it needs. So
  a position can mean something else when it is done again in a list. Give everything that can be tapped its own label, and it never comes to that.
- A finger that goes down or up outside the screen taps nothing.
- The log has commands, replies, requests and answers. Trees aren't in it, nor what the other program reports, which has a log too.
- A relative file name for a screenshot is relative to where the program was started.

## Tests
`cargo test -p screen-program`. `tests/shell.rs` has the program talk to one that can't read it. The fuzz target does the same on two screens, once by hand and once from what was reported, and both must show
the same. With a real app and real sockets it is tested in [test-screen](../test-screen/README.md) and
[screen-world](../screen-world/README.md).
