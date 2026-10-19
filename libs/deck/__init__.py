"""deck: a cyberdeck UI library for Threadsnake, on disk.

Windows, buttons, inputs and menus on super hi-res, 320 or 640, driven
by callbacks. help(name) says what each piece is for.

    import deck
    w = deck.Window('UPLINK', 20, 20, 200, 100)
    deck.run()

deck.start(mode, theme) first to choose (320 and 'neon' otherwise).
Modules: screen (colour roles, rectangles, the drawing rule), theme,
font, wm (windows), cursor, events (input, timers), app.
"""
VERSION = '0.1'

from deck.app import start, run, quit
from deck.events import every, after, on_key
from deck import wm as _wm


def Window(title, x, y, w, h, on_close=None, closable=True, show=True):
    """A window (deck.wm.Window), starting the screen if nothing has."""
    from deck import app
    if not app.started():
        app.start()
    return _wm.Window(title, x, y, w, h, on_close, closable, show)
