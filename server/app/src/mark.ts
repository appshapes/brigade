// The product's mark: its shapes are here, its colours in `mark.css`, and nothing else draws it.

export const MARK_BOX = "0 0 20 20";
export const MARK: [tag: "rect" | "path", of: Record<string, string>][] = [
  ["rect", { width: "20", height: "20", rx: "5", class: "field" }],
  ["rect", { x: "4", y: "5", width: "5", height: "10", rx: "1.25", class: "card-of-it" }],
  ["rect", { x: "11", y: "5", width: "5", height: "10", rx: "1.25", class: "card-of-it" }],
  ["path", { d: "M6.5 11.5h6m-2-2 2 2-2 2", class: "hand-over" }],
];
