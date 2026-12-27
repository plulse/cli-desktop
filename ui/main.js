const $ = id => document.getElementById(id)
const prompt = $('in')
const columns = document.querySelectorAll('.column')
let view
let editing = null // the id of the note or task being changed
let part = 'edit' // what is being changed: edit for its words, or due
let after = null // the row to go to once the list is drawn again
let latest = 0

// ---- the boxes

const boxes = {}
for (const name of ['tasks', 'notes', 'clock', 'answers']) {
  const count = make('span')
  const inside = make('div', name === 'clock' ? { className: 'clock' } : { className: 'list' })
  boxes[name] = { inside, count, box: make('div', { className: 'box ' + { tasks: 'grow', notes: 'grow', clock: 'clocks', answers: 'answers' }[name] }, make('div', { className: 'title' }, make('span', { textContent: name }), make('i'), count), inside) }
}
const time = make('div', { id: 'time' })
const date = make('div', { className: 'dim' })
const timer = make('div', { id: 'timer', hidden: true, title: 'click to turn it off', onclick: async () => { show(await call('run', { q: 'timer off' })); refresh() } })
boxes.clock.inside.append(time, date, timer)

function clock() {
  const d = new Date()
  time.textContent = d.toTimeString().slice(0, 5)
  date.textContent = d.toLocaleDateString('en-AU', { weekday: 'short', day: 'numeric', month: 'short' }).replace(/[.,]/g, '').toLowerCase()
  const left = Math.ceil(((view?.settings.timer ?? 0) - Date.now()) / 1000)
  timer.hidden = !view?.settings.timer
  timer.className = left > 0 ? '' : 'warn'
  timer.textContent = left > 0 ? `timer ${Math.floor(left / 60)}:${String(left % 60).padStart(2, '0')}` : 'timer done'
}

let shown = 0
async function background() {
  const { background: kind, picture } = view.settings
  const on = kind !== 'black'
  $('back').hidden = !on
  $('back').className = kind
  $('main').className = on ? 'over' + (view.settings.brightness > 40 ? ' bright' : '') : ''
  if (on && shown !== picture) {
    shown = picture
    $('back').firstElementChild.src = await call('background') ?? ''
  }
}

function row(item, kind, n) {
  const r = make('div', { className: 'row' + (item.done ? ' done' : ''), tabIndex: -1 })
  r.dataset.id = item.id
  r.dataset.kind = kind
  if (editing === item.id) {
    const due = part === 'due'
    const hint = item.repeats ? 'move just this one, or none' : 'fri 2pm, every fri, 3 times a week'
    const t = make('textarea', { value: due ? '' : item.text, rows: 1, spellcheck: false, placeholder: due ? hint : '', ariaLabel: due ? 'when it is due' : 'change it' })
    const fit = () => { t.style.height = 0; t.style.height = t.scrollHeight + 'px' }
    t.oninput = fit
    t.onkeydown = e => {
      e.stopPropagation()
      if (e.key === 'Enter' && (due || !e.shiftKey)) { e.preventDefault(); finish(item.id, t.value) }
      else if (e.key === 'Escape') finish(item.id, null)
    }
    // Switching to another program is not the end of it, but clicking elsewhere here is.
    t.onblur = () => setTimeout(() => { if (editing === item.id && document.hasFocus() && document.activeElement !== t) finish(item.id, due ? null : t.value) })
    r.append(make('span', { textContent: kind === 'tasks' ? mark(item) : `${n}.` }), make('div', { className: 'text' }, ...(due ? [make('div', { textContent: item.text })] : []), t))
    setTimeout(() => { fit(); t.focus(); t.setSelectionRange(t.value.length, t.value.length) })
    return r
  }
  r.append(make('span', { textContent: kind === 'tasks' ? mark(item) : `${n}.` }), words(item),
    make('div', { className: 'tools' }, ...[...(kind === 'tasks' ? [['due', 'due', () => edit(item.id, 'due')]] : []), [item.pinned ? 'unpin' : 'pin', 'pin', () => act(r, 'pin')], ['x', 'delete', () => act(r, 'delete')]]
      .map(([textContent, ariaLabel, f]) => make('button', { textContent, ariaLabel, tabIndex: -1, onclick: e => { e.stopPropagation(); f() } }))))
  r.onclick = () => (kind === 'tasks' ? act(r, 'tick') : edit(item.id))
  r.oncontextmenu = e => { e.preventDefault(); edit(item.id) }
  return r
}

