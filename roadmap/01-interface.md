# 01: Interface and Luau apps

**State:** sketch. **Needs:** [00](00-dev-environment.md).

Our own interface framework. Apps are written in Luau and say what they show. Rust draws it.

## Done when
The home screen is a Luau app with clock, battery and network. Saving its file changes the phone within a
second, and a mistake in it shows a message instead of a crash.

## Parts
- **A tree of elements:** text, picture, button, list, input, box, and the [canvas](#the-canvas).
- **Styles and layout** in Rust, so that Luau stays small. On the A30 it is only interpreted.
- **Touch:** tap, hold, drag, scroll.
- **Text:** Latvian letters, line breaks, sizes.
- **An on-screen keyboard**, English and Latvian.
- **Each app in a process of its own**, with limits for time and memory. Luau alone stops neither.
- **The tree can be read from outside:** for tests, and for agents in [04](04-agent.md).
- **More than one copy of an app** can run, with its own state. [Workspaces](05-workspaces.md) need that.
- **Notifications and settings:** at least a place for them.

## The canvas
The way out of the tree, as a canvas in a web page: a rectangle that the app fills as it likes. Elements can
lie around it and on top of it.

| What fills it | For |
|---|---|
| The app in Luau, with lines, shapes, text and pictures | Charts, small games, a simple map |
| The app in Luau, with 3D | Games. Later |
| A part of ours in Rust | Video, a good map, the camera |
| Another program | A browser, Linux and Android apps |

- **One mechanism for all four:** somebody delivers a picture, and the screen puts it in its place.
- **Maps:** ready-made square pictures from a server are the simple start, and need only the first
  row. Maps drawn from data look better. MapLibre does that, but check what graphics chip it needs.
- **Video** must be decoded by the chip, or a phone gets hot. Nobody has looked at that on the A30.
- **Agents and tests can't read a picture.** An app can name places in it, such as "marker: home". Otherwise the agent gets the
  picture.
- **Programs brought by an app** in machine code: not now.

## Drawing
The interface produces a list: this text here, that box there, this picture. A part of its own puts it on the
screen, and can be swapped.

| To try | For | Against |
|---|---|---|
| The processor alone | Works everywhere, the same in every test | Slow when much moves |
| OpenGL ES 2 | What the A30's graphics chip knows | Old. Few new libraries support it |
| OpenGL ES 3 or Vulkan | For later phones, best libraries | Not on the A30 |

**Do early:** the same list of a scrolling page, on the A30, once with the processor and once with its graphics
chip. Measure pictures per second and heat. The first is needed for tests in any case.

## To decide
- Which library shapes the text.
- Whether our program is a Wayland compositor from the start. Proposed: yes in its structure, no in its
  features, as [14](14-foreign-apps.md) comes late.

## Risk
This is the largest task of all. Build what the home screen and the dialer need, and nothing else.
