// The board beside the words: the app's own shapes, with nothing on them that could be read. What is drawn says what happens:
// a card is handed on, somebody's own face joins the others, or the board stands still.

/** `handed`: a card goes on to the next. `place`: so does one, and there is a place for whoever reads. `outside`: they stand before it.
 * `kept`: the board stands still, and a card lies on it that is safe. `gone`: it stands still, with a gap. */
export type Draws = "handed" | "place" | "outside" | "kept" | "gone";

const WIDE = 236;
const CARD = 212;
/** A card: how wide its lines are, its tag's hue and width, and whose it is. */
type Drawn = [lines: number[], tag: number, wide: number, face: number];
const LANES: Drawn[][] = [
  [[[150], 1, 52, 0], [[168, 92], 3, 64, 3], [[120], 2, 48, 0], [[160, 130], 4, 58, 1], [[104], 1, 66, 0], [[150, 70], 2, 50, 2], [[130], 3, 60, 0]],
  [[[172, 110], 2, 56, 1], [[140], 4, 62, 2], [[164, 60], 1, 50, 0], [[118], 3, 58, 4], [[150, 104], 2, 64, 0], [[128], 4, 52, 3]],
  [[[160, 84], 1, 60, 2], [[], 0, 0, 0], [[146], 3, 54, 4], [[170, 120], 2, 62, 1], [[112], 4, 50, 3]],
  [[[138], 4, 56, 3], [[166, 100], 1, 60, 1], [[124], 2, 50, 4], [[154, 72], 3, 64, 2], [[110], 1, 54, 1], [[162], 2, 58, 3]],
];
const HEADS = [44, 58, 50, 38];

/** The shadow of what is held up, and the grey of what stands still. They belong to the drawing, because Safari puts no filter of a style
 * on a part of one. Their place is the drawing's, and not a share of what they are for: a shadow is as wide under something small. */
const FILTERS = '<filter id="lifts" filterUnits="userSpaceOnUse" x="200" y="140" width="500" height="340" color-interpolation-filters="sRGB"><feDropShadow class="d-shade" dx="0" dy="14" stdDeviation="22"/></filter>'
  + '<filter id="stills" filterUnits="userSpaceOnUse" x="0" y="0" width="980" height="900" color-interpolation-filters="sRGB"><feColorMatrix type="saturate" values="0"/></filter>';
const LIFTED = 'filter="url(#lifts)"';

const state = (x: number, y: number, lane: number): string =>
  lane === 2 ? `<circle class="d-doing" cx="${x}" cy="${y}" r="6"/><path class="d-half" d="M${x} ${y - 3.5}a3.5 3.5 0 0 1 0 7Z"/>`
  : lane === 3 ? `<circle class="d-done" cx="${x}" cy="${y}" r="7"/><path class="d-tick" d="m${x - 3} ${y + 0.3} 2.2 2.2 4-4.6"/>`
  : `<circle class="d-todo" cx="${x}" cy="${y}" r="6"/>`;

const high = (lines: number[]): number => 58 + lines.length * 16;
const card = (x: number, y: number, lane: number, [lines, tag, wide, face]: Drawn): string => {
  const end = y + high(lines);
  return `<rect class="d-card" x="${x}" y="${y}" width="${CARD}" height="${high(lines)}" rx="9"/>${state(x + 20, y + 21, lane)}<rect class="d-line" x="${x + 34}" y="${y + 17}" width="26" height="8" rx="4"/>`
    + lines.map((line, nth) => `<rect class="d-word" x="${x + 14}" y="${y + 38 + nth * 16}" width="${line}" height="8" rx="4"/>`).join("")
    + `<rect class="d-pill" x="${x + 14}" y="${end - 23}" width="${wide}" height="15" rx="7.5"/><circle class="d-tag h${tag}" cx="${x + 23}" cy="${end - 15.5}" r="3.5"/><rect class="d-line" x="${x + 31}" y="${end - 18.5}" width="${wide - 26}" height="6" rx="3"/>`
    + (face ? `<circle class="d-face h${face}" cx="${x + CARD - 22}" cy="${end - 17}" r="9"/>` : "");
};