function draw() {
  if (!view) return
  look(view.settings)
  background()
  clock()
  view.settings.columns.forEach((names, i) => {
    const want = names.map(n => boxes[n].box)
    if (want.length !== columns[i].children.length || want.some((b, k) => columns[i].children[k] !== b)) columns[i].replaceChildren(...want)
  })
  status()
  if (editing) return // a change from the phone must not take away what is being typed

  const q = searching()
  $('tags').hidden = !view.tags.length
  $('tags').replaceChildren(...view.tags.map(t => make('button', { textContent: t, tabIndex: -1, className: q.toLowerCase() === t ? 'on' : '', onclick: () => { prompt.value = q.toLowerCase() === t ? '' : t; prompt.focus(); prompt.oninput() } })))
  const at = document.activeElement?.closest?.('.row')
  const keep = after ?? (at && { id: at.dataset.id, kind: at.dataset.kind, n: [...at.parentElement.children].indexOf(at) })
  after = null
  for (const kind of ['tasks', 'notes']) {
    const all = view[kind]
    const l = all.map((t, i) => [t, i + 1]).filter(([t]) => !q || found(t, q))
    const inside = boxes[kind].inside
    const top = inside.scrollTop
    inside.replaceChildren(...l.map(([t, n]) => row(t, kind, n)))
    if (!l.length) inside.append(make('div', { className: 'empty', textContent: all.length ? 'Nothing found.' : kind === 'tasks' ? 'Nothing to do.' : 'No notes yet.' }))
    inside.scrollTop = top
    const open = all.filter(t => !t.done).length
    boxes[kind].count.textContent = q && all.length ? `${l.length} of ${all.length}` : kind === 'tasks' && open ? `${open} to do` : ''
  }
  boxes.answers.inside.replaceChildren(...view.answers.map(([a, b]) => {
    const r = make('div', { className: 'row', tabIndex: -1 }, make('span', { className: 'text dim', textContent: a }), make('span', { textContent: b }))
    r.onclick = () => copy(b)
    r.dataset.kind = 'answers'
    r.dataset.copy = b
    return r
  }))
  if (!view.answers.length) boxes.answers.inside.append(make('div', { className: 'empty', textContent: 'Try 2400/3 or 25.4mm in.' }))
  if (keep) {
    const l = rows(keep.kind)
    const r = l.find(r => keep.id && r.dataset.id === keep.id) ?? l[Math.min(keep.n, l.length - 1)]
    r ? r.focus() : prompt.focus()
  }
  pick()
}

/** Marks the row or button that has the keyboard. WebKit's own :focus can be missing after a redraw. */
function pick() {
  const at = document.activeElement?.closest?.('.row, .button')
  document.querySelectorAll('.on').forEach(r => r !== at && r.classList.remove('on'))
  at?.classList.add('on')
}

function status() {
  const s = $('status')
  const at = view.saved && new Date(view.saved)
  s.textContent = (view.update ? `${view.update}   ` : '') + view.status + (at ? `, checked ${at.toLocaleDateString('en-AU', { weekday: 'short' }).toLowerCase()} ${at.toTimeString().slice(0, 5)}` : '')
  s.className = view.warn ? 'warn' : ''
  const ticked = view.tasks.some(t => t.over)
  const at_row = document.activeElement?.closest?.('.row')
  $('keys').textContent = !$('options').hidden ? 'tab: next   esc: back'
    : editing ? (part === 'due' ? 'enter: save   esc: cancel' : 'enter: save   shift+enter: new line   esc: cancel')
    : at_row?.dataset.kind === 'answers' ? 'enter: copy   /: prompt'
    : at_row ? (at_row.dataset.kind === 'tasks' ? 'space: tick   d: due   ' : '') + 'e: edit   p: pin   ctrl+up: move   del: delete' + (ticked && at_row.dataset.kind === 'tasks' ? '   c: clear ticked' : '')
      : 'tab: next box   ctrl+z: undo   ctrl+,: options'
}

