"""deck.theme: named colour themes.

A theme gives each colour *role* a $0RGB colour, for 320 and for 640.
Code names roles (deck.screen.FG ...), never colour numbers.

Roles: desk (the desktop), bg (a window's body), fg (text), accent
(the focused title, buttons, selection), dim (frames, what's inactive),
warn, ok.

320: each role has its own entry of palette 0 (desk is entry 0, so a
cleared screen is desktop). 640 has 4 colours a line: one palette on
every line, its four column groups alike, holding bg (with desk), dim,
accent and fg; warn folds onto accent and ok onto fg.
"""

ROLES = ('desk', 'bg', 'fg', 'accent', 'dim', 'warn', 'ok')

# The palette entry each role takes, per mode.
INDEX = {
    320: {'desk': 0, 'bg': 1, 'fg': 2, 'accent': 3, 'dim': 4, 'warn': 5, 'ok': 6},
    640: {'desk': 0, 'bg': 0, 'fg': 3, 'accent': 2, 'dim': 1, 'warn': 2, 'ok': 3},
}

THEMES = {
    'neon': {
        320: {'desk': 0x103, 'bg': 0x000, 'fg': 0x0FD, 'accent': 0xF0A, 'dim': 0x358, 'warn': 0xFB0, 'ok': 0x0F4},
        640: (0x000, 0x358, 0xF0A, 0x0FD),
    },
    'amber': {
        320: {'desk': 0x100, 'bg': 0x000, 'fg': 0xFA0, 'accent': 0xFD5, 'dim': 0x640, 'warn': 0xF30, 'ok': 0xAD0},
        640: (0x000, 0x640, 0xFD5, 0xFA0),
    },
    'ice': {
        320: {'desk': 0x013, 'bg': 0x002, 'fg': 0xDEF, 'accent': 0x6CF, 'dim': 0x358, 'warn': 0xF66, 'ok': 0x8F8},
        640: (0x002, 0x358, 0x6CF, 0xDEF),
    },
}


def names():
    """The themes' names, sorted."""
    return sorted(THEMES)


def define(name, rgb320, rgb640):
    """Add (or replace) theme name: rgb320 a dict of every role's $0RGB,
    rgb640 the four colours (bg, dim, accent, fg)."""
    for r in ROLES:
        if r not in rgb320:
            raise ValueError('theme %s has no colour for role %s' % (name, r))
    if len(rgb640) != 4:
        raise ValueError("a theme's 640 colours are 4: bg, dim, accent, fg")
    THEMES[name] = {320: dict(rgb320), 640: tuple(rgb640)}


def colors(name, mode):
    """Palette 0's 16 entries for theme name in mode (320 or 640): the
    roles' colours, and in 320 the standard colours past them."""
    if name not in THEMES:
        raise ValueError('no theme %r; there are %s' % (name, ', '.join(names())))
    t = THEMES[name]
    if mode == 640:
        return list(t[640]) * 4
    out = [0x000, 0x777, 0x841, 0x72C, 0x00F, 0x080, 0xF70, 0xD00,
           0xFA9, 0xFF0, 0x0E0, 0x4DF, 0xDAF, 0x78F, 0xCCC, 0xFFF]
    for role, i in INDEX[320].items():
        out[i] = t[320][role]
    return out
