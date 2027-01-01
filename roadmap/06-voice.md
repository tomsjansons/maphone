# 06: Voice

**State:** sketch. **Needs:** [03](03-permissions.md). Better after [04](04-agent.md).

## Done when
Hold a button and say "call mum" or "piezvani mammai". Two seconds to cancel, then it rings. Without the internet.

## How
1. Hold to talk.
2. `tinyasr` turns speech into text, on the phone.
3. Fixed phrases for the common commands, in both languages.
4. Otherwise Needle, if it is sure enough.
5. Otherwise the agent.

- **Names:** "mammai" and "Jānim" must find "Mamma" and "Jānis". Two people with the same name: ask.
- **Languages:** Latvian and English are two models. Decide from the first words, or load both. Both in one
  sentence will probably go wrong.
- **Needle needs work.** It got 2 of 8 Latvian commands right and acted on plain talk, see
  [what we measured](masterplan.md#what-we-measured). Train it on Latvian commands, or leave it out.
- **Approving by voice** for medium risks. A recording or the phone's own loudspeaker must not count as the user.

## Do early
**Measure `tinyasr` on the A30**, when the driver work leaves the phone free. If it is too slow there, we need to know before building on it.

## Later
Spoken replies, needed for long conversations with the agent. Listening all the time costs battery.
