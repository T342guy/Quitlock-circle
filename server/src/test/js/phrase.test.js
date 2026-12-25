// Recovery phrases must be the ones QuitLock's desktop app makes and reads.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { test } from 'node:test'
import { phraseOf, seedFrom } from '../../main/resources/web/phrase.js'
import { WORDS } from '../../main/resources/web/words.js'

test('the word list is BIP-39 English', () => {
  assert.equal(WORDS.length, 2048)
  // The checksum of english.txt in the BIP-39 repository.
  const file = WORDS.join('\n') + '\n'
  assert.equal(createHash('sha256').update(file).digest('hex'), '2f5eed53a4727b4bf8880d8f3f199efc90e58503646d9ff8eff3a2ed3b24dbda')
})

test('the phrase encodes the seed itself', async () => {
  // The same cases as desktop/core/src/phrase.rs.
  assert.equal((await phraseOf(new Uint8Array(32))).join(' '), 'abandon '.repeat(23) + 'art')
  assert.equal((await phraseOf(new Uint8Array(32).fill(255))).join(' '), 'zoo '.repeat(23) + 'vote')
})

test('a phrase brings back the same seed', async () => {
  for (let i = 0; i < 200; i++) {
    const seed = crypto.getRandomValues(new Uint8Array(32))
    const words = await phraseOf(seed)
    assert.equal(words.length, 24)
    assert.deepEqual(await seedFrom(`  ${words.join('   ').toUpperCase()}\n`), seed)
  }
})

test('mistakes are named', async () => {
  const words = await phraseOf(new Uint8Array(32).fill(7))
  await assert.rejects(seedFrom(words.slice(1).join(' ')), /has 24 words. This has 23/)
  await assert.rejects(seedFrom(words.with(4, 'notaword').join(' ')), /Word 5 is not/)
  await assert.rejects(seedFrom([words[1], words[0], ...words.slice(2)].join(' ')), /do not check out/)
})
