"""Build and check the dependency-free GitHub Pages site with Python 3.11+."""

from datetime import date
from html import escape
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import unquote, urlsplit
import re
import shutil
import struct

from content import COPY, PRODUCT, SLUGS

ROOT = Path(__file__).resolve().parent
OUT = ROOT / 'public'
SITE = PRODUCT['site']
BASE_PATH = urlsplit(SITE).path  # '/sdedit/'; only the 404 page needs absolute paths.
SHARE_IMAGE = 'assets/img/banner.png'
SHARE_IMAGE_ALT = 'sdedit: A desktop workspace for CLI agents'
DEFAULT_LANG = 'en'
GTM_HEAD = '''<script async src="https://www.googletagmanager.com/gtm.js?id=GTM-M8988N7C"></script>
<script>
  window.dataLayer = window.dataLayer || [];
  function gtag(){dataLayer.push(arguments);}
  gtag('js', new Date());
</script>'''


def webp_size(path):
    """Return the size of a lossless WebP file (the only format used for screenshots)."""
    header = path.read_bytes()[:25]
    if header[:4] != b'RIFF' or header[8:16] != b'WEBPVP8L' or header[20] != 0x2F:
        raise SystemExit(f'{path.name}: expected a lossless WebP (cwebp -lossless).')
    bits = int.from_bytes(header[21:25], 'little')
    return (bits & 0x3FFF) + 1, ((bits >> 14) & 0x3FFF) + 1


def png_size(path):
    header = path.read_bytes()[:24]
    return struct.unpack('>II', header[16:24])


def fill(text, **extra):
    """Replace {name} placeholders without treating other braces as syntax."""
    values = {'release': PRODUCT['release'], 'repo': PRODUCT['repo'], 'version': PRODUCT['version'], **extra}
    for key, value in values.items():
        text = text.replace('{' + key + '}', value)
    return text


def add_image_sizes(html):
    def sized(match):
        name = match.group(1)
        width, height = webp_size(ROOT / 'assets' / 'img' / name)
        return f'{match.group(0)} width="{width}" height="{height}" decoding="async"'

    return re.sub(r'<img src="[^"]*assets/img/([\w.-]+\.webp)"', sized, html)


def wrap_scrollable(html, label):
    """Let wide tables and code scroll by keyboard without widening the page."""

    def wrapped(match):
        table = match.group(0)
        # Two-column tables fit a phone screen; wider ones scroll.
        if table.split('</thead>')[0].count('<th>') == 2:
            table = table.replace('<table>', '<table class="narrow">', 1)
        return f'<div class="table-wrap" role="region" aria-label="{escape(label)}" tabindex="0">{table}</div>'

    html = re.sub(r'<table>.*?</table>', wrapped, html, flags=re.S)
    return html.replace('<pre>', '<pre tabindex="0">')


def head(lang, title, description, path, alternates, root):
    """alternates maps hreflang codes to site-relative paths."""
    image_width, image_height = png_size(ROOT / SHARE_IMAGE)
    links = ''.join(
        f'<link rel="alternate" hreflang="{code}" href="{SITE}{target}">' for code, target in alternates.items()
    )
    return f'''<meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>{escape(title)}</title><meta name="description" content="{escape(description)}">
<link rel="canonical" href="{SITE}{path}">{links}
<meta property="og:type" content="website"><meta property="og:site_name" content="{PRODUCT['name']}">
<meta property="og:title" content="{escape(title)}"><meta property="og:description" content="{escape(description)}">
<meta property="og:url" content="{SITE}{path}"><meta property="og:locale" content="{COPY[lang]['locale']}">
<meta property="og:image" content="{SITE}{SHARE_IMAGE}"><meta property="og:image:width" content="{image_width}"><meta property="og:image:height" content="{image_height}">
<meta property="og:image:alt" content="{escape(SHARE_IMAGE_ALT)}"><meta name="twitter:card" content="summary_large_image">
<meta name="color-scheme" content="light dark"><meta name="theme-color" media="(prefers-color-scheme: light)" content="#ffffff"><meta name="theme-color" media="(prefers-color-scheme: dark)" content="#0d171c">
<link rel="stylesheet" href="{root}assets/style.css"><link rel="icon" href="{root}assets/favicon.png" type="image/png"><link rel="apple-touch-icon" href="{root}assets/apple-touch-icon.png">
{GTM_HEAD}'''


