// What a page does beyond plain HTML: the reader's own times, countdowns,
// signing, and looking after a leader's key. Everything else works without it.
import * as keys from './keys.js'
import { phraseOf, seedFrom } from './phrase.js'

const $ = id => document.getElementById(id)
const show = (element, on = true) => { element.hidden = !on }

function problem(element, text) {
  element.textContent = text
  show(element, Boolean(text))
}

// Times. The page is written in UTC.

const full = new Intl.DateTimeFormat(undefined, { dateStyle: 'medium', timeStyle: 'short' })
for (const time of document.querySelectorAll('time[data-show]')) {
  const at = new Date(time.dateTime)
  // A phone with a wild clock reports a time no browser can show. Its page stays as it was written.
  if (Number.isNaN(at.getTime())) continue
  const local = full.format(at)
  if (time.dataset.show === 'time') time.textContent = local
  else time.title = local
}

// Countdowns. The server says how long is left, so this computer's clock may be wrong.

for (const ring of document.querySelectorAll('.ring')) {
  const { left, total } = ring.dataset
  const clock = ring.querySelector('.clock')
  const passed = ring.querySelector('.passed')
  const opened = performance.now()
  const move = () => {
    const now = Math.max(0, left - (performance.now() - opened))
    const seconds = Math.ceil(now / 1000)
    const parts = [seconds / 3600, seconds / 60 % 60, seconds % 60]
    clock.textContent = parts.map(part => String(Math.floor(part)).padStart(2, '0')).join(':')
    passed.setAttribute('stroke-dasharray', `${1 - Math.min(1, now / Math.max(1, total))} 1`)
    if (!now) clearInterval(every)
  }
  const every = setInterval(move, 1000)
}

// Signing. The form holds the exact bytes that were shown; the key signs them here.

for (const form of document.querySelectorAll('form.signs')) {
  const said = form.querySelector('.problem')
  form.addEventListener('submit', async event => {
    event.preventDefault()
    const button = event.submitter ?? form.querySelector('button.held')
    button.disabled = true
    problem(said, '')
    try {
      const key = await keys.load(form.dataset.key)
      if (!key) {
        problem(said, 'This browser does not have your key. ')
        const link = document.createElement('a')
        link.href = '/account/key'
        link.textContent = 'Bring it here with your recovery phrase'
        said.append(link)
        return
      }
      form.elements.signature.value = await keys.signBundle(key, form.elements.payload.value)
      form.submit()
    } catch (error) {
      problem(said, `This browser could not sign: ${error.message}`)
    } finally {
      button.disabled = false
    }
  })
}

// The key page.

/** Three different places in the phrase, in order, to check what was written down. */
function threePlaces() {
  const places = new Set()
  while (places.size < 3) places.add(crypto.getRandomValues(new Uint8Array(1))[0] % 24)
  return [...places].sort((a, b) => a - b)
}

async function keyPage(page) {
  if (!await keys.supported()) {
    show($('unsupported'))
    for (const button of page.querySelectorAll('button')) button.disabled = true
    if (page.dataset.key) show($('key-restore'))
    return
  }
  const registered = page.dataset.key

  if (registered) {
    const here = Boolean(await keys.load(registered))
    show($('key-here'), here)
    show($('key-restore'), !here)

    $('key-forget').addEventListener('click', async () => {
      await keys.forget(registered)
      location.reload()
    })

    $('key-bring').addEventListener('click', async () => {
      const said = $('restore-problem')
      problem(said, '')
      try {
        const key = await keys.keyFrom(await seedFrom($('phrase').value))
        if (key.publicKey !== registered) {
          problem(said, 'These words are a key, but not the one the group knows for you.')
          return
        }
        await keys.save(key)
        $('phrase').value = ''
        location.reload()
      } catch (error) {
        problem(said, error.message)
      }
    })
  }

  let words, key, places

  $('key-new').addEventListener('click', async () => {
    const seed = keys.newSeed()
    words = await phraseOf(seed)
    key = await keys.keyFrom(seed)
    seed.fill(0)
    $('words').replaceChildren(...words.map(word => {
      const item = document.createElement('li')
      item.textContent = word
      return item
    }))
    show($('key-new'), false)
    show($('key-words'))
    $('key-words').scrollIntoView()
  })

  $('key-written').addEventListener('click', () => {
    places = threePlaces()
    places.forEach((place, i) => {
      const input = $(`check-${i}`)
      input.value = ''
      input.labels[0].textContent = `Word ${place + 1}`
    })
    problem($('check-problem'), '')
    show($('key-words'), false)
    show($('key-check'))
    $('check-0').focus()
  })

  $('key-again').addEventListener('click', () => {
    show($('key-check'), false)
    show($('key-words'))
  })

  $('key-form').addEventListener('submit', async event => {
    event.preventDefault()
    const form = event.target
    const wrong = places.filter((place, i) => $(`check-${i}`).value.trim().toLowerCase() !== words[place])
    if (wrong.length) {
      problem($('check-problem'), `Word ${wrong[0] + 1} is not the one shown. Check your paper.`)
      return
    }
    try {
      await keys.save(key)
      // Read back what was stored: if the browser did not keep it, nobody should be told it did.
      const kept = await keys.load(key.publicKey)
      form.elements.public_key.value = key.publicKey
      form.elements.proof.value = await keys.proveKey(kept, page.dataset.proof)
      form.submit()
    } catch (error) {
      problem($('check-problem'), `This browser could not keep the key: ${error.message}`)
    }
  })
}

if ($('key')) keyPage($('key'))