async function refresh() {
  const mine = ++latest
  const v = await call('view')
  if (mine !== latest) return // a newer one is on its way
  view = v
  draw()
}

// ---- changing things

/** A row stays picked by its place in the list, so that several can be done one after another. */
async function act(r, what) {
  const { id, kind } = r.dataset
  after = { n: rows(kind).indexOf(r), kind, id: ['pin', 'up', 'down'].includes(what) ? id : undefined }
  tell('')
  const did = await call('change', { what, id, text: '' })
  await refresh()
  if (did.text) tell(did.text, !did.done)
}

function edit(id, what = 'edit') {
  if (editing) return
  part = what
  const r = document.querySelector(`.row[data-id="${CSS.escape(id)}"]`)
  const n = view[r.dataset.kind].findIndex(t => t.id === id)
  editing = id
  r.replaceWith(row(view[r.dataset.kind][n], r.dataset.kind, n + 1))
}

async function finish(id, text) {
  tell('')
  if (text !== null) {
    const did = await call('change', { what: part, id, text })
    if (!did.done && did.text) return tell(did.text, true) // still open, to put it right
  }
  editing = null
  const kind = view.tasks.some(t => t.id === id) ? 'tasks' : 'notes'
  after = { id, kind, n: 0 }
  await refresh()
}

async function undo() { show(await call('run', { q: 'undo' })); await refresh() }

async function copy(s) {
  try { await navigator.clipboard.writeText(s); tell(`copied ${s}`) } catch { tell('That could not be copied.', true) }
}

// ---- the prompt

/** What to look for, or nothing if a command or a sum is being typed. */
let query = ''
const searching = () => query

function tell(s, warn = false) { $('reply').textContent = s; $('reply').className = warn ? 'warn' : '' }

let typing = 0
prompt.oninput = async () => {
  const mine = ++typing
  const q = prompt.value
  const [answer, kind] = await Promise.all([call('preview', { q }), call('searched', { q })])
  if (mine !== typing) return
  query = kind ?? ''
  tell(answer?.[0] ?? '')
  options(false)
  draw()
}

function show(r) {
  if (r.show === 'find') return
  tell(r.text, r.warn)
  options(r.show === 'options')
  if (r.show === 'tasks' || r.show === 'notes') go(r.show)
}

async function enter() {
  const q = prompt.value.trim()
  if (!q) return
  const r = await call('run', { q })
  if (r.show === 'find') {
    const hit = [...rows('tasks'), ...rows('notes')][0]
    hit ? hit.focus() : tell(`Not found: ${q}. Try help.`, true)
    return
  }
  past.add(q)
  clear()
  show(r)
  await refresh()
}

function clear() { typing++; prompt.value = ''; query = '' }

// ---- keys

const rows = kind => [...boxes[kind].inside.querySelectorAll('.row')]
/** The boxes with something to pick in them, in the order they are shown. */
const stops = () => view.settings.columns.flat().filter(k => k !== 'clock' && rows(k).length)
function go(kind) { const l = rows(kind); (l[0] ?? prompt).focus() }

document.onkeydown = e => {
  if (!view) return
  const r = document.activeElement?.closest?.('.row')
  const typingHere = document.activeElement === prompt
  const ctrl = e.ctrlKey && !e.altKey
  const done = () => e.preventDefault()
  const command = own(e)
  if (command) { done(); call('run', { q: command }).then(async r => { await refresh(); show(r) }) }
  else if (ctrl && e.key === 'z' && !(typingHere && prompt.value)) { done(); undo() }
  else if (ctrl && e.key === ',') { done(); options($('options').hidden) }
  else if (ctrl && (e.key === '=' || e.key === '+')) { done(); size(10) }
  else if (ctrl && e.key === '-') { done(); size(-10) }
  else if (ctrl && e.key === '0') { done(); size(0) }
  else if (e.key === 'Escape') {
    done()
    if (!$('options').hidden) options(false)
    else if (typingHere) { clear(); tell(''); draw() }
    prompt.focus()
  } else if (e.key === 'Tab' && $('options').hidden) {
    done()
    const s = ['', ...stops()]
    const to = s[(s.indexOf(r?.dataset.kind ?? '') + (e.shiftKey ? s.length - 1 : 1)) % s.length]
    to ? go(to) : prompt.focus()
  } else if (typingHere) {
    if (e.key === 'Enter' && !e.isComposing) { done(); enter() }
    else if (e.key === 'ArrowUp' && past.at > 0) { done(); prompt.value = past.list[--past.at]; prompt.oninput() }
    else if (e.key === 'ArrowDown') {
      done()
      if (past.at < past.list.length) { prompt.value = past.list[++past.at] ?? ''; prompt.oninput() } else if (stops().length) go(stops()[0])
    }
  } else if (r) row_key(e, r, ctrl, done)
  else if (e.key === '/' && $('options').hidden) { done(); prompt.focus() }
}

