# 14: Linux and Android apps

**State:** sketch. **Needs:** [01](01-interface.md), [10](10-on-the-a30.md).

## Done when
One Linux app and one simple Android app run, can be typed into, and can be closed.

## Linux apps
A small Wayland compositor with Smithay, inside our own screen program. Each app fills a [canvas](01-interface.md#the-canvas). One app on the whole screen is easy. The keyboard,
copy and paste, and desktop apps on a narrow screen take longer.

## Android apps
Android Translation Layer replaces Android's API, without a container. It needs Wayland, so it comes second. Alpine has it
for the A30's kind of processor, as a test package. The list of apps that work is short, and those that need Google's services mostly won't. If it
isn't enough, we don't write our own.

## Agents
They see the picture and can tap, if the user allowed it for this app. Each app gets its own sandbox.
