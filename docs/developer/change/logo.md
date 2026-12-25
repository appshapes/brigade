# Change the logo

[brand/README.md](../../../brand/README.md) is the page for whoever uses the logo: which file for what, its space, its
smallest sizes, its colours and what not to do. This page is for whoever changes it.

## What is drawn and what is made

`brand/masters/` holds the seven drawings: `mark.svg`, the mark drawn again for 32, 24 and 16 pixels, the mark in a
small tile at 32 and 16, and `name.svg`. Everything else in `brand/` is made from them by `internal/brandset`, run by
`make brand`, with Go alone: it writes the SVG, the PDF, the PNG and the `.ico` from the same numbers.

A master is circles, rectangles and paths of `M L H V Q A Z` in groups named `points`, `edges` or `name`, with no
transform. The reader refuses any other element, attribute or command, so nothing is left out of a picture unsaid.

## The rule the tests hold

No edge touches a point. `TestNoEdgeTouchesAPoint` draws the mark at the sizes it is used at, on an ordinary screen and
on one of twice the pixels, and counts ten separate pieces, five points and five drawn edges: two of the B's six edges
share the bar in its middle. The large drawing fails this below 48 pixels, which is why the small sizes have masters of
their own.

## Adding a file

Add it to `theSet` in `internal/brandset/brandset.go`, run `make brand`, and name it in the usage page's table when it
is for a new use. `make brand` removes nothing: it names a file in `brand/` that is not in that list, and `make brand-check`
fails until somebody moves it or deletes it.

Where another place shrinks the picture, make it with `forSmall`, and add the size it is shown at to
`TestAPictureThatAnotherPlaceShrinksKeepsItsGaps`.

## Where the logo is shown

- **The plugin's icon,** `plugin/.claude-plugin/icon.png`, is a copy that `make brand` writes: `copies`, beside `theSet`,
  names it. The release-notes email shows that same file. A picture is never put in such a place by hand.
- **The board's app** has no copy. `server/app/src/mark.css` names files of `brand/`, and `server/app/build.ts` puts the
  tab's icon into the pages. After `make brand`, run `make server-app` and commit `server/app/built` with it.