function row_key(e, r, ctrl, done) {
  const l = rows(r.dataset.kind)
  const at = l.indexOf(r)
  const to = { ArrowDown: at + 1, j: at + 1, ArrowUp: at - 1, k: at - 1, Home: 0, End: l.length - 1 }[e.key]
  const { id, kind, copy: words } = r.dataset
  if (ctrl && (e.key === 'ArrowUp' || e.key === 'ArrowDown') && kind !== 'answers') { done(); return act(r, e.key === 'ArrowUp' ? 'up' : 'down') }
  if (e.altKey || (ctrl && e.key !== 'c')) return
  if (to !== undefined) { done(); to < 0 ? prompt.focus() : l[Math.min(to, l.length - 1)].focus() }
  else if (e.key === '/') { done(); prompt.focus() }
  else if (ctrl) { done(); copy(words ?? view[kind].find(t => t.id === id).text) }
  else if (kind === 'answers') { if (e.key === 'Enter' || e.key === ' ') { done(); copy(words) } }
  else if (e.key === 'e' || (kind === 'notes' && e.key === 'Enter')) { done(); edit(id) }
  else if (e.key === 'd' && kind === 'tasks') { done(); edit(id, 'due') }
  else if (e.key === 'p') { done(); act(r, 'pin') }
  else if (e.key === ' ' || e.key === 'Enter') { done(); if (kind === 'tasks') act(r, 'tick') }
  else if (e.key === 'Delete') { done(); act(r, 'delete') }
  else if (e.key === 'c' && kind === 'tasks') { done(); act(r, 'clear') }
}

async function size(by) {
  const n = by ? Math.min(200, Math.max(70, view.settings.size + by)) : 100
  tell((await call('run', { q: `size ${n}` })).text)
  await refresh()
}

// ---- options

