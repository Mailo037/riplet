export interface Correction { phrase: string; replacement: string }

const word = /^[\p{L}\p{M}][\p{L}\p{M}'’-]{1,63}$/u;
const letter = /[\p{L}\p{M}'’-]/u;

// Compare a burst of keystrokes as one edit. Only suggest a complete word
// changed in place. Ignore new writing, sentences, addresses and links.
export function detectCorrection(before: string, after: string): Correction | null {
  if (!before || !after || before === after || after.startsWith(before)) return null;
  let start = 0;
  while (before[start] === after[start]) start++;
  let oldEnd = before.length;
  let newEnd = after.length;
  while (oldEnd > start && newEnd > start && before[oldEnd - 1] === after[newEnd - 1]) {
    oldEnd--;
    newEnd--;
  }
  while (start && letter.test(before[start - 1])) start--;
  while (oldEnd < before.length && letter.test(before[oldEnd])) {
    oldEnd++;
    newEnd++;
  }
  const phrase = before.slice(start, oldEnd);
  const replacement = after.slice(start, newEnd);
  if (!word.test(phrase) || !word.test(replacement)) return null;
  const context = before.slice(Math.max(start - 256, 0), start).split(/\s/u).pop()! +
    before.slice(oldEnd, oldEnd + 256).split(/\s/u)[0];
  if (/[@/\\:=#_\d]/u.test(context)) return null;
  return { phrase, replacement };
}
