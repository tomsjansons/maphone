# 12: A server that helps

**State:** sketch. **Needs:** [04](04-agent.md). Can come earlier if the user misses it.

For work that doesn't belong on a phone: cloned repositories, builds, long research, and with them Claude Code and
Codex.

## Done when
A thread starts on the phone, moves to the server, works on a repository, asks the phone for something, and comes back
with the result. You lose the connection on the way, and nothing happens twice.

## Moving a thread
1. The phone pauses between two steps and sends the history.
2. Only one side runs the thread at a time.
3. If the server needs the phone, it asks through the connection that the phone opened.
4. The phone applies the same rules as for its own agent.

## Security
Encryption is the easy part. Assume that the server itself was taken over.
- The phone connects out. It has no open ports. Both sides check each other's key.
- Access ends with the session.
- Keys and passwords stay on the phone. The server has its own access to GitHub, for chosen repositories.
- The first time a thread moves, the user sees what is sent. It may contain private notes.
- The server does what it likes in its own workspace, also with a shell. Everything on the phone is a request.
- Approvals and the stop button are on the phone.

## Connection

| | |
|---|---|
| Good | Everything works |
| Slow | The server copes better. It sends little, while a local agent sends its context at each step |
| Comes and goes | Pause and go on |
| None | The basics work. Requests wait, and old ones ask before they run |

## To decide
Rented by the minute or always on, and which existing connection to build on. Look at `nanocode` first.
