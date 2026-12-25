// A leader's key: Ed25519 through WebCrypto. The browser stores it as a key
// that cannot be read out again, only signed with. It never goes to the server.

/** What a leader signs for a phone. It must match QuitLock's core (Signatures.kt). */
const BUNDLE = 'QuitLock bundle v1\0'
/** What proves to the server that this browser can sign with a key. */
const PROOF = 'QuitLock circle key v1\0'

/** The fixed start of a PKCS #8 file that holds an Ed25519 seed. */
const PKCS8 = [0x30, 0x2e, 0x02, 0x01, 0x00, 0x30, 0x05, 0x06, 0x03, 0x2b, 0x65, 0x70, 0x04, 0x22, 0x04, 0x20]

export const toHex = bytes => Array.from(new Uint8Array(bytes), b => b.toString(16).padStart(2, '0')).join('')

export function fromHex(hex) {
  if (!/^([0-9a-f]{2})*$/.test(hex)) throw new Error('not hex')
  return Uint8Array.from(hex.match(/../g) ?? [], pair => parseInt(pair, 16))
}

/** The key of `seed`: { publicKey: hex, sign: a key that can only sign }. */
export async function keyFrom(seed) {
  const file = Uint8Array.from([...PKCS8, ...seed])
  // The public half can only be read from a key that may be exported, so one is made and dropped.
  const readable = await crypto.subtle.importKey('pkcs8', file, 'Ed25519', true, ['sign'])
  const { x } = await crypto.subtle.exportKey('jwk', readable)
  const base64 = x.replaceAll('-', '+').replaceAll('_', '/')
  const publicKey = toHex(Uint8Array.from(atob(base64), c => c.charCodeAt(0)))
  const sign = await crypto.subtle.importKey('pkcs8', file, 'Ed25519', false, ['sign'])
  file.fill(0)
  return { publicKey, sign }
}

export const newSeed = () => crypto.getRandomValues(new Uint8Array(32))

async function signed(key, prefix, message) {
  const start = new TextEncoder().encode(prefix)
  const all = new Uint8Array(start.length + message.length)
  all.set(start)
  all.set(message, start.length)
  return toHex(await crypto.subtle.sign('Ed25519', key, all))
}

/** The signature over a bundle's payload, given and returned as hex. */
export const signBundle = (key, payloadHex) => signed(key, BUNDLE, fromHex(payloadHex))

/** Shows the server that this browser holds the key. `words` name the server and the account. */
export const proveKey = (key, words) => signed(key, PROOF, new TextEncoder().encode(words))

// Storage: one object store, from public key to signing key.

function open() {
  return new Promise((resolve, reject) => {
    const request = indexedDB.open('quitlock-circle', 1)
    request.onupgradeneeded = () => request.result.createObjectStore('keys')
    request.onsuccess = () => resolve(request.result)
    request.onerror = () => reject(request.error)
  })
}

async function store(mode, use) {
  const db = await open()
  try {
    return await new Promise((resolve, reject) => {
      const tx = db.transaction('keys', mode)
      const request = use(tx.objectStore('keys'))
      tx.oncomplete = () => resolve(request.result)
      tx.onerror = tx.onabort = () => reject(tx.error)
    })
  } finally {
    db.close()
  }
}

export const load = publicKey => store('readonly', keys => keys.get(publicKey))
export const save = ({ publicKey, sign }) => store('readwrite', keys => keys.put(sign, publicKey))
export const forget = publicKey => store('readwrite', keys => keys.delete(publicKey))

/** Whether this browser can make and keep a key at all. */
export async function supported() {
  if (!globalThis.isSecureContext || !globalThis.crypto?.subtle || !globalThis.indexedDB) return false
  try {
    await crypto.subtle.generateKey('Ed25519', false, ['sign', 'verify'])
    return true
  } catch {
    return false
  }
}
