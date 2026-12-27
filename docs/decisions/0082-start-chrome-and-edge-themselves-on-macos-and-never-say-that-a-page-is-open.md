# 0082. Start Chrome and Edge themselves for the member's page on macOS, and never say that a page is open

- **Status:** Accepted
- **Date:** 2026-12-26
- **Supersedes:** [0042](0042-open-the-boards-page-in-the-members-browser-and-show-a-work-item-in-a-dialog.md) in part:
  the program of point 4 on macOS, for two browsers, and the words of point 6

## Context

`brigade work-item page` and `brigade board open` give a page to `/usr/bin/open` on macOS (ADR 0042). On 2026-12-26 the
owner ran `brigade board open`. It printed "opened: the board's app … in your default browser", no tab appeared, and the
link in the page lapsed unused (work item 629). Beside his own Chrome, nine others ran with no window, left by a tool that
drives browsers for tests.

Measured on that machine, macOS 26.6 with Chrome 159 and Edge 156, with pages of our own that say which instance has them:

| Instances of the browser, in the order they started | `open <page>` | the browser itself started with the page |
| --- | --- | --- |
| one with no window, then the member's | the one with no window, 9 of 9 | the member's window, 3 of 3 |
| the member's, then one to nine with no window | the member's window, 7 of 7 | the member's window, 2 of 2 |
| one with no window alone | the one with no window, 1 of 1 | a window of the member's own, 1 of 1 |

macOS gives the page to the first instance in its own list of those that run, which is mostly the one that started first.
An instance with no window is one more of the same application to it, and once it has been given a page it is even listed
as one with a window. A test tool's browser stays for days, so whoever has a session drive browser tests meets this.

On Linux the page went to the member's own window with a hidden Chromium and with a hidden Firefox beside it (Debian 12,
`xdg-open`), because `xdg-open` starts the browser with the address. On Windows the
browser registers a command that starts it with the address, so the same is expected there; it was not run.

## Decision

1. On macOS the command asks the system which application opens the page (`NSWorkspace`, through `/usr/bin/osascript`).
   When that is a channel of Chrome or of Edge, it starts the browser itself, with the page's `file:` address as its
   argument: `/usr/bin/open -n -a <application> --args <address>`. The browser hands the address to the instance that has
   the member's own profile and ends, or is that instance when none runs. One with another profile is never asked.
2. Every other browser, and one that the system does not name within 3 seconds, gets the page from `/usr/bin/open <path>` as before.
3. No line and no `--json` note says that a page is open. The command says that it asked the default browser, and prints
   the page's `file:` address for a member who sees no tab, to copy into their browser: a click on it asks the system again. The member `opened` of a `--json` result keeps its name and its
   meaning, that a browser was asked, and the note beside it says so.
4. What is opened stays the member's own file. The link in it is in no argument and in no output.

## Alternatives considered

- **Do this only while a hidden instance runs.** The system's list does not tell which has a window, as measured, and the
  arguments of a process do so only for the tools we know. The same start is right in both cases.
- **Send the page to one process by an Apple event.** macOS then asks the member whether Brigade may control the browser.
- **Bring the member's window to the front first.** Which instance is given a page does not follow from that.
- **Wait until the page was loaded, and say so.** Only a server of ours on the machine, or the board's server, would know,
  and a tab that nobody sees loads the page as well.
- **Start every browser this way.** Safari has no instance with no window. Firefox, and the other browsers made of
  Chromium (Brave, Vivaldi, Opera, Arc and Chromium itself), were not measured on macOS. A hidden one of those can still take
  the page, and the printed address is the way out.

## Consequences

- A member who runs Chrome only with a profile directory of their own choosing (`--user-data-dir`) gets the page in a
  window of the standard profile.
- The question to the system takes about 0.1 seconds on macOS.
- `internal/harness/commands/workitem_page_open_test.go` holds each platform's argument array on every platform, and on a
  Mac asks the system the real question, which opens nothing.

## References

- Work item 629; ADRs 0042 and 0060.