async function options(on) {
  const o = $('options')
  if (!on) {
    if (!o.hidden) { o.hidden = true; $('boxes').hidden = false; prompt.focus() }
    if (view) status()
    return
  }
  const was = o.hidden ? null : [...o.querySelectorAll('button')].indexOf(document.activeElement)
  const [i] = await Promise.all([call('info'), refresh()])
  const button = (text, f) => make('button', { className: 'button', textContent: text, onclick: async () => { await f(); options(true) } })
  const command = (text, q) => button(text, async () => { const r = await call('run', { q }); tell(r.text, r.warn) })
  const file = (text, what) => button(text, async () => { const r = await call('notes_file', { what }); if (r) tell(r.text, r.warn) })
  const section = (title, ...inside) => make('section', {}, make('h2', { textContent: title }), ...inside)
  const line = (...b) => make('div', { className: 'buttons' }, ...b)
  const say = (textContent, className = '') => make('p', { textContent, className })
  const s = view.settings
  const windows = navigator.userAgent.includes('Windows')
  const list = (all, del) => Object.entries(all).map(([k, v]) => line(command('delete', `${del} ${k}`), make('span', { className: 'grow', textContent: `${k}: ${[v].flat().join(', ')}` })))
  o.replaceChildren(
    section('notes file', say(view.file ?? 'none: notes are kept on this computer only'),
      line(file('use a file', 'open'), file('make a new one', 'new'), ...(view.file ? [command('check now', 'sync'), file('stop using it', 'forget')] : []))),
    section('quick prompt', ...(i.shortcut ? [say(`${i.shortcut} opens it over any program`)]
      : navigator.userAgent.includes('Windows') ? [say('Another program has taken ctrl+alt+space.', 'warn')]
        : [say('To open it over any program, add this command in your desktop\'s shortcut settings:'), say('cli-desktop quick')])),
    section('start with the computer', line(button(i.autostart ? 'on: turn off' : 'off: turn on', async () => {
      try { await call('autostart', { on: !i.autostart }) } catch (e) { tell(`That did not work: ${e}`, true) }
    }))),
    section(`text size: ${s.size}%`, line(command('smaller', `size ${Math.max(70, s.size - 10)}`), command('larger', `size ${Math.min(200, s.size + 10)}`))),
    section(`transparency: ${s.transparency}%`, line(command('less', `transparency ${Math.max(0, s.transparency - 10)}`), command('more', `transparency ${Math.min(100, s.transparency + 10)}`))),
    section(`background: ${s.background}`, line(...['black', 'green', 'colour'].filter(b => b !== s.background).map(b => command(b, `background ${b}`)), command(s.picture ? 'another picture' : 'choose a picture', 'background image'))),
    ...(s.background === 'black' ? [] : [section(`picture brightness: ${s.brightness}%`, line(command('darker', `brightness ${Math.max(0, s.brightness - (s.brightness > 20 ? 10 : 1))}`), command('lighter', `brightness ${Math.min(100, s.brightness + (s.brightness < 20 ? 1 : 10))}`)))]),
    section(`panel: ${s.panel.on ? 'on' : 'off'}`, say('Your tasks at the edge of the screen.'), line(command(s.panel.on ? 'turn off' : 'turn on', 'panel'),
      ...(s.panel.on ? [command(s.panel.left ? 'right side' : 'left side', `panel ${s.panel.left ? 'right' : 'left'}`), command(s.panel.back ? 'over other windows' : 'under other windows', `panel ${s.panel.back ? 'front' : 'back'}`)] : []))),
    section(`say when a task is due: ${s.due_alerts ? 'on' : 'off'}`, say('For tasks with a time. Your phone has its own setting.'), line(button(s.due_alerts ? 'turn off' : 'turn on', () => call('alerts', { on: !s.due_alerts })))),
    section('save selected text as a note', say(windows ? 'ctrl+alt+n, in any program' : 'Add this command in your desktop\'s shortcut settings: cli-desktop save')),
    section('shortcuts', say('shortcut ctrl+alt+t = <command>'), say(windows ? 'With two or more of ctrl, alt, shift and super they work over any program. Others work here.' : 'They work in this program. For any program, add cli-desktop run <command> in your desktop\'s shortcut settings.', 'dim'), ...list(s.shortcuts, 'shortcut del')),
    section('routines', say('routine <word> = <command>, <command>'), ...list(s.routines, 'routine del')),
    section('names for programs', say('alias <word> = <program, folder or site>'), ...list(s.aliases, 'unalias')),
    section(`version ${view.version}`, ...(navigator.userAgent.includes('Windows') ? [...(view.update ? [say(view.update)] : []), line(command('update', 'update'))]
      : [say('Updates come with the rest of the computer\'s: sudo pacman -Syu')])),
    section('boxes', ...Object.keys(boxes).map(b => {
      const on = s.columns.flat().includes(b)
      return line(make('span', { className: 'name', textContent: b }), ...(on ? ['off', 'left', 'right', 'up', 'down'] : ['on']).map(w => command(w, `box ${b} ${w}`)))
    })))
  $('boxes').hidden = true
  o.hidden = false
  status()
  const all = [...o.querySelectorAll('button')]
  all[Math.max(0, Math.min(was ?? 0, all.length - 1))].focus()
  pick()
}

// ---- start

document.addEventListener('focusin', () => { pick(); view && status() })
document.addEventListener('focusout', () => setTimeout(pick))
listen('changed', refresh)
listen('show', async e => { await refresh(); if (e.payload) show(await call('run', { q: e.payload })) })
clock()
setInterval(clock, 1000)
refresh().then(() => prompt.focus())