def page(lang, title, description, body, suffix):
    """Render a page at <lang>/<suffix>; suffix is '' or ends with '/'."""
    c = COPY[lang]
    other = 'en' if lang == 'ja' else 'ja'
    path = f'{lang}/{suffix}'
    root = '../' * path.count('/')
    alternates = {code: f'{code}/{suffix}' for code in COPY}
    alternates['x-default'] = f'{DEFAULT_LANG}/{suffix}' if suffix else ''
    current = ' aria-current="page"'
    home_current = current if not suffix else ''
    manual_current = ' aria-current="true"' if suffix.startswith('manual/') else ''
    footer_links = (
        (PRODUCT['repo'], 'GitHub'),
        (PRODUCT['release'], c['footer_releases']),
        (PRODUCT['repo'] + '/issues', c['footer_issues']),
        (PRODUCT['repo'] + '/blob/main/LICENSE', c['footer_license']),
    )
    footer = ''.join(f'<a href="{url}">{escape(label)}</a>' for url, label in footer_links)
    return f'''<!doctype html>
<html lang="{lang}"><head>{head(lang, title, description, path, alternates, root)}
</head><body><a class="skip" href="#main">{escape(c['skip'])}</a><header class="topbar"><div class="wrap bar">
<a class="brand" href="{root}{lang}/"><span class="mark" aria-hidden="true"></span>{PRODUCT['name']}<small>{escape(c['preview_badge'])}</small></a>
<nav aria-label="{escape(c['nav_label'])}"><a href="{root}{lang}/"{home_current}>{escape(c['nav_home'])}</a><a href="{root}{lang}/manual/"{manual_current}>{escape(c['nav_manual'])}</a><a href="{PRODUCT['repo']}">GitHub</a><a class="language" href="{root}{other}/{suffix}" lang="{other}" hreflang="{other}">{escape(c['switch_language'])}</a></nav>
</div></header><main id="main">{body}</main><footer><div class="wrap footer"><span>{PRODUCT['name']} · {escape(c['provisional'])}</span><nav aria-label="Project">{footer}</nav><p class="footer-note">{escape(c['footer_analytics'])} <a href="https://policies.google.com/technologies/partner-sites?hl={lang}">{escape(c['footer_analytics_link'])}</a></p></div></footer></body></html>'''


def chapter_cards(lang, prefix):
    pages = COPY[lang]['pages']
    return ''.join(
        f'<li><a href="{prefix}{slug}/"><strong>{escape(pages[slug]["title"])}</strong><span>{escape(pages[slug]["summary"])}</span></a></li>'
        for slug in SLUGS
    )


