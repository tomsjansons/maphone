# 07: Browser

**State:** sketch. **Needs:** [05](05-workspaces.md). The first experiment can be done at any time.

A phone without a browser is pointless. Agents need it as much as the user does.

## Done when
You read the news on one page, while the agent compares prices on three others in its own workspace and tells
you the result.

## Which engine
We don't write one. Looked up on 2027-01-02:

| Engine | For | Against |
|---|---|---|
| **WebKit**, as WPE | Made to be built into small devices. Most websites work | C++. Alpine has WebKitGTK for the A30's kind of processor, but we didn't find WPE there |
| **Servo** | Rust, made to be built in. Works on showing its pages as a tree | Ready-made only for 64-bit. Young, its interface still changes, some websites break |
| **Ladybird** | Independent | Calls itself alpha. Mostly C++, with some Rust at most. Made as a browser, not to be built in |
| **Chromium** | Every website works. The best tools for agents | The largest. Alpine 3.23 has it for ARMv7, the newest Alpine doesn't |
| **Firefox** | Most websites work. Alpine has it for ARMv7 | Can't be built into something. Only as a foreign app, see [14](14-foreign-apps.md) |

V8 isn't a browser. It runs JavaScript, and is one part of Chromium.

**Proposed:** WebKit first, and Servo watched for the next phone. The engine sits behind an interface of ours, so that it can
be changed: open, go back, show in this rectangle, read the page, tap, type.

## Do early
WebKit on the A30 with five ordinary websites, a news page among them. Measure memory, time to load and scrolling. The phone
has 2 GB, at most 1 GB for each program, and a graphics chip with OpenGL ES 2 only.
If it is hopeless there, the browser waits for the next phone, and on the A30 agents read simple pages without it.

## Parts
- **Our own frame in Luau:** address, tabs, bookmarks. The page fills a [canvas](01-interface.md#the-canvas).
- **Agents read the page as a tree**, the same kind as our own apps, and tap and type in it. The picture only if that
  isn't enough.
- **Agents have their own browser data.** They aren't logged in where you are. You can lend a login, for one
  website and for a while.
- **The engine in the strictest sandbox of all.** It runs the code of strangers all day.
- **Updates:** a browser without them is dangerous after weeks. Whoever packages it must be quick.

## Dangers with agents
A page can contain instructions for the agent, and the agent can be made to send something to it. So reading
a page marks the thread, see [03](03-permissions.md). Filling in and sending a form counts as an action to the outside. Payments need
a touch.
