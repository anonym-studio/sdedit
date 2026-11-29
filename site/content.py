"""Shared product settings for the bilingual site.

Copy lives in content_ja.py and content_en.py. Keep chapter slugs and section IDs
aligned across languages; build.py checks both.
"""

import content_en
import content_ja

PRODUCT = {
    'name': 'sdedit',  # Provisional product name and icon; replace here when branding is final.
    'version': 'v0.1.2',  # The release the manual describes. Update it after each release.
    'site': 'https://anonym-studio.github.io/sdedit/',
    'repo': 'https://github.com/anonym-studio/sdedit',
}
PRODUCT['release'] = PRODUCT['repo'] + '/releases/latest'

SLUGS = (
    'getting-started',
    'workspace-layout',
    'editor-and-files',
    'git-and-trust',
    'terminals-and-agents',
    'wsctl',
    'shortcuts',
    'settings-and-faq',
    'limitations',
)

COPY = {'ja': content_ja.COPY, 'en': content_en.COPY}
