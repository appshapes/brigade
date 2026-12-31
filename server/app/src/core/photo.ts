// Takes out of a picture what a camera wrote beside the picture: where and when it was taken, with what, and a small picture of its own.
//
// The picture itself is not touched. What stays is what a browser draws it by: its colours, and which side is up.

const [SOI, EOI, SOS, APP0, APP1, APP2, APP14] = [0xd8, 0xd9, 0xda, 0xe0, 0xe1, 0xe2, 0xee];

const says = (bytes: Uint8Array, at: number, word: string): boolean => [...word].every((letter, nth) => bytes[at + nth] === letter.charCodeAt(0));

/** Which side of the picture is up, from 1 to 8, as the part of a JPEG that begins at `at` says it; nothing when it does not. */
function sideIn(part: Uint8Array): number | undefined {
  if (!says(part, 0, "Exif\0\0") || part.length < 14) return undefined;
  const of = new DataView(part.buffer, part.byteOffset + 6, part.byteLength - 6);
  const isLittle = of.getUint16(0) === 0x4949;
  const first = of.getUint32(4, isLittle);
  if (first + 2 > of.byteLength) return undefined;
  for (let nth = 0; nth < of.getUint16(first, isLittle); nth++) {
    const at = first + 2 + nth * 12;
    if (at + 10 > of.byteLength) return undefined;
    if (of.getUint16(at, isLittle) !== 0x0112) continue;
    const side = of.getUint16(at + 8, isLittle);
    return side >= 1 && side <= 8 ? side : undefined;
  }
  return undefined;
}

/** A part that says which side is up, and nothing else. */
function saysSide(side: number): Uint8Array {
  return Uint8Array.of(0xff, APP1, 0, 34, 0x45, 0x78, 0x69, 0x66, 0, 0, 0x4d, 0x4d, 0, 42, 0, 0, 0, 8, 0, 1, 1, 0x12, 0, 3, 0, 0, 0, 1, 0, side, 0, 0, 0, 0, 0, 0);
}

export const isJpeg = (bytes: Uint8Array): boolean => bytes[0] === 0xff && bytes[1] === SOI && bytes[2] === 0xff;

/** What begins as a picture and has none in it. What else it holds cannot be told apart. */
export class NoPicture extends Error {}

