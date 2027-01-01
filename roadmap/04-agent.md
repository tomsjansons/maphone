# 04: The agent on the phone

**State:** sketch. **Needs:** [03](03-permissions.md), and an API key.

Our own small agent in Rust: it asks the model, runs the tools, and repeats.

## Done when
You type "make the clock bigger and show the battery". The screen changes, and one tap undoes it. Then you ask for
the game from [03](03-permissions.md), play it, win, and Anna's phone rings.

## Parts
- **Models** through the usual OpenAI format. First: DeepSeek V4.1 Flash at Command Code, which wants one
  `CommandCode-Session-Id` per conversation. Another provider is a setting.
- **Tools:** all phone functions, files in its own workspace, a shell there, and the tree of what is on the screen.
  From [05](05-workspaces.md) on it uses apps in a workspace of its own.
- **MCP** with the official Rust library, so that other agents can use the phone as well.
- **The history is a plain log** that survives a restart and can move to a [server](12-server.md).
- **A dropped connection:** wait and go on. Never make a call or send a text twice.
- **A stop button** outside the agent's reach.
- **What it costs**, shown per thread, with a limit.
- **The key** is never visible to agents or apps.
- **A chat screen**, in Luau like the rest.

## Tests
Saved answers of the model are played back, so tests cost nothing and always run the same. A few real
runs by hand.

## Later in this task
A decision model such as Jev for the cases the fixed rules leave open. If it isn't sure or can't be reached, the user is asked. Measure
how often it is wrong before relying on it.