function drawn(draws: Draws): string {
  const isStill = draws === "outside" || draws === "kept" || draws === "gone";
  const out: string[] = [FILTERS, `<g${isStill ? ' class="still" filter="url(#stills)"' : ""}>`];
  let [gapX, gapY] = [0, 0];
  LANES.forEach((lane, at) => {
    const x = 28 + at * WIDE;
    out.push(`<rect class="d-lane" x="${x - 9}" y="82" width="${CARD + 18}" height="1400" rx="12"/>${state(x + 10, 104, at)}<rect class="d-head" x="${x + 26}" y="100" width="${HEADS[at]}" height="8" rx="4"/><rect class="d-line" x="${x + 92}" y="100" width="14" height="8" rx="4"/>`);
    let y = 126;
    for (const one of lane) {
      if (one[0].length === 0) {
        [gapX, gapY] = [x, y];
        y += 98;
        continue;
      }
      out.push(card(x, y, at, one));
      y += high(one[0]) + 8;
    }
  });
  // The bar over the board, with who is here.
  out.push('<rect class="d-head" x="28" y="34" width="92" height="11" rx="5.5"/><rect class="d-line" x="134" y="35" width="58" height="9" rx="4.5"/>');
  [2, 1, 3, 4].forEach((face, nth) => out.push(`<circle class="d-face h${face}" cx="${610 + nth * 25}" cy="40" r="11"/>`));
  out.push("</g>");
  const gap = `<rect class="d-gap" x="${gapX + 1}" y="${gapY + 1}" width="${CARD - 2}" height="88" rx="9"/>`;
  if (draws !== "outside" && draws !== "kept") out.push(gap);
  if (draws === "place") out.push('<circle class="d-gap" cx="726" cy="40" r="17"/><circle class="d-face h5" cx="726" cy="40" r="12"/><text class="d-you" x="726" y="44.5"></text>');
  if (!isStill) {
    out.push(`<g ${LIFTED} transform="rotate(-4 ${gapX - 60} ${gapY + 60})">${card(gapX - 150, gapY + 34, 2, [[170, 96], 3, 60, draws === "place" ? 5 : 2])}</g>`);
    out.push(`<path class="d-hand" d="M${gapX + 76} ${gapY + 62}c26 0 44-4 60-14m-13-3 13 3-4 13"/>`);
  }
  if (draws === "kept") {
    out.push(`<g ${LIFTED} transform="rotate(-3 420 330)">${card(312, 262, 2, [[176, 160, 84], 1, 60, 2])}</g>`);
    out.push(`<g ${LIFTED}><rect class="d-card" x="452" y="232" width="78" height="30" rx="15"/><circle class="d-kept" cx="470" cy="247" r="8"/><path class="d-tick" d="m466.500 247.300 2.500 2.500 4.600-5.200"/><text class="d-kept-word" x="484" y="251.500">Kept</text></g>`);
  }
  if (draws === "outside") out.push(`<rect class="d-card" ${LIFTED} x="318" y="236" width="172" height="118" rx="14"/>`, '<circle class="d-gap" cx="404" cy="282" r="26"/><circle class="d-face h5" cx="404" cy="282" r="19"/><text class="d-you" x="404" y="287"></text><rect class="d-word" x="352" y="324" width="104" height="8" rx="4"/>');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 980 900" preserveAspectRatio="xMinYMin slice" aria-hidden="true">${out.join("")}</svg>`;
}

/** An element from markup that is written here. Nothing of anybody's is ever in it. */
export const fromOurs = (svg: string): Element => document.importNode(new DOMParser().parseFromString(svg, "image/svg+xml").documentElement, true);

/** The drawing. `who` is whose place it has: their first letter stands in it, as text. */
export function drawing(draws: Draws, who = ""): HTMLElement {
  const beside = document.createElement("div");
  beside.className = `drawn ${draws}`;
  beside.append(fromOurs(drawn(draws)));
  for (const letter of beside.querySelectorAll(".d-you")) letter.textContent = [...who.trim()][0]?.toUpperCase() ?? "";
  return beside;
}
