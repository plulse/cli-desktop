const prompt = document.getElementById('in')
const out = document.getElementById('out')
let view
let hits = []
let picked = -1
let said = null
let turn = 0

const fit = () => call('fit_quick', { height: Math.ceil(document.getElementById('quick').getBoundingClientRect().height) })
const close = () => { turn++; call('hide_quick') }

function draw() {
  out.replaceChildren()
  if (said) out.append(make('div', { className: 'answer' + (said.warn ? ' warn' : ''), textContent: said.text }))
  hits.forEach((h, i) => {
    const r = make('div', { className: 'row' + (h.done ? ' done' : '') + (i === picked ? ' on' : '') }, make('span', { textContent: h.kind === 'tasks' ? mark(h) : '  -' }), make('span', { className: 'text', textContent: h.text.split('\n')[0] }))
    r.onclick = () => { picked = i; pick() }
    out.append(r)
  })
  const hint = said?.answer ? 'enter: keep the answer   ctrl+c: copy it' : hits.length ? 'down: choose   enter: tick a task' : ''
  if (hint) out.append(make('div', { className: 'hint', textContent: hint }))
  fit()
}

async function look_up() {
  const mine = ++turn
  const q = prompt.value
  const [answer, words] = await Promise.all([call('preview', { q }), call('searched', { q })])
  if (mine !== turn) return
  said = answer ? { text: answer, answer: true } : null
  picked = -1
  hits = words ? ['tasks', 'notes'].flatMap(kind => view[kind].filter(t => found(t.text, words)).map(t => ({ ...t, kind }))).slice(0, 6) : []
  draw()
}
prompt.oninput = look_up

async function pick() {
  const h = hits[picked]
  if (h.kind === 'notes') { call('show_main', { show: '' }); return close() }
  const did = await call('change', { what: 'tick', id: h.id, text: '' })
  view = await call('view')
  await look_up()
  if (!did) { said = { text: REPEATS, warn: true }; draw() }
}

async function enter() {
  if (picked >= 0) return pick()
  const q = prompt.value.trim()
  if (!q) return close()
  const r = await call('run', { q })
  if (r.show === 'find') {
    if (hits.length) { picked = 0; return draw() }
    said = { text: `Not found: ${q}. Try help.`, warn: true }
    return draw()
  }
  past.add(q)
  if (r.show && r.show !== 'help') { call('show_main', { show: r.show }); return close() }
  const mine = ++turn
  prompt.value = ''
  hits = []
  said = r
  view = await call('view')
  draw()
  // Long enough to see that it worked. Typing more keeps it open.
  if (r.done) setTimeout(() => { if (mine === turn) close() }, 900)
}

document.onkeydown = async e => {
  const done = () => e.preventDefault()
  if (e.key === 'Escape') { done(); close() }
  else if (e.key === 'Enter' && !e.isComposing) { done(); enter() }
  else if (e.key === 'ArrowDown') { done(); if (hits.length) { picked = Math.min(picked + 1, hits.length - 1); draw() } }
  else if (e.key === 'ArrowUp') {
    done()
    if (picked >= 0) { picked--; draw() } else if (past.at > 0) { prompt.value = past.list[--past.at]; look_up() }
  } else if (e.key === 'c' && e.ctrlKey && said?.answer && prompt.selectionStart === prompt.selectionEnd) {
    done()
    try { await navigator.clipboard.writeText(said.text.replace(/^= /, '')); close() } catch { said = { text: 'That could not be copied.', warn: true }; draw() }
  }
}

async function opened() {
  turn++
  prompt.value = ''
  hits = []
  picked = -1
  said = null
  view = await call('view')
  look(view.settings)
  draw()
  prompt.focus()
}
listen('opened', opened)
listen('changed', async () => { view = await call('view'); look(view.settings) })
opened()