def landing(lang):
    c = COPY[lang]
    root = '../'
    cards = ''.join(f'<li><h3>{escape(t)}</h3><p>{escape(fill(d))}</p></li>' for t, d in c['cards'])
    steps = ''.join(
        f'<li><h3><a href="manual/{target}">{escape(title)}</a></h3><p>{escape(text)}</p></li>'
        for title, text, target in c['steps']
    )
    head_cells = ''.join(f'<th>{escape(cell)}</th>' for cell in c['platforms_head'])
    rows = ''.join(
        f'<tr><th scope="row">{escape(system)}</th><td><code>{escape(fill(file))}</code></td><td>{escape(note)}</td></tr>'
        for system, file, note in c['platforms']
    )
    hero_image = f'<img src="{root}assets/img/img05.webp" alt="{escape(c["hero_alt"])}" fetchpriority="high">'
    limits = ''.join(f'<li>{escape(item)}</li>' for item in c['limits_main'])
    skill = ''.join(f'<li>{escape(item)}</li>' for item in c['skill_points'])
    body = f'''<section class="hero"><div class="wrap hero-grid"><div><p class="eyebrow">LOCAL DESKTOP WORKSPACE</p><h1>{escape(c['tagline'])}</h1><p class="lead">{escape(c['intro'])}</p><div class="actions"><a class="button primary" href="{PRODUCT['release']}">{escape(c['download'])}</a><a class="button secondary" href="manual/">{escape(c['read_manual'])}</a></div><p class="note">{escape(fill(c['meta_line']))}<br>{escape(c['provisional'])}</p></div><figure class="hero-image">{hero_image}<figcaption>{escape(c['hero_caption'])}</figcaption></figure></div></section>
<section class="wrap section" aria-labelledby="features"><h2 id="features">{escape(c['features_title'])}</h2><ul class="cards">{cards}</ul></section>
<section class="wrap section" aria-labelledby="agent-skill"><h2 id="agent-skill">{escape(c['skill_title'])}</h2><p class="prose">{escape(c['skill_lead'])}</p><ul class="limit-list">{skill}</ul><a class="text-link" href="manual/terminals-and-agents/#skill">{escape(c['skill_link'])}</a></section>
<section class="band" aria-labelledby="start"><div class="wrap"><h2 id="start">{escape(c['start_title'])}</h2><ol class="steps">{steps}</ol></div></section>
<section class="wrap section" aria-labelledby="platforms"><h2 id="platforms">{escape(c['platforms_title'])}</h2><div class="table-wrap" role="region" aria-labelledby="platforms" tabindex="0"><table><thead><tr>{head_cells}</tr></thead><tbody>{rows}</tbody></table></div><p><a class="button primary" href="{PRODUCT['release']}">{escape(c['download'])}</a></p></section>
<section class="wrap section" aria-labelledby="limits"><h2 id="limits">{escape(c['limits_title'])}</h2><p class="prose">{escape(c['limits_lead'])}</p><ul class="limit-list">{limits}</ul><a class="text-link" href="manual/limitations/">{escape(c['limits_link'])}</a></section>
<section class="band" aria-labelledby="manual"><div class="wrap"><h2 id="manual">{escape(c['manual_title'])}</h2><ul class="chapter-grid">{chapter_cards(lang, 'manual/')}</ul></div></section>
<section class="wrap section" aria-labelledby="roadmap"><h2 id="roadmap">{escape(c['roadmap_title'])}</h2><p class="prose">{escape(c['future'])}</p><a class="text-link" href="{PRODUCT['repo']}/blob/main/docs/roadmap.md">{escape(c['roadmap_link'])}</a></section>'''
    return page(lang, c['site_title'], c['intro'], add_image_sizes(body), '')


def manual_index(lang):
    c = COPY[lang]
    tasks = ''.join(f'<li><a href="{target}">{escape(label)}</a></li>' for label, target in c['tasks'])
    body = f'''<div class="wrap manual-index"><h1>{escape(c['manual_title'])}</h1><p class="prose">{escape(fill(c['manual_lead']))}</p>
<ol class="chapter-grid light">{chapter_cards(lang, '')}</ol>
<h2 id="tasks">{escape(c['tasks_title'])}</h2><ul class="task-list">{tasks}</ul></div>'''
    title = f'{c["manual_title"]} · {PRODUCT["name"]}'
    return page(lang, title, fill(c['manual_lead']), body, 'manual/')


def manual(lang, slug):
    c = COPY[lang]
    pages = c['pages']
    chapter = pages[slug]
    root = '../../../'
    index = SLUGS.index(slug)
    current = {slug: ' aria-current="page"'}
    links = ''.join(
        f'<li><a href="../{item}/"{current.get(item, "")}>{escape(pages[item]["title"])}</a></li>'
        for item in SLUGS
    )
    toc = ''.join(f'<li><a href="#{anchor}">{escape(heading)}</a></li>' for anchor, heading, _ in chapter['sections'])
    sections = ''.join(
        f'<section aria-labelledby="{anchor}"><h2 id="{anchor}">{escape(heading)}<a class="anchor" href="#{anchor}" aria-label="{escape(c["anchor"])}: {escape(heading)}">#</a></h2>'
        + wrap_scrollable(fill(html, assets=root + 'assets', manual='../'), heading)
        + '</section>'
        for anchor, heading, html in chapter['sections']
    )
    previous = (
        f'<a rel="prev" href="../{SLUGS[index - 1]}/">← {escape(pages[SLUGS[index - 1]]["title"])}</a>' if index else '<span></span>'
    )
    following = (
        f'<a rel="next" href="../{SLUGS[index + 1]}/">{escape(pages[SLUGS[index + 1]]["title"])} →</a>'
        if index < len(SLUGS) - 1 else '<span></span>'
    )
    body = f'''<div class="wrap docs"><aside class="sidebar"><nav aria-label="{escape(c['chapter_nav'])}"><ol>{links}</ol></nav></aside>
<article class="article"><details class="chapter-menu"><summary>{escape(c['chapter_menu'])}</summary><nav aria-label="{escape(c['chapter_nav'])}"><ol>{links}</ol></nav></details>
<p class="eyebrow">{index + 1} / {len(SLUGS)} · {escape(fill(c['applies_to']))}</p><h1>{escape(chapter['title'])}</h1><p class="summary">{escape(chapter['summary'])}</p>
<nav class="toc" aria-label="{escape(c['toc'])}"><p>{escape(c['toc'])}</p><ul>{toc}</ul></nav>{sections}
<p class="report"><a href="{PRODUCT['repo']}/issues">{escape(c['edit_hint'])}</a></p><nav class="next-prev" aria-label="{escape(c['pager'])}">{previous}{following}</nav></article></div>'''
    title =f'{chapter["title"]} · {PRODUCT["name"]} {c["manual_title"]}'
    return page(lang, title, chapter['summary'], add_image_sizes(body), f'manual/{slug}/')


