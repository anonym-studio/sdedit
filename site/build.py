"""Build the dependency-free GitHub Pages site with Python 3.12+."""

from html import escape
from pathlib import Path
import re
import shutil
import sys

from content import COPY, PRODUCT, SLUGS

ROOT = Path(__file__).resolve().parent
OUT = ROOT / 'public'


def page(lang, title, body, root, active=None):
    copy = COPY[lang]
    other = 'en' if lang == 'ja' else 'ja'
    language_url = f'{root}{other}/' + (f'manual/{active}/' if active else '')
    nav = ''.join(
        f'<a class="{ "active" if slug == active else "" }" href="{root}{lang}/manual/{slug}/">{escape(label)}</a>'
        for slug, label in zip(SLUGS, copy['chapters'])
    )
    return f'''<!doctype html>
<html lang="{lang}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(title)} · {PRODUCT['name']}</title><meta name="description" content="{escape(copy['intro'])}">
<link rel="stylesheet" href="{root}assets/style.css"><link rel="icon" href="{root}assets/icon.svg" type="image/svg+xml">
</head><body><a class="skip" href="#main">Skip to content</a><header class="topbar"><div class="wrap bar">
<a class="brand" href="{root}{lang}/"><span class="mark">s</span>{PRODUCT['name']}<small>preview</small></a>
<nav aria-label="Primary"><a href="{root}{lang}/">{ 'ホーム' if lang == 'ja' else 'Home' }</a><a href="{root}{lang}/manual/getting-started/">{copy['manual']}</a><a href="{language_url}" lang="{other}" hreflang="{other}">{copy['language']}</a></nav>
</div></header><main id="main">{body}</main><footer><div class="wrap footer"><span>{PRODUCT['name']} · {copy['provisional']}</span><a href="{PRODUCT['repo']}">GitHub</a></div></footer></body></html>'''


def landing(lang):
    c = COPY[lang]
    root = '../'
    cards = ''.join(f'<article><h3>{escape(t)}</h3><p>{escape(d)}</p></article>' for t, d in c['cards'])
    chapters = ''.join(f'<a href="manual/{slug}/"><span>{escape(label)}</span><b aria-hidden="true">↗</b></a>' for slug, label in zip(SLUGS, c['chapters']))
    body = f'''<section class="hero"><div class="wrap hero-grid"><div><p class="eyebrow">LOCAL DESKTOP WORKSPACE</p><h1>{escape(c['tagline'])}</h1><p class="lead">{escape(c['intro'])}</p><div class="actions"><a class="button primary" href="{PRODUCT['release']}">{c['download']}</a><a class="button secondary" href="manual/getting-started/">{c['manual']}</a></div><p class="note">{escape(c['provisional'])}</p></div><figure class="hero-image"><img src="{root}assets/img/img05.png" alt="{ '複数端末とエディタを分割した sdedit の画面' if lang == 'ja' else 'sdedit with multiple terminals and an editor in split panes' }"><figcaption>{ 'macOS での表示例' if lang == 'ja' else 'Example on macOS' }</figcaption></figure></div></section>
<section class="wrap section"><p class="eyebrow">WORKSPACE</p><h2>{c['features']}</h2><div class="cards">{cards}</div></section>
<section class="manual-section"><div class="wrap"><p class="eyebrow">MANUAL · JA / EN</p><h2>{c['manual']}</h2><div class="chapter-grid">{chapters}</div></div></section>
<section class="wrap section two-col"><div><p class="eyebrow">RELEASES</p><h2>{c['availability']}</h2><p>{escape(c['platforms'])}</p><a class="text-link" href="{PRODUCT['release']}">{c['download']}</a></div><div><p class="eyebrow">ROADMAP</p><h2>{c['roadmap']}</h2><p>{escape(c['future'])}</p><a class="text-link" href="{PRODUCT['repo']}/blob/main/docs/roadmap.md">{ 'ロードマップを見る' if lang == 'ja' else 'Read the roadmap' }</a></div></section>'''
    return page(lang, c['tagline'], body, root)


def manual(lang, slug):
    c = COPY[lang]
    root = '../../../'
    index = SLUGS.index(slug)
    sidebar = ''.join(f'<a class="{ "active" if item == slug else "" }" href="{root}{lang}/manual/{item}/">{escape(label)}</a>' for item, label in zip(SLUGS, c['chapters']))
    sections = ''.join(f'<section id="section-{i}"><h2>{escape(heading)}</h2>{html.format(release=PRODUCT["release"], assets=root+"assets")}</section>' for i, (heading, html) in enumerate(c['pages'][slug], 1))
    prev_link = f'<a href="{root}{lang}/manual/{SLUGS[index-1]}/">← {escape(c["chapters"][index-1])}</a>' if index else '<span></span>'
    next_link = f'<a href="{root}{lang}/manual/{SLUGS[index+1]}/">{escape(c["chapters"][index+1])} →</a>' if index < len(SLUGS)-1 else '<span></span>'
    body = f'''<div class="wrap docs"><aside class="sidebar"><p class="eyebrow">{c['manual']}</p><nav aria-label="Manual chapters">{sidebar}</nav></aside><article class="article"><p class="eyebrow">{index+1} / {len(SLUGS)} · { 'マニュアル' if lang == 'ja' else 'MANUAL' }</p><h1>{escape(c['chapters'][index])}</h1>{sections}<nav class="next-prev" aria-label="Chapter navigation">{prev_link}{next_link}</nav></article></div>'''
    return page(lang, c['chapters'][index], body, root, slug)


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding='utf-8')


def check():
    errors = []
    for html_file in OUT.rglob('*.html'):
        html = html_file.read_text(encoding='utf-8')
        for url in re.findall(r'(?:href|src)="([^"]+)"', html):
            if url.startswith(('http:', 'https:', '#', 'mailto:')):
                continue
            path = (html_file.parent / url.split('#')[0]).resolve()
            if not path.exists():
                errors.append(f'{html_file.relative_to(OUT)}: {url}')
    if errors:
        raise SystemExit('Broken local links:\n' + '\n'.join(errors))
    assert all(set(COPY[lang]['pages']) == set(SLUGS) for lang in COPY)
    print(f'Checked {len(list(OUT.rglob("*.html")))} HTML pages and local links.')


def main():
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir()
    shutil.copytree(ROOT / 'assets', OUT / 'assets')
    write(OUT / 'index.html', '<!doctype html><html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1"><meta http-equiv="refresh" content="0; url=en/"><title>sdedit</title></head><body><p><a href="en/">English</a> · <a href="ja/">日本語</a></p></body></html>')
    (OUT / '.nojekyll').touch()
    for lang in COPY:
        write(OUT / lang / 'index.html', landing(lang))
        for slug in SLUGS:
            write(OUT / lang / 'manual' / slug / 'index.html', manual(lang, slug))
    check()


if __name__ == '__main__':
    main()