/** The same JPEG, PNG or WebP without what a camera or a program wrote beside the picture, and any other file as it is. */
export function withoutPlace(bytes: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer> {
  if (isJpeg(bytes)) return ofJpeg(bytes);
  if (says(bytes, 0, "\x89PNG\r\n\x1a\n")) return ofPng(bytes);
  return says(bytes, 0, "RIFF") && says(bytes, 8, "WEBP") ? ofWebp(bytes) : bytes;
}

/** Kinds of picture and film that a camera makes, for a file whose kind the browser does not know. */
const FROM_CAMERA = /\.(heic|heif|avif|tiff?|dng|cr[23w]|nef|nrw|arw|srf|sr2|orf|rw2|raf|pef|srw|raw|x3f|3fr|mov|mp4|m4v|3gp|mkv|avi|m2ts|mpe?g|wmv|insv)$/i;
/**
 * Whether a file may show where it was taken, when nothing was taken out of it: a HEIC, a TIFF, a camera's raw file and a film. Of a film that is
 * picture and sound and says nothing more than with what and when it was made, such as one of a screen, it is certain that it shows none.
 */
export function mayShowPlace(bytes: Uint8Array<ArrayBuffer>, name: string, type: string): boolean {
  if (withoutPlace(bytes) !== bytes || says(bytes, 0, "GIF8") || type === "image/svg+xml") return false;
  const isFilm = ["ftyp", "moov", "mdat", "wide", "free", "skip"].some((word) => says(bytes, 4, word));
  const isMatroska = says(bytes, 0, "\x1a\x45\xdf\xa3");
  // Some cameras give a film the ending that a text of TypeScript has.
  if (/\.m?ts$/i.test(name)) return (bytes[0] === 0x47 && bytes[188] === 0x47) || (bytes[4] === 0x47 && bytes[196] === 0x47);
  if (!isFilm && !isMatroska && !/^(image|video)\//.test(type) && !FROM_CAMERA.test(name) && !["II*\0", "MM\0*"].some((word) => says(bytes, 0, word))) return false;
  try {
    return !(isFilm ? isBareFilm(bytes) : isMatroska && isBareMatroska(bytes));
  } catch {
    // Somebody made it so that it cannot be read.
    return true;
  }
}

const has = (bytes: Uint8Array, word: string): boolean => {
  for (let at = bytes.indexOf(word.charCodeAt(0)); at >= 0; at = bytes.indexOf(word.charCodeAt(0), at + 1)) if (says(bytes, at, word)) return true;
  return false;
};
/** One with no tags, nothing attached and no words that run along has nowhere to say it. */
const isBareMatroska = (bytes: Uint8Array): boolean => !["\x12\x54\xc3\x67", "\x19\x41\xa4\x69", "S_TEXT", "D_WEBVTT"].some((word) => has(bytes, word));

/** The boxes that one part of a film has, by the names of their kinds; nothing when they do not fit into it. */
function boxesIn(bytes: Uint8Array): [kind: string, box: Uint8Array][] | undefined {
  const of = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const all: [string, Uint8Array][] = [];
  for (let at = 0; at < bytes.length; ) {
    if (at + 8 > bytes.length) return undefined;
    const kind = String.fromCharCode(...bytes.subarray(at + 4, at + 8));
    const said = of.getUint32(at);
    const [head, size] = said === 1 && at + 16 <= bytes.length ? [16, Number(of.getBigUint64(at + 8))] : [8, said === 0 ? bytes.length - at : said];
    if (size < head || at + size > bytes.length) return undefined;
    all.push([kind, bytes.subarray(at + head, at + size)]);
    at += size;
  }
  return all;
}
/** Each kind of box that says how a film is played, and nothing in words. */
const PLAYS = ["ftyp", "mdat", "mvhd", "tkhd", "edts", "tapt", "mdhd", "vmhd", "smhd", "dinf", "mvex", "iods", "stsd", "stts", "ctts", "cslg", "stsc", "stsz", "stz2", "stco", "co64", "stss", "stps", "sdtp", "sgpd", "sbgp"];
const HOLDS = ["moov", "trak", "mdia", "minf", "stbl", "udta"];
/** Room that is left free, where something can stand still that a program took out. */
const FREE = ["free", "skip", "wide"];
/** What a program or a camera says beside a film that is no place: with what it was made, when, and its name. */
const BESIDE = ["\xa9too", "\xa9swr", "\xa9day", "\xa9nam", "\xa9mak", "\xa9mod"];
const NAMES = ["software", "creationdate", "make", "model", "displayname", "title", "version"];

/** Whether a film's own list of what is said beside it has nothing but these: by such names, or by the keys that stand before it. */
function isBareList(bytes: Uint8Array): boolean {
  // In one kind of film four more bytes stand before the boxes.
  const all = boxesIn(bytes.subarray(bytes.subarray(0, 4).some((byte) => byte !== 0) ? 0 : 4));
  const keys = all?.find(([kind]) => kind === "keys")?.[1];
  return !!all?.every(([kind, box]) => {
    if (kind === "ilst") return !!keys || !!boxesIn(box)?.every(([kind]) => BESIDE.includes(kind));
    if (kind === "keys") return !!boxesIn(box.subarray(8))?.every(([, name]) => name.length < 100 && NAMES.some((one) => String.fromCharCode(...name) === `com.apple.quicktime.${one}`));
    return kind === "hdlr" || (kind === "free" && box.every((byte) => byte === 0));
  });
}
function isBareFilm(bytes: Uint8Array): boolean {
  const isBare = (bytes: Uint8Array): boolean =>
    !!boxesIn(bytes)?.every(([kind, box]) => {
      if (HOLDS.includes(kind)) return isBare(box);
      if (kind === "meta") return isBareList(box);
      // A track of anything else is one that a camera or a drone writes where it is.
      if (kind === "hdlr") return ["vide", "soun"].some((word) => says(box, 8, word)) || says(box, 4, "dhlr");
      if (FREE.includes(kind)) return box.every((byte) => byte === 0);
      return PLAYS.includes(kind) || BESIDE.includes(kind);
    });
  return !!boxesIn(bytes)?.some(([kind]) => kind === "moov") && isBare(bytes);
}
/** Whether it is one picture as an iPhone takes it: so its first box says, or what that is compatible with. */
export const isHeic = (bytes: Uint8Array): boolean => says(bytes, 4, "ftyp") && ["heic", "heix", "heim", "heis"].some((word) => has(bytes.subarray(8, Math.min(bytes[3]!, 128)), word));

function joined(parts: readonly Uint8Array[]): Uint8Array<ArrayBuffer> {
  const all = new Uint8Array(parts.reduce((sum, part) => sum + part.length, 0));
  let to = 0;
  for (const part of parts) {
    all.set(part, to);
    to += part.length;
  }
  return all;
}

/** What a PNG is drawn by. Everything else in one is words, or of a kind that nobody here knows. */
const PNG = ["IHDR", "PLTE", "IDAT", "IEND", "tRNS", "cHRM", "gAMA", "iCCP", "sBIT", "sRGB", "cICP", "mDCV", "cLLI", "bKGD", "hIST", "pHYs", "sPLT", "acTL", "fcTL", "fdAT"];
const WEBP = ["VP8X", "ICCP", "ANIM", "ANMF", "ALPH", "VP8 ", "VP8L"];

/** A part of a PNG, with its length before it and its sum behind it. */
function ofPart(kind: string, bytes: Uint8Array): Uint8Array {
  const all = new Uint8Array(12 + bytes.length);
  const of = new DataView(all.buffer);
  of.setUint32(0, bytes.length);
  all.set([...kind].map((letter) => letter.charCodeAt(0)), 4);
  all.set(bytes, 8);
  let sum = 0xffffffff;
  for (const byte of all.subarray(4, 8 + bytes.length)) {
    sum ^= byte;
    for (let nth = 0; nth < 8; nth++) sum = (sum >>> 1) ^ (sum & 1 ? 0xedb88320 : 0);
  }
  of.setUint32(8 + bytes.length, (sum ^ 0xffffffff) >>> 0);
  return all;
}

function ofPng(bytes: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer> {
  const of = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const kept: Uint8Array[] = [bytes.subarray(0, 8)];
  let isDrawn = false;
  // Behind the last part nothing is of the picture.
  for (let at = 8, isLast = false; at + 8 <= bytes.length && !isLast; ) {
    const end = at + 12 + of.getUint32(at);
    const is = (word: string) => says(bytes, at + 4, word);
    if (PNG.some(is)) kept.push(bytes.subarray(at, end));
    else if (is("eXIf")) {
      const side = sideIn(joined([Uint8Array.of(0x45, 0x78, 0x69, 0x66, 0, 0), bytes.subarray(at + 8, end - 4)]));
      if (side !== undefined && side > 1) kept.push(ofPart("eXIf", saysSide(side).subarray(10)));
    }
    isDrawn ||= is("IDAT");
    isLast = is("IEND");
    at = end;
  }
  if (!isDrawn) throw new NoPicture();
  return joined(kept);
}

function ofWebp(bytes: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer> {
  const of = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  const kept: Uint8Array[] = [bytes.slice(0, 12)];
  let isDrawn = false;
  const last = Math.min(bytes.length, 8 + of.getUint32(4, true));
  for (let at = 12; at + 8 <= last; ) {
    const size = of.getUint32(at + 4, true);
    const end = at + 8 + size + (size % 2);
    const part = bytes.slice(at, end);
    // Two bits of the first part say that what is taken out is there.
    if (says(part, 0, "VP8X")) part[8]! &= ~0x0c;
    if (WEBP.some((word) => says(part, 0, word))) kept.push(part);
    isDrawn ||= says(part, 0, "VP8 ") || says(part, 0, "VP8L") || says(part, 0, "ANMF");
    at = end;
  }
  if (!isDrawn) throw new NoPicture();
  const all = joined(kept);
  new DataView(all.buffer).setUint32(4, all.length - 8, true);
  return all;
}

function ofJpeg(bytes: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer> {
  const kept: Uint8Array[] = [bytes.subarray(0, 2)];
  let side: number | undefined;
  let at = 2;
  let isDrawn = false;
  while (at + 4 <= bytes.length) {
    const mark = bytes[at + 1]!;
    // A mark may have more than one of these before it. What else stands between two parts is of neither, and every browser passes over it.
    if (bytes[at] !== 0xff || mark === 0xff || mark === 0) {
      at++;
      continue;
    }
    if (mark === EOI) break;
    // These have no length behind them, and nothing to say outside of the picture's own bytes.
    if (mark === 0x01 || (mark >= 0xd0 && mark <= 0xd7)) {
      at += 2;
      continue;
    }
    // A picture in the picture: whose the parts behind it are, nobody can say.
    if (mark === SOI) throw new NoPicture();
    const end = at + 2 + ((bytes[at + 2]! << 8) | bytes[at + 3]!);
    const part = bytes.subarray(at + 4, end);
    if (mark === APP1) side ??= sideIn(part);
    const isDrawnBy = mark === APP0 ? says(part, 0, "JFIF") : mark === APP2 ? says(part, 0, "ICC_PROFILE") : mark === APP14 ? says(part, 0, "Adobe") : false;
    if (mark < APP0 || isDrawnBy) kept.push(bytes.subarray(at, end));
    at = end;
    if (mark !== SOS) continue;
    isDrawn = true;
    // The picture's own bytes, up to the next mark: behind one of these there is no mark but in between.
    const from = at;
    while (at < bytes.length && !(bytes[at] === 0xff && bytes[at + 1] !== 0 && !(bytes[at + 1]! >= 0xd0 && bytes[at + 1]! <= 0xd7) && bytes[at + 1] !== 0xff)) at++;
    kept.push(bytes.subarray(from, at));
  }
  if (!isDrawn) throw new NoPicture();
  // Behind the end some cameras put a second picture or a film, which can say it all again.
  kept.push(Uint8Array.of(0xff, EOI));
  if (side !== undefined && side > 1) kept.splice(1, 0, saysSide(side));
  return joined(kept);
}