def root_page():
    """Send visitors to their browser language, with English as the fallback."""
    alternates = {code: f'{code}/' for code in COPY}
    alternates['x-default'] = ''
    description = COPY[DEFAULT_LANG]['intro']
    links = ''.join(f'<li><a href="{code}/" lang="{code}">{escape(COPY[code]["language_name"])}</a></li>' for code in ('en', 'ja'))
    return f'''<!doctype html>
<html lang="{DEFAULT_LANG}"><head>{head(DEFAULT_LANG, COPY[DEFAULT_LANG]['site_title'], description, '', alternates, '')}
<script>var l=(navigator.languages&&navigator.languages[0])||navigator.language||'';location.replace((/^ja\\b/i.test(l)?'ja/':'en/')+location.search+location.hash);</script>
<noscript><meta http-equiv="refresh" content="0; url={DEFAULT_LANG}/"></noscript>
</head><body><main class="wrap manual-index"><h1>{PRODUCT['name']}</h1><ul class="task-list">{links}</ul></main></body></html>'''


def not_found_page():
    """GitHub Pages serves this at any missing URL, so every path is absolute."""
    blocks = ''.join(
        f'<section lang="{code}"><h2>{escape(COPY[code]["not_found_title"])}</h2><p>{escape(COPY[code]["not_found"])}</p><p><a class="text-link" href="{BASE_PATH}{code}/">{escape(COPY[code]["nav_home"])}</a> · <a class="text-link" href="{BASE_PATH}{code}/manual/">{escape(COPY[code]["nav_manual"])}</a></p></section>'
        for code in ('en', 'ja')
    )
    return f'''<!doctype html>
<html lang="{DEFAULT_LANG}"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">
<title>404 · {PRODUCT['name']}</title><meta name="robots" content="noindex"><meta name="color-scheme" content="light dark">
<link rel="stylesheet" href="{BASE_PATH}assets/style.css"><link rel="icon" href="{BASE_PATH}assets/favicon.png" type="image/png"><link rel="apple-touch-icon" href="{BASE_PATH}assets/apple-touch-icon.png">
{GTM_HEAD}
</head><body><main class="wrap manual-index"><h1>404</h1>{blocks}</main></body></html>'''


def sitemap(suffixes):
    entries = []
    for suffix in suffixes:
        for code in COPY:
            links = ''.join(
                f'<xhtml:link rel="alternate" hreflang="{other}" href="{SITE}{other}/{suffix}"/>' for other in COPY
            )
            entries.append(f'<url><loc>{SITE}{code}/{suffix}</loc><lastmod>{date.today().isoformat()}</lastmod>{links}</url>')
    return (
        '<?xml version="1.0" encoding="UTF-8"?>\n'
        '<urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">\n'
        + '\n'.join(entries)
        + '\n</urlset>\n'
    )


def write(path, content):
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content, encoding='utf-8')


class Document(HTMLParser):
    def __init__(self):
        super().__init__()
        self.ids = []
        self.urls = []
        self.images = []
        self.title = ''
        self.description = ''
        self.h1 = 0
        self._in_title = False

    def handle_starttag(self, tag, attrs):
        attrs = dict(attrs)
        if 'id' in attrs:
            self.ids.append(attrs['id'])
        for key in ('href', 'src'):
            if key in attrs:
                self.urls.append(attrs[key])
        if tag == 'img':
            self.images.append(attrs)
        if tag == 'meta' and attrs.get('name') == 'description':
            self.description = attrs.get('content', '')
        self.h1 += tag == 'h1'
        self._in_title = self._in_title or tag == 'title'

    def handle_endtag(self, tag):
        if tag == 'title':
            self._in_title = False

    def handle_data(self, data):
        if self._in_title:
            self.title += data


