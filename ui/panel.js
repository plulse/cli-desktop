const MOST = 15
let view
let timer

let latest = 0
async function draw() {
  const mine = ++latest
  const v = await call('view')
  if (mine !== latest) return // a newer one is on its way
  view = v
  look(view.settings)
  const l = view.tasks.filter(t => !t.done)
  const list = document.getElementById('list')
  list.replaceChildren(...l.slice(0, MOST).map(t => {
    const r = make('div', { className: 'row' }, make('span', { textContent: mark(t) }), words(t, t.text.split('\n')[0]))
    r.onclick = () => tick(t)
    return r
  }))
  if (l.length > MOST) list.append(make('div', { className: 'empty', textContent: `and ${l.length - MOST} more` }))
  if (!l.length) list.append(make('div', { className: 'empty', textContent: 'Nothing to do.' }))
  fit()
}

/** It goes from the list at once, so there is a while to take that back. */
async function tick(t) {
  const did = await call('change', { what: 'tick', id: t.id, text: '' })
  say(did.text || `done: ${t.text.split('\n')[0]}`, make('button', { textContent: 'undo', onclick: async () => { await call('run', { q: 'undo' }); say() } }))
  clearTimeout(timer)
  timer = setTimeout(say, 8000)
}
function say(text, ...more) {
  document.getElementById('said').replaceChildren(...(typeof text === 'string' ? [make('span', { className: 'text', textContent: text }), ...more] : []))
  draw()
}

document.getElementById('title').onclick = () => call('show_main', { show: '' })
listen('changed', draw)
draw()
