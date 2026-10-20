"""Bluesky from the IIgs: a public profile and its latest posts, over HTTPS."""
# The fetch-mode demo (design honeycrisp-modem U9). On a disk in drive 1,
# the library disk (deck, socket, ssl, json, http) in drive 2, the modem on:
# `import bsky` shows ACTOR's profile and its latest few posts. No login:
# the public API needs none. Each request is one `ATDT https://` call, made
# by the modem on the desktop and by the page's fetch on the web.
import http, json

BASE = 'https://public.api.bsky.app'
ACTOR = 'bsky.app'
POSTS = 5        # five posts are about 40 KB of JSON; http holds 65,000 bytes


def get(path):
    r = http.get(BASE + '/xrpc/' + path)
    if not r.ok:
        raise OSError(str(r.status) + ' ' + r.reason + ' from ' + path)
    # The JSON's strings are UTF-8; show() passes what it prints through
    # http.ascii (non-ASCII as '?'). Converting only those is much quicker
    # than all of r.text: about a second a kilobyte, and a feed is 40 KB.
    return r.json()


def lines(text, width, most):
    words = ' '.join(http.ascii(text).split()).split(' ')
    out = []
    line = ''
    for w in words:
        if line and len(line) + 1 + len(w) > width:
            out.append(line)
            line = ''
        line = (line + ' ' + w if line else w)[:width]
    if line:
        out.append(line)
    if len(out) > most:
        out = out[:most]
        out[-1] = out[-1][:width - 3] + '...'
    return out


def show(actor):
    print('Dialling ' + BASE[8:] + '...')
    p = get('app.bsky.actor.getProfile?actor=' + actor)
    print(http.ascii(p.get('displayName') or actor)[:38])
    print('@' + p['handle'])
    print(str(p.get('followersCount', 0)) + ' followers, ' + str(p.get('postsCount', 0)) + ' posts')
    for line in lines(p.get('description') or '', 38, 3):
        print(line)
    print('')
    print('Latest posts:')
    feed = get('app.bsky.feed.getAuthorFeed?actor=' + actor + '&limit=' + str(POSTS) + '&filter=posts_no_replies')['feed']
    for item in feed:
        post = item['post']
        when = post['record'].get('createdAt', '')
        who = '' if post['author']['handle'] == p['handle'] else ' (repost)'
        print(when[5:10] + ' ' + when[11:16] + who)
        for line in lines(post['record'].get('text') or '(no text)', 36, 2):
            print('  ' + line)


show(ACTOR)
