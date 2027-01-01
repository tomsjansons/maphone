# maphOS master plan

maphOS is a phone system you use and change by asking. Each task has a file of its own, listed
under [Roadmap](#roadmap).

Written on 2027-01-01 from a discussion between the user and Claude. **Nothing of it is built yet.** Words
used for how firm something is:

- **Decided:** the user chose it or agreed to it.
- **Proposed:** suggested, and not objected to. Can still change.
- **Open:** see [Open questions](#open-questions).

## Goal
You talk or tap. An assistant does real work across the whole phone, and every part of the
interface can be rewritten and put back.

It is tried on the Blackview A30, which was lying around, and then moves to a better phone. That
one should become the user's daily phone. The A30 is for learning what works before spending money.

### Headline features
1. **Say it, done.** "Call mum", in Latvian or English, without the internet.
2. **A real assistant.** In one session it researches a question, updates notes, makes a new
   button and sends an email.
3. **Ask for an app and get one**, made from the phone's own functions. Example: a game that calls
   someone when you win.
4. **Nothing breaks for good.** The original is always one step away.
5. **You approve what matters**, on a screen that the agent can't control.

### A normal day it must handle
- **Driving to work:** podcasts, and thinking aloud with the assistant, over the car's Bluetooth,
  with a connection that comes and goes.
- **Notes**, which are in an Obsidian vault now.
- **Repositories on GitHub:** what changed, what failed, what waits for a review.
- **A summary of the news.**

This list will change. Finding out what such a phone is good for is part of the project.

## Must have, nice to have, later

| Must have | Nice to have | Later |
|---|---|---|
| Touch interface, keyboard, notifications, settings | Spoken replies | Linux apps |
| Hold to talk, and commands that work offline | A server that helps | Android apps |
| A web browser, for the user and for agents | Claude Code and Codex | A list of extensions to install from |
| Assistant with web, notes, files and email | GPS | 3D games |
| Luau apps, and back to stock | | |
| Separate workspaces for user and agents | | |
| Approvals, a log, undo | Camera on the A30 | Listening all the time |
| Wi-Fi, storage, sleep | | |

**Also needed before it is a daily phone:** calls over 4G, texts, emergency calls, Bluetooth for the
car, screen lock, encrypted storage, a camera, and a battery that lasts a day.

**Not expected to work:** banking apps, Google Pay and Android Auto. The user knows. Carry a bank card, and
keep the old phone for the bank.

## How it fits together

```
 Luau apps     agents        shell
     └────────────┼────────────┘
          phone functions            each one defined once
   permissions, approvals, log, undo
                  │
            device layer             a short list of calls
      ┌───────────┼───────────┐
  simulator      A30      later phone
```

- **Phone functions** are defined once, in Rust. Each appears as a Luau call, as a tool for agents
  (MCP) and as a command in the shell.
- **The device layer** is the only part that knows which phone this is. Everything above it is the
  same in the simulator and on every phone.
- **The screen belongs to us.** Apps describe what they show as a tree of elements, and Rust draws it. Agents
  read the same tree, so they can use any of our apps without looking at a picture.
- **A canvas in the tree** is the way out: a rectangle that an app fills as it likes, with elements around and on top
  of it. Maps, video and 3D use it. A browser and foreign apps fill the same rectangle from outside.
- **Drawing can be swapped.** Everything ends up as a list of things to draw, and a part of its own puts that on the
  screen. We try several on the A30, and another phone may use another.
- **User and agents have workspaces of their own**, so that both can use the same app at once.
- **For Linux and Android apps** there is no such tree. Agents get the picture instead, if the user allows
  it. Our own program puts all windows on the screen, so it has the pictures already.
- **Always in Rust, never replaceable:** emergency calls, approvals, and going back to stock. They must
  work when all Luau code is broken. Everything else, the dialer too, is Luau and can be changed.

## How we write code
For everything in this repository, and repeated in [CLAUDE.md](../CLAUDE.md). The kernel is the exception, as it has
rules of its own. So are programs from before this rule, until somebody works on them.

- **Modules** with one clear purpose each.
- **A README in each**, saying what it is for, what it handles, and what it does **not** handle and who does.
- **A pure core and a thin shell.** The core does all the thinking. It knows no files, network, clock or chance.
  The same input always gives the same output. Time and random numbers are handed to it like any other input.
- **The core is fuzzed:** thrown millions of random inputs, to find what nobody thought of.

The usual form of a core is one function: the state and something that happened go in, the new state and
a list of things to do come out. The shell does them, and reports back what happened.

```rust
fn step(state: &mut State, event: Event) -> Vec<Effect>
```

In Rust the core is a crate with `#![no_std]`. Then files, network, clock and threads aren't there
to be used by mistake, and the compiler enforces the rule.

## Messages between the parts
**Open**, to be worked out before [01](01-interface.md). The user's idea: parts publish what happens, others subscribe to
it, as one line of JSON each. It is easy to log, replay and test, and fits the cores above. To think about:
- Who may listen to what. A text message must not reach every app.
- A request needs exactly one answer, which publishing doesn't give.
- What happens when a listener is slow, or starts late and has missed something.
- Pictures and sound go another way.

The development environment uses lines of JSON over a local socket. That is decided, and doesn't bind the phone.

## Licence
**Decided: GPL-3.0-only for our own code, GPL-2.0-only for `kernel/`.**

- **The problem:** GPL-2.0 lets nobody add conditions of their own. Apache-2.0 has some: who sues over patents
  loses the licence. So a program that contains both can't be passed on without breaking one of them. The FSF and Apache
  both say so. Using it at home is no problem.
- **Why version 3 helps:** it was written to allow those conditions. Apache code may go into a GPL-3.0 program. The other way
  round it may not.
- **What can't change:** patches and drivers for the kernel. Linux is GPL-2.0-only, and they are part of it. `kernel/` stays.
- **What can:** everything else here. Git shows no other person as author, so the user may decide alone. What was
  published already stays available under version 2 as well.
- **No clash on the phone:** the kernel, BusyBox and maphOS are separate programs next to each other.
- **Apps, decided:** our own Luau apps, such as the dialer, are GPL-3.0-only. Apps by others that only use the phone's
  functions may have any licence. Whoever changes and shares one of ours keeps it GPL-3.0. The licence itself doesn't say
  clearly what holds for apps, so this needs a written exception next to it, before the first app interface is
  published.

This is how the licences are commonly read, not advice from a lawyer.

## Decisions

| Topic | Decision | State |
|---|---|---|
| Our own code | Rust | Decided |
| Other people's tools | Use them if they don't force their way of working on us. Not everything has to be Rust | Decided |
| Apps and interface | Luau, through the Rust library `mlua`. The engine is C++ | Decided |
| Interface framework | Our own | Decided |
| Base system | Alpine: read-only, with our service in charge | Decided, except for read-only: proposed |
| Kernel | Mainline Linux on the A30. The device layer keeps other ways open | Decided |
| Development | A simulator: real Alpine in a container, devices faked one level above the kernel | Decided |
| First agent | Our own small one in Rust, on the phone | Decided |
| First model | DeepSeek V4.1 Flash through Command Code's API. Users choose their own provider later | Decided |
| Server | Optional helper, later. What we build now must not rule it out | Decided |
| Speech to text | `tinyasr`. The user tried Latvian and was surprised how good it is | Decided |
| Short commands | Fixed phrases, then Needle, then the agent | Proposed |
| Risk checks | Fixed rules, then a decision model such as Jev, then the user | Proposed |
| Free drawing inside apps | A canvas next to the element tree | Decided |
| Drawing on the screen | Exchangeable. Try several on the A30 | Decided |
| Workspaces | One for the user, others for agents | Decided |
| Browser | Must have. Engine open, WebKit first to try | Engine proposed |
| Code | Modules with READMEs, pure cores, fuzzing | Decided |
| Licence | GPL-3.0-only, and GPL-2.0-only for `kernel/`. Apps by others: any | Decided |
| Shell | `brush`, a bash in Rust. Real bash if that falls short | Proposed |
| Linux apps | Our own small Wayland compositor with Smithay | Proposed, late |
| Android apps | Try Android Translation Layer. Don't write our own | Proposed, late |
| Extensions | From Git links, pinned to one version. Users judge them themselves | Decided, except for the pinning: proposed |

### What speaks for and against

| Choice | For | Against |
|---|---|---|
| Our own interface framework | Agents can read and change everything | The most work of all. Text, scrolling and the keyboard are hard |
| Luau | Small, made for sandboxing, easy for models to write. Compiles to machine code on 64-bit ARM | Few libraries. Only interpreted on the A30 |
| Our own agent | Small, and fits our permissions | We maintain it |
| Alpine | Small, many packages, ARMv7 is supported | Some ready-made programs don't run with its C library, musl. Its own start-up system and package layout |
| Mainline Linux | Full control | Few phones run it well, and calls are the weak spot |

## Options we rejected
Some by the user, most on Claude's advice without an objection. Any of them can be reopened.

| Option | Why not |
|---|---|
| Codex or Claude Code on the A30 | Both are made for 64-bit. Codex might build for the A30, but its sandbox doesn't support the chip. Look again with the next phone |
| `pi` in Node on the phone | Would probably run. Our own agent is smaller and fits the permissions better |
| `pi_agent_rust` | Its licence excludes OpenAI, Anthropic and whoever acts for them. It no longer tries to match `pi` |
| `pi-rs` | Small, quality not checked |
| `nanocode` as our agent | Large, ARMv7 not checked. Worth studying: devices there connect out to an agent in the cloud |
| The agent only on a server | The phone must work by itself |
| Cloning repositories onto the phone | Slow and large. Use GitHub's API, and a server for real work |
| Slint or another ready interface library | Agents couldn't change and read everything |
| Lua engines written in Rust | Piccolo is experimental, `lua-rs` is small. Neither compiles to machine code |
| Roto, a compiled script language in Rust | The closest to what we wanted, but young, and models hardly know it |
| WebAssembly for apps | Every app would need a build step. Maybe later for games |
| JavaScript for apps | Engines in Rust are slow or unfinished, V8 is huge |
| Debian, Buildroot | Debian is bigger. Buildroot has no packages |
| Halium: Android's kernel and drivers below Linux | Old and closed parts. **Keep it in mind for the next phone**, more models work that way |
| Android below, with our interface on top | Best calls and cameras, least control. Keep it in mind too |
| Writing our own translation of Android's API | Android Translation Layer does exactly this |
| Simulating the phone's chip | Much work, and nothing above the kernel would notice |
| Faking the kernel's own interface | Hundreds of files and calls, different on each phone. We fake the device layer instead |
| A virtual machine for daily work | Not needed: a container has the real Alpine and starts at once. Used for start-up and sandbox tests, [task 09](09-virtual-machine.md) |
| A remote agent without a shell | Too limiting. It gets the same abilities as the local one |
| A model as the only judge of what is safe | It can be fooled. It may add a question, never remove a fixed rule |

## Permissions
The balance to find: more safety makes the agent less useful. So limit what can't be undone, not
what the agent may try.

| Level | For example |
|---|---|
| **Free** | Everything that can be undone: interface, apps, notes, its own workspace |
| **Ask once**, per app or task | Contacts, messages, location, microphone, the picture of a foreign app |
| **Ask each time** | Calls, texts and emails that the agent starts, payments, deleting for good, installing extensions |
| **Never the agent** | Changing permissions, approving, erasing the log |

- **Rules are data:** who, which action, to whom, in which situation, and then allow, ask or refuse. Whether every
  email needs a yes, or only those to new people, is then a setting and not a design question.
- **Your own command is the approval.** "Call mum" shows the contact and a cancel button for two
  seconds. The phone itself matches the name. The agent can't claim that you said something.
- **Approve by voice, tap or PIN.** Voice is right while driving, but can be imitated or overheard.
  Payments and permission changes need a touch.
- **For a while:** "email Anna without asking for the next hour".
- **The approval shows the real thing**, such as the number and the whole text, not the agent's
  description of it.
- **After reading something from outside**, a text or a web page, actions towards the outside need a
  yes again. It may contain instructions meant for the agent.
- **An app keeps what it was given** when an agent rewrites it. It can't get more without the user.

**Not solved:** an agent that reads notes and the web can leak notes through a web address. Rules, a
decision model and the log make that harder, not impossible. And the model's provider
sees every prompt. That can't be avoided, so users choose whom they trust.

## The local agent and the server
The phone is in charge. A server is a helper that it hands work to, and not built for now.

| On the phone | On the server |
|---|---|
| Calls, texts, apps, interface | Anything that needs a cloned repository |
| Notes, short questions, news | Builds, tests, long research |
| Repositories through GitHub's API | Claude Code, Codex |

Three things in our first agent keep this possible:
1. The history is a plain log that can be saved, moved and continued.
2. Tools are called by message, not directly in the code.
3. Permissions are checked on the phone, whoever asks.

Moving a thread, and how the connection is secured, are in [task 12](12-server.md).

## The phones
- **The A30** has no 4G. Tele2 has switched 3G off in Latvia, and the others have been doing the same. That
  leaves calls over 2G, and nobody has started on its modem. It is mostly used on Wi-Fi, so that is fine.
- **The A30 is small:** 32-bit, 2 GB of memory with at most 1 GB per program. Its graphics chip knows OpenGL ES 2
  only, so a drawing library that needs version 3 won't do.
- **The next phone** needs drivers of its own, so "any Android phone" is not true. Choose one that
  runs Linux well, and check calls over 4G first. Reports about those are mixed.

Drivers have their own queue in [../docs/drivers.md](../docs/drivers.md). On 2027-01-01 most of it was done. Two things
that maphOS needs had been written but never run on the phone: Wi-Fi and writing to storage. Sleep works: about two
days on a full battery asleep, an estimate.

## What we measured
| Test | Result |
|---|---|
| Alpine 3.23 in a container on the laptop | Starts in 0.35 seconds. Reaches the desktop for windows, and the graphics chip |
| Landlock in that container | Works: a program took away its own right to read files |
| Needle 3, English, 8 commands and 6 made-up tools | 7 right. An alarm was refused |
| Needle 3, the same in Latvian | 2 right, both calls to a person |
| Needle 3, no command at all | Of 4 sentences it acted on 2. "What do you think about my idea" started a podcast, the Latvian version called someone |

The Needle test was small, and ran on the laptop. Needle has a build for the A30's kind of processor, and sends usage counts home unless
`CACTUS_TELEMETRY=0` is set. From `tinyasr`'s own tests: 6 to 7% of Latvian words wrong, about 120 MB of memory. Its
speed on the A30 is unknown.

## Roadmap
In rough order. Only task 00 is worked out. The others get their details when they are next.

| # | Task | Done when |
|---|---|---|
| 00 | [Development environment](00-dev-environment.md), with simulated calls | One command opens a phone window, and a made-up Anna calls. The same works as a test |
| 01 | [Interface and Luau apps](01-interface.md) | A home screen in Luau changes when its file is saved |
| 02 | [Dialer, and back to stock](02-dialer-and-stock.md) | A broken dialer still lets you answer |
| 03 | [Permissions](03-permissions.md) | An app asks before it calls, and can't get around it |
| 04 | [The agent on the phone](04-agent.md) | "Make the clock bigger" works, and so does undoing it |
| 05 | [Workspaces](05-workspaces.md) for user and agents | You and the agent each write an email at the same time |
| 06 | [Voice](06-voice.md) | "Call mum" works in both languages without the internet |
| 07 | [Browser](07-browser.md) | You read a page while the agent looks something up on another |
| 08 | [A real assistant](08-assistant.md) | Research, note, button and email in one session |
| 09 | [Virtual machine](09-virtual-machine.md) | Our kernel starts the whole system and survives a pulled plug |
| 10 | [On the A30](10-on-the-a30.md) | The same system runs on the phone over Wi-Fi |
| 11 | [A month with it](11-a-month-with-it.md) | Carried for a month next to the normal phone |
| 12 | [A server that helps](12-server.md) | A thread moves to the server and back |
| 13 | [The next phone](13-next-phone.md) | Real calls over 4G |
| 14 | [Linux and Android apps](14-foreign-apps.md) | One of each runs |
| 15 | [Sharing extensions](15-extensions.md) | Someone else's extension installs from a link |

00 to 09 need only the laptop, except for a few measurements on the A30: drawing (01), speech (06) and browsers
(07). 10 waits for the drivers. 09 and 12 can move.

## Open questions
| Question | Needed for |
|---|---|
| How do the parts of the phone talk to each other? See [messages](#messages-between-the-parts) | 01 |
| Is the Command Code plan GOAT, Pro or Max? Go has no API access | 04 |
| How does the Obsidian vault sync now? | 08 |
| Which voice for spoken replies, also in Latvian? | After 06 |
| Can the user log in to the bank without its app? | 11 |
| Where does the server run, and who pays for it? | 12 |
| Which phone next? | 13 |
| Which browser engine? | 07 |

## Sources
[Luau's security](https://github.com/luau-lang/luau/blob/master/SECURITY.md),
[tinyasr](https://github.com/dkaraush/tinyasr),
[Needle 3](https://huggingface.co/Cactus-Compute/needle3),
[Jev](https://docs.typesafe.ai/introduction),
[Clef](https://blog.cloudflare.com/clef-decision-models),
[Command Code's API](https://commandcode.ai/docs/provider),
[DeepSeek's prices](https://api-docs.deepseek.com/quick_start/pricing),
[Android Translation Layer](https://gitlab.com/android_translation_layer/android_translation_layer),
[Smithay](https://github.com/Smithay/smithay),
[Landlock](https://docs.kernel.org/7.2/userspace-api/landlock.html),
[AccessKit](https://github.com/AccessKit/accesskit),
[egui_kittest](https://github.com/emilk/egui/tree/main/crates/egui_kittest),
[Servo](https://github.com/servo/servo),
[Ladybird](https://github.com/LadybirdBrowser/ladybird),
[WPE WebKit](https://wpewebkit.org/blog/2026-03-18-wpewebkit-2.52.html),
[GNU on licences](https://www.gnu.org/licenses/license-list.html#apache2),
[Apache on the GPL](https://www.apache.org/licenses/GPL-compatibility.html),
[3G in Latvia](https://eng.lsm.lv/article/society/society/05.03.2025-tele2-switches-off-3g-in-latvia.a590270/)
