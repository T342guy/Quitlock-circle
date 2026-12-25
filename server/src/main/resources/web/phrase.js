// Recovery phrases, in the same form as QuitLock's desktop app (its
// desktop/core/src/phrase.rs): the key's 32-byte seed as 24 words of the
// BIP-39 English list with BIP-39's checksum. BIP-39's own seed derivation is
// not used. The words encode the seed itself.
import { WORDS } from './words.js'

const COUNT = 24

/** The checksum byte of a 32-byte seed. */
async function checksum(seed) {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', seed))[0]
}

/** The 24 words of `seed` (a Uint8Array of 32 bytes). */
export async function phraseOf(seed) {
  if (seed.length !== 32) throw new Error('a seed has 32 bytes')
  const bytes = [...seed, await checksum(seed)] // 264 bits: 24 words of 11.
  return Array.from({ length: COUNT }, (_, word) => {
    let index = 0
    for (let bit = word * 11; bit < word * 11 + 11; bit++) index = index * 2 + ((bytes[bit >> 3] >> (7 - (bit & 7))) & 1)
    return WORDS[index]
  })
}

/** The seed that `text` encodes. Case and spacing do not matter. Throws an Error whose message is for the person. */
export async function seedFrom(text) {
  const words = text.toLowerCase().split(/\s+/).filter(Boolean)
  if (words.length !== COUNT) throw new Error(`A recovery phrase has ${COUNT} words. This has ${words.length}.`)
  const bytes = new Uint8Array(33)
  words.forEach((word, at) => {
    const index = WORDS.indexOf(word)
    if (index < 0) throw new Error(`Word ${at + 1} is not a recovery phrase word. Check its spelling.`)
    for (let i = 0; i < 11; i++) {
      const bit = at * 11 + i
      if ((index >> (10 - i)) & 1) bytes[bit >> 3] |= 1 << (7 - (bit & 7))
    }
  })
  const seed = bytes.slice(0, 32)
  if (bytes[32] !== await checksum(seed)) {
    throw new Error('The words do not check out. One of them is wrong, or two are in the wrong order.')
  }
  return seed
}
