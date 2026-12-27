# 0080. Make every form of the logo from seven masters

- **Status:** Accepted
- **Date:** 2026-12-25
- **Supersedes:** none

## Context

The owner asked for a logo they are satisfied with (work item 621): "Has one object in the logo, as opposed to current
logo has three"; "Either brands a "B" or brands the concept of a brigade (many acting as one)"; "Does not conflict with
the existing "blue" of Brigade Board"; and an image set with "the standard set of sizes and dimensions that a
professional designer would deliver", with a favicon, a Slack app icon and a Slack reaction.

Of the seven directions drawn first they chose none, and described their own: "The concept is a "B" constructed of five
points, connected by and six edges. The points are the top-left, bottom-left, and mid-left of the "B", as well as points
at the apex of a "B"'s two arcs. The points are connected by edge lines and arcs appropriately, but none of the
connections actually touch the points."

A set like that is some 190 files, and the old logo had been copied by hand: into the plugin as a picture and into the
app as code. The gaps are the idea of the mark and are the first thing lost when it is small: a large drawing made
smaller ran into one piece at 32 pixels on an ordinary screen.

## Decision

The logo is the owner's B: five points in amber, `#f2a33c`, and edges in the board's blue, `#13315c`, or in white on
the blue and on dark grounds. Two of the six edges share one bar in the middle, so five are drawn. No edge touches a
point at any size the logo is used at, and 16 pixels is the smallest.

The set lives in `brand/`. Seven drawings in `brand/masters/` are made by hand: the mark, the mark drawn again for 32,
24 and 16 pixels, the mark in a small tile at 32 and 16, and the name. Every other file of the set, and the plugin's icon,
which is a copy of one, is made from them by one command, `make brand`, and `make test` holds them. No made file is edited.

The board's app has no copy. Its build takes the mark and the tab's icon out of `brand/` and puts them into its style and
its pages, and `make server-app-check` holds what it built and names a file of `brand/` that is missing or changed. The
build reads the committed files: it runs no Go and no `make brand`. The server's binary is built from `server/app/built`
alone, and its build never reads `brand/`. Nothing on the Go side writes or reads `server/`, which is outside the
acceptance gate.

The app's colours stay the app's, in `server/app/src/tokens.css`. The logo's blue is the same blue, which a test of the
app holds, and a change of one does not change the other.

A picture that another place makes smaller, such as Slack's app icon, an avatar and the plugin's icon, has the drawing
for 32 pixels at any size, because the large one closes where those places show it.

The command removes nothing from `brand/`: a file there that is not of the set is named and left to a person.

The command draws the pixels itself, in Go, by the area each shape covers. It settles every number on a grid before it
rounds it, so that the set is the same on every processor, and the check compares pixels and not packed bytes.

## Alternatives considered

- **Pictures exported by hand from a drawing program.** What the old logo was. One change is then as many exports as
  there are files, and nothing says which was forgotten.
- **A script that has a browser draw them.** The first sheets were made so. It needs that browser on every machine that
  makes or checks the set, and its smoothing changes with its version, so the check could not be a test of
  `make test`.
- **`make brand` writes the app's drawing too.** The Go side would then write in `server/` a file that its own check may
  not read, and the app would need a check of its own for it.
- **One drawing for every size.** It is what most sets have, and it closes the gaps below 48 pixels.
- **A darker amber, or points in the blue, on a light ground.** Shown to the owner beside the bright amber, which is
  pale on white, 2.0 to 1. The owner chose the bright one everywhere, so that the logo has one pair of colours; where
  it is small on a light ground, the icon brings its blue with it.

## Evidence

Measured on 2026-12-25, on the owner's machine (arm64) unless another is named.

- `TestNoEdgeTouchesAPoint` counts ten separate pieces at 16, 20, 24, 32, 48, 64, 96, 128 and 256 pixels, on an
  ordinary screen and on one of twice the pixels, bare and in the tile. With the name, nothing closes from 40 pixels
  high side by side and from 72 stacked.
- The plugin's icon as the large drawing was four pieces at 40 pixels, where the release-notes email shows it, in Chromium
  and Firefox, and eight in WebKit. With the drawing for 32 it is ten in all three, and so are Slack's icon at 36 and the
  avatar at 40. An independent review found it.
- In the app the mark stands 20, 32 and 36 pixels wide. The drawing for 32 pixels is ten pieces from 32 to 64 and fewer at
  most sizes below, so a mark that gets fewer of the screen's pixels has the drawing for 16. Looked at in Chromium, Firefox
  and WebKit, light and dark, on both kinds of screen. Safari does not tell a page that it is shown smaller.
- Before the numbers were settled, 18 of the 165 files made then differed between arm64 and amd64. Since, none does, byte
  for byte, and the tests pass on Linux amd64 in a container.
- Chrome's drawing of the SVGs and macOS's of the PDFs differ from the pictures made here in the smoothing of the edges
  alone.
- The check takes a tenth of a second, and the package's tests three seconds with `-race`.
- The outline was compared with 5,575 public brand icons. The nearest are plain letter Bs; none is made of points and
  bars. That is a look and not a trademark clearance.

## Consequences

A change to the logo is a change to a master, `make brand`, and a look at what came out. A new use is a line in
`internal/brandset`. We maintain a small drawing program: it reads only circles, rectangles and a few path commands, and
refuses the rest. The set adds 2.5 MB to a clone.

A change to a master is `make brand` and then `make server-app`. Whoever forgets the second finds the app's check red. We
would revisit this if the set needed what the program cannot draw, such as a gradient.

## References

Work item 621. [brand/README.md](../../brand/README.md), the usage page, and
[Change the logo](../developer/change/logo.md). The name's letters are
[Outfit](https://github.com/Outfitio/Outfit-Fonts), under the SIL Open Font License 1.1.
