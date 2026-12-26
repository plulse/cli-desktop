// Shared by both windows.
const call = window.__TAURI__.core.invoke
const listen = window.__TAURI__.event.listen

/** Makes an element. Text always goes in as text, never as HTML, since notes can hold anything. */
function make(tag, props = {}, ...inside) {
  const e = Object.assign(document.createElement(tag), props)
  e.append(...inside)
  return e
}

/** Whether every word of the search is somewhere in a note or task. A whole tag, such as #work, finds only itself. */
const found = (item, query) => {
  const t = item.text.toLowerCase()
  return query.toLowerCase().split(/\s+/).every(w => (view.tags.includes(w) ? item.tags.includes(w) : t.includes(w)))
}

const mark = t => (t.done ? '[x]' : '[ ]')

function look(settings) {
  document.documentElement.style.fontSize = settings.size * 0.16 + 'px'
  document.documentElement.style.setProperty('--solid', 1 - settings.transparency / 100)
  document.documentElement.style.setProperty('--shade', 1 - settings.brightness / 100)
}

/** What was typed before, with the up and down keys. */
const past = { list: [], at: 0, add(q) { if (q && this.list.at(-1) !== q) this.list.push(q); this.at = this.list.length } }

/** The words of a note or task, with when it is due under them. */
const words = (item, text = item.text) => make('span', { className: 'text' }, (item.pinned ? '^ ' : '') + text,
  ...(item.due ? [make('span', { className: 'due' + (item.late ? ' late' : ''), textContent: item.due })] : []))

/** The user's own command for the keys that were pressed. */
function own(e) {
  const name = { ArrowUp: 'up', ArrowDown: 'down', ArrowLeft: 'left', ArrowRight: 'right', ' ': 'space' }[e.key] ?? e.key.toLowerCase()
  // With alt or shift held, a letter or number can come out as something else.
  const key = /^([a-z0-9]|f\d+|up|down|left|right|space|enter|home|end|insert|pageup|pagedown)$/.test(name) ? name : e.code.replace(/^(Key|Digit)/, '').toLowerCase()
  return view?.settings.shortcuts[[e.ctrlKey && 'ctrl', e.altKey && 'alt', e.shiftKey && 'shift', e.metaKey && 'super', key].filter(Boolean).join('+')]
}

/** Makes the window as tall as what is in it. One size at a time, since they could arrive in another order. */
let tall
let last
let sending = false
async function fit() {
  tall = Math.ceil(document.body.firstElementChild.getBoundingClientRect().height)
  if (sending) return
  sending = true
  while (last !== tall) await call('fit', { height: (last = tall) })
  sending = false
}
