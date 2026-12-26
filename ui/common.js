// Shared by both windows.
const call = window.__TAURI__.core.invoke
const listen = window.__TAURI__.event.listen

/** Makes an element. Text always goes in as text, never as HTML, since notes can hold anything. */
function make(tag, props = {}, ...inside) {
  const e = Object.assign(document.createElement(tag), props)
  e.append(...inside)
  return e
}

/** Whether every word of the search is somewhere in the text. */
const found = (text, query) => {
  const t = text.toLowerCase()
  return query.toLowerCase().split(/\s+/).every(w => t.includes(w))
}

const mark = t => (t.done ? '[x]' : '[ ]')

function look(settings) {
  document.documentElement.style.fontSize = settings.size * 0.16 + 'px'
  document.documentElement.style.setProperty('--solid', 1 - settings.transparency / 100)
}

/** What was typed before, with the up and down keys. */
const past = { list: [], at: 0, add(q) { if (q && this.list.at(-1) !== q) this.list.push(q); this.at = this.list.length } }

const REPEATS = 'That task repeats, and only the phone can tick it for now.'
