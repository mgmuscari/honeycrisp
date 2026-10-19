# U3: dragging left and up or down at once (copy with dx < 0 and dy != 0).
# expected-fail: the ROM's copy moves it a byte short; fixed on fix/iigs-copy-left-diagonal (4b0443c), not yet merged
from deck import screen, wm
screen.start(320, 'neon')
wm.desktop()
low = wm.Window('LOW', 10, 10, 160, 120)
top = wm.Window('TOP', 120, 60, 100, 50)
wm.drag_start(top, 130, 62)
wm.drag_to(120, 70)
wm.drag_to(101, 50)
wm.drag_end()
print(top.rect)
