#!/usr/bin/env python3
"""Writes licences/libraries.txt: the notices of every library that is built into the program, on Linux and Windows.

Run it after Cargo.lock changes. With --check it only says whether the file is still right.
"""
import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
OUT = ROOT / 'licences/libraries.txt'
TARGETS = ('x86_64-unknown-linux-gnu', 'x86_64-pc-windows-msvc')
NOTICE = re.compile(r'(un)?licen[cs]e|copying|copyright|notice', re.I)
# Folders in a library that are not built into the program: a copy of D-Bus that isn't used, pictures and examples.
UNUSED = {'vendor', 'assets', 'examples', 'tests'}
# These have no licence file. Another library has the same text, from the same people or with no names in it.
SAME_AS = {'alloc-stdlib': 'alloc-no-stdlib', 'clipboard-win': 'error-code', 'libappindicator-sys': 'libappindicator', 'selectors': 'cssparser'}
# Nor do these, and they say MIT.
PLAIN_MIT = {'dlopen2', 'dlopen2_derive', 'webview2-com', 'webview2-com-macros', 'webview2-com-sys'}


def mit(who):
    text = (ROOT / 'LICENSE').read_text(encoding='utf-8')
    return re.sub(r'Copyright .*', f'Copyright (c) {who}', text, count=1)


def libraries():
    """Everything the program is made of, by name and version, without what only helps to build it."""
    found = {}
    for target in TARGETS:
        command = ['cargo', 'metadata', '--locked', '--format-version', '1', '--filter-platform', target]
        data = json.loads(subprocess.run(command, cwd=ROOT, check=True, stdout=subprocess.PIPE).stdout)
        packages = {p['id']: p for p in data['packages']}
        nodes = {n['id']: n for n in data['resolve']['nodes']}
        todo, seen = list(data['workspace_members']), set()
        while todo:
            i = todo.pop()
            if i in seen:
                continue
            seen.add(i)
            todo += [d['pkg'] for d in nodes[i]['deps'] if any(k['kind'] is None for k in d['dep_kinds'])]
        found |= {i: packages[i] for i in seen if packages[i]['source']}
    return sorted(found.values(), key=lambda p: (p['name'], p['version']))


def files(package):
    top = Path(package['manifest_path']).parent
    all_files = sorted(p for p in top.rglob('*') if p.is_file() and NOTICE.match(p.name) and not UNUSED & set(p.relative_to(top).parts[:-1]))
    names = [p.name.upper() for p in all_files if p.parent == top]
    choice = re.split(r' OR |/', package['license'] or '')
    if 'MIT' in choice and any('MIT' in n for n in names):
        # Where there is a choice, it is MIT.
        others = re.compile('APACHE|UNLICENSE|ZLIB|BSD|ISC')
        all_files = [p for p in all_files if p.parent != top or not others.search(p.name.upper())]
    return [p.read_text(encoding='utf-8', errors='replace') for p in all_files]


def notices():
    packages = libraries()
    by_name = {p['name']: p for p in packages}
    texts, rows = {}, []

    def add(name, text):
        text = '\n'.join(line.rstrip() for line in text.replace('\r\n', '\n').strip().split('\n'))
        texts.setdefault(re.sub(r'\s+', ' ', text), (text, []))[1].append(name)

    for p in packages:
        name = f"{p['name']} {p['version']}"
        rows.append(f"{name}  {p['license']}  https://crates.io/crates/{p['name']}/{p['version']}")
        found = files(p) or (files(by_name[SAME_AS[p['name']]]) if p['name'] in SAME_AS else [])
        if not found and p['name'] in PLAIN_MIT and p['license'] == 'MIT':
            people = [re.sub(r'\s*<.*>', '', a) for a in p['authors']]
            found = [mit(', '.join(people) or f"the authors of {p['repository']}")]
        if not found:
            sys.exit(f"{name} ({p['license']}) has no licence file. Look for its licence, and add it to SAME_AS or PLAIN_MIT in {Path(__file__).name}.")
        for text in found:
            add(name, text)
    add("Rust's standard library", mit('The Rust Project Contributors'))
    add('Microsoft WebView2 loader (Windows only)', (ROOT / 'licences/WebView2.txt').read_text(encoding='utf-8'))

    line = '=' * 80
    out = [
        'CLI Desktop has these libraries built into it. Each keeps its own licence, and its source code is at the address beside it.',
        'Some are only in the Linux version or only in the Windows one. The licences follow the list.',
        '',
        *rows,
    ]
    for text, names in texts.values():
        out += ['', line, ', '.join(names), line, '', text]
    return '\n'.join(out) + '\n'


new = notices()
if sys.argv[1:] == ['--check']:
    if not OUT.exists() or OUT.read_text(encoding='utf-8') != new:
        sys.exit('::error::licences/libraries.txt is out of date. Run packaging/notices.py and commit it.')
    print('ok: licences/libraries.txt has the notices of every library')
else:
    OUT.write_text(new, encoding='utf-8', newline='\n')
    print(f'{OUT.relative_to(ROOT)}: {len(new) // 1024} KB')
