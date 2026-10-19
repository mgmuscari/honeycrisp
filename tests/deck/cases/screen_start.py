# U2: start() in both modes: the theme's palette, the roles, the desk
# colour everywhere, byte snapping; the screen is compared with the
# machine's by the harness.
from deck import screen, theme
screen.start(320, 'neon')
print(screen.MODE, screen.W, screen.H, screen.PPB)
print(screen.DESK, screen.BG, screen.FG, screen.ACCENT, screen.DIM, screen.WARN, screen.OK)
print([hex(c) for c in peek(0xE19E00, 8)])
print(screen.role('accent'), screen.snap(7), screen.snap(-3), screen.snap_up(7), screen.snap_up(8))
screen.start(640, 'amber')
print(screen.MODE, screen.W, screen.PPB, screen.snap(7), screen.snap_up(5))
print(screen.DESK, screen.BG, screen.FG, screen.ACCENT, screen.DIM, screen.WARN, screen.OK)
print(peek(0xE19D00), peek(0xE19DC7), [hex(c) for c in peek(0xE19E00, 10)])
try:
    screen.start(320, 'nope')
except ValueError as e:
    print(e)
try:
    screen.start(400)
except ValueError as e:
    print(e)
theme.define('mine', {'desk': 1, 'bg': 2, 'fg': 3, 'accent': 4, 'dim': 5, 'warn': 6, 'ok': 7}, (8, 9, 10, 11))
screen.start(320, 'mine')
print(theme.names(), [peek(0xE19E00 + 2 * i) for i in range(8)])
screen.start(320, 'ice')
