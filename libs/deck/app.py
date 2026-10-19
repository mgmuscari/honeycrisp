"""deck.app: starting and running an app.

    import deck
    w = deck.Window('UPLINK', 20, 20, 200, 100)
    ...
    deck.run()

start(mode, theme) picks the mode (320 or 640) and theme; the first
Window starts 320 with the 'neon' theme if nothing has. run() loops
until Esc (when nothing took it) or quit(), then shows the text screen.
"""
from deck import screen, wm, events, cursor

_started = [False]


def start(mode=320, theme='neon', pointer=True):
    """Super hi-res on (mode 320 or 640) in theme, the desk painted, the
    windows, timers and handlers forgotten; pointer: show the mouse's."""
    screen.start(mode, theme)
    events.reset()
    wm.desktop()
    if pointer:
        cursor.init()
    else:
        cursor.off()
    _started[0] = True


def started():
    """Whether start() has run."""
    return _started[0]


def run(root=None, text=True):
    """Run the app: input to the windows, timers, the pointer, until Esc
    or quit(). root (a Window), if given, is raised first. text: back to
    the text screen at the end."""
    if not _started[0]:
        start()
    if root is not None and root.shown:
        wm.raise_(root)
    events.run(text)


def quit():
    """End run() after this frame."""
    events.quit()
