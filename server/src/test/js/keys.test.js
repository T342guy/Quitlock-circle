// What the browser signs must be what QuitLock verifies: the shared vectors.
import assert from 'node:assert/strict'
import { createHash } from 'node:crypto'
import { readFileSync } from 'node:fs'
import { test } from 'node:test'
import { fromHex, keyFrom, proveKey, signBundle, supported, toHex } from '../../main/resources/web/keys.js'

const folder = `${process.env.QUITLOCK_DIR ?? '../Quitlock'}/protocol/vectors`
const vectors = name => JSON.parse(readFileSync(`${folder}/${name}.json`, 'utf8'))

/** The published seed of a test key (protocol/vectors/README.md in Quitlock). */
const seedOf = name => new Uint8Array(createHash('sha256').update(`quitlock test vector key: ${name}`).digest())

/** A bundle's payload and signatures, as hex. */
function parts(bundle) {
  const bytes = Buffer.from(bundle, 'hex')
  const end = 8 + bytes.readUInt32BE(4)
  const signatures = Array.from({ length: bytes[end] }, (_, i) => {
    const at = end + 1 + i * 96
    return { keyId: bytes.toString('hex', at, at + 32), signature: bytes.toString('hex', at + 32, at + 96) }
  })
  return { payload: bytes.toString('hex', 8, end), signatures }
}

test('keys match the shared vectors', async () => {
  const { keys } = vectors('keys')
  assert.ok(keys.length > 0)
  for (const { name, public_key: publicKey } of keys) assert.equal((await keyFrom(seedOf(name))).publicKey, publicKey)
})

test('signatures match the shared vectors', async () => {
  // keys.json, and the numbered keys of the vector with the most signatures.
  const names = [...vectors('keys').keys.map(key => key.name), ...Array.from({ length: 10 }, (_, i) => [`owner-${i}`, `partner-${i}`]).flat()]
  const keys = new Map()
  for (const name of names) {
    const { publicKey, sign } = await keyFrom(seedOf(name))
    keys.set(createHash('sha256').update(fromHex(publicKey)).digest('hex'), sign)
  }
  let checked = 0
  for (const vector of vectors('bundles').vectors) {
    // Only bundles that are whole and signed as they should be.
    if (vector.expect.result !== 'accept') continue
    const { payload, signatures } = parts(vector.bundle_hex)
    for (const { keyId, signature } of signatures) {
      assert.ok(keys.has(keyId), `${vector.name} has a key this test does not know`)
      assert.equal(await signBundle(keys.get(keyId), payload), signature, vector.name)
      checked++
    }
  }
  assert.ok(checked > 20, `only ${checked} signatures checked`)
})

test('the stored key signs but cannot be read out', async () => {
  const { sign } = await keyFrom(new Uint8Array(32).fill(3))
  assert.equal(sign.extractable, false)
  await assert.rejects(crypto.subtle.exportKey('pkcs8', sign))
  await assert.rejects(crypto.subtle.exportKey('jwk', sign))
})

test('a proof of a key is no signature over a bundle', async () => {
  const { sign } = await keyFrom(new Uint8Array(32).fill(3))
  assert.notEqual(await proveKey(sign, 'abc'), await signBundle(sign, toHex(new TextEncoder().encode('abc'))))
})

test('hex is read strictly', () => {
  assert.deepEqual(fromHex('00ff'), Uint8Array.of(0, 255))
  assert.throws(() => fromHex('0'))
  assert.throws(() => fromHex('zz'))
})

test('without a secure page there is no key', async () => assert.equal(await supported(), false))
