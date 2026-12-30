// Takes out of a JPEG what a camera wrote beside the picture: where and when it was taken, with what, and a small picture of its own.
//
// The picture itself is not touched. What stays is what a browser draws it by: its colours, and which side is up.

const [SOI, EOI, SOS, APP0, APP1, APP2, APP14, APP15, COM] = [0xd8, 0xd9, 0xda, 0xe0, 0xe1, 0xe2, 0xee, 0xef, 0xfe];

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

/** What begins as a JPEG and has no picture in it. What else it holds cannot be told apart. */
export class NoPicture extends Error {}

/** The same JPEG without what the camera wrote beside it, and any other file as it is. */
export function withoutPlace(bytes: Uint8Array<ArrayBuffer>): Uint8Array<ArrayBuffer> {
  if (!isJpeg(bytes)) return bytes;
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
    if ((mark < APP0 || mark > APP15 || isDrawnBy) && mark !== COM) kept.push(bytes.subarray(at, end));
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
  const all = new Uint8Array(kept.reduce((sum, part) => sum + part.length, 0));
  let to = 0;
  for (const part of kept) {
    all.set(part, to);
    to += part.length;
  }
  return all;
}
