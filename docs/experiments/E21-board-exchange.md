# E21: a change to the board, from one machine to another through the server

Work item 584, 2026-12-23. The driver is `scripts/experiments/E21-board-exchange.py`; its head says how to run it.

## The question

The done criterion of work item 584: a change made on one machine is in another's folder in under half a second on our
hosted server, measured there. No server release carries the exchange yet, so this run is with **a simulated distance**.
The run on the hosted server is still to be made, with the same driver and its `--url` form, once a release is on it.

## How it was measured

One Mac (Apple M5 Pro, macOS 26.6.1), the release build of `brigade-server` at `ea210ab1` with its Cavalry log on disk and TLS with its
own certificate, and the plugin's binary built from work item 584's tree. Two members, each with a configuration and a
state directory of their own and no sync engine. What runs is what a session runs: the hooks, the detached watchers, and
`brigade work-item comment` as a new process for each change. A proxy between them and the server holds every byte back
for half the round trip each way, and what a new connection sends first for one round trip more. 58 ms is the round trip
measured to our hosted server on 2026-12-23. A thread for each folder looks every millisecond whether the change's
file is there.

40 changes in each run, one after the other, each after the one before was in both folders. Each cell is the median, then
the 90th percentile, in ms.

| | No distance | 58 ms round trip |
| --- | --- | --- |
| **A new board**, from the one folder to the other | 36 / 43 | 275 / 329 |
| from the command's start to the other folder | 53 / 63 | 290 / 368 |
| the command itself, its push included | 48 / 59 | 226 / 284 |
| **Our own board loaded** (2,767 files), from the one folder to the other | 31 / 35 | 287 / 353 |
| from the command's start to the other folder | 158 / 188 | 450 / 561 |
| the command itself, its push included | 154 / 184 | 378 / 470 |

| Our own board, whole, in ms | No distance | 58 ms round trip |
| --- | --- | --- |
| Pushed, from the first session's start until its machine had read all of it back, with the second member's join in between | 699 | 3,387, 3,660 and 5,640 |
| Read into an empty folder, from the second session's start | 1,196 | 2,511, 2,870 and 5,005 |

All 160 changes were in the other folder in under 500 ms. Other sessions worked on the same Mac meanwhile (a load of 9
to 11), which is why the whole board was timed three times at 58 ms. An hour earlier, with less load and before the last
fixes of the review, the four medians from folder to folder were 28, 272, 29 and 273 ms.

## What it shows

- The exchange costs the round trips it needs and little else: a command's push on a new connection, and the other
  machine's watch, whose wait ends and which then reads what is new.
- A large board makes the command slower and not the exchange: folding 2,767 files is about 0.1 s of the command, before
  its change is written.

## What it does not show

- **The hosted server.** The distance was simulated, and nothing here had loss, jitter, a proxy of somebody's or another
  team's load.
- Two machines: both members were on one, so they also shared its processor and its disk.

**The control.** At a simulated round trip of 200 ms the same driver measured 840 ms at the median from the one folder to
the other, counted 0 of 10 changes in time and exited 1. So it can go red, and a member that far from the server does not
get the half second: a change costs four round trips and about 40 ms.