def check_parity():
    errors = []
    base = COPY[DEFAULT_LANG]
    for code, copy in COPY.items():
        if set(copy) != set(base):
            errors.append(f'{code}: top-level keys differ: {sorted(set(copy) ^ set(base))}')
        for key in ('cards', 'skill_points', 'steps', 'platforms', 'tasks', 'limits_main'):
            if len(copy[key]) != len(base[key]):
                errors.append(f'{code}: "{key}" length differs')
        for key in ('steps', 'tasks'):
            if [item[-1] for item in copy[key]] != [item[-1] for item in base[key]]:
                errors.append(f'{code}: "{key}" targets differ')
        if tuple(copy['pages']) != SLUGS:
            errors.append(f'{code}: chapters differ from SLUGS')
            continue
        for slug in SLUGS:
            if [s[0] for s in copy['pages'][slug]['sections']] != [s[0] for s in base['pages'][slug]['sections']]:
                errors.append(f'{code}/{slug}: section IDs differ')
    return errors


def check():
    errors = check_parity()
    documents = {}
    for html_file in OUT.rglob('*.html'):
        document = Document()
        document.feed(html_file.read_text(encoding='utf-8'))
        documents[html_file.resolve()] = document

    titles = {}
    for html_file, document in documents.items():
        name = html_file.relative_to(OUT.resolve()).as_posix()
        if len(document.ids) != len(set(document.ids)):
            errors.append(f'{name}: duplicate id')
        if document.h1 != 1:
            errors.append(f'{name}: expected one h1, found {document.h1}')
        if name not in ('index.html', '404.html'):
            if document.title in titles:
                errors.append(f'{name}: title repeats {titles[document.title]}')
            titles[document.title] = name
            if not document.description:
                errors.append(f'{name}: missing description')
        for image in document.images:
            if not image.get('alt') or not image.get('width') or not image.get('height'):
                errors.append(f'{name}: image needs alt, width, and height: {image.get("src")}')
        for leftover in re.findall(r'\{(?:release|repo|version|assets|manual)\}', html_file.read_text(encoding='utf-8')):
            errors.append(f'{name}: unreplaced {leftover}')
        for url in document.urls:
            # Absolute links back into this site (canonical, alternates) are checked too.
            local = url[len(SITE):] if url.startswith(SITE) else None
            parts = urlsplit(url if local is None else local)
            if local is None and parts.scheme:
                continue
            target_path = unquote(parts.path)
            if local is not None:
                target = OUT / target_path
            elif target_path.startswith(BASE_PATH):
                target = OUT / target_path[len(BASE_PATH):]
            elif target_path:
                target = html_file.parent / target_path
            else:
                target = html_file
            target = target.resolve()
            if target.is_dir():
                target = target / 'index.html'
            if not target.is_file() or not target.is_relative_to(OUT.resolve()):
                errors.append(f'{name}: broken link {url}')
            elif parts.fragment and parts.fragment not in documents.get(target, Document()).ids:
                errors.append(f'{name}: missing anchor {url}')
    if errors:
        raise SystemExit('Site checks failed:\n' + '\n'.join(sorted(set(errors))))
    print(f'Checked {len(documents)} HTML pages, links, anchors, images, and language parity.')


def main():
    errors = check_parity()
    if errors:
        raise SystemExit('Site checks failed:\n' + '\n'.join(errors))
    if OUT.exists():
        shutil.rmtree(OUT)
    OUT.mkdir()
    shutil.copytree(ROOT / 'assets', OUT / 'assets')
    (OUT / '.nojekyll').touch()
    write(OUT / 'index.html', root_page())
    write(OUT / '404.html', not_found_page())
    for lang in COPY:
        write(OUT / lang / 'index.html', landing(lang))
        write(OUT / lang / 'manual' / 'index.html', manual_index(lang))
        for slug in SLUGS:
            write(OUT / lang / 'manual' / slug / 'index.html', manual(lang, slug))
    suffixes = ['', 'manual/'] + [f'manual/{slug}/' for slug in SLUGS]
    write(OUT / 'sitemap.xml', sitemap(suffixes))
    check()


if __name__ == '__main__':
    main()
