# 05: Workspaces for user and agents

**State:** sketch. **Needs:** [04](04-agent.md). Apps must allow for it from [01](01-interface.md) on.

An agent uses any app while you use the phone, without getting in each other's way.

## Done when
You write an email. Meanwhile an agent writes another one in the same app. Neither sees the other's typing, and both
get sent. You can watch the agent, take over from it, and hand back.

## Idea
A workspace is a screen that needn't be visible. Each has its own open apps, touch, keyboard and clipboard.

| Separate in each workspace | Shared |
|---|---|
| Open apps and where they are | Installed apps |
| Drafts, half-filled forms | Notes, contacts, sent emails |
| Touch, keyboard, clipboard | The log |
| Logins in the browser | Permissions, set by the user |

- **The user has one.** Each agent thread that needs apps gets one, and it goes away with the thread.
- **Watch, take over, hand back.** While you have taken over, the agent waits.
- **You always see** that an agent is working somewhere, and a tap shows where.
- **Not drawn unless somebody looks.** The tree is enough for the agent, and it saves battery.
- It is the same as the phone without a window in [00](00-dev-environment.md), so most of it is built by then.

## Only one of it
Microphone, loudspeaker, calls, camera and the real screen can't be shared. They belong to the user. An agent asks, as
for any permission, and a call that comes in always wins.

## Both change the same thing
Two drafts are easy, one note isn't. Each change says which version it started from. If that is no longer the
newest, join them if possible, and ask if not. Nobody's text is lost without a word.

## Tests
- Both type at the same time, in the same app, and in the same note.
- The agent works while you lock the phone, or while a call comes in.
- Take over in the middle of a word, and hand back.
- An agent can't read your workspace without a permission.

## Limits
Memory. On the A30 allow one agent workspace at a time, and measure.
