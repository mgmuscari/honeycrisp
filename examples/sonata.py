# sonata.py: Mozart's K.545, its opening, over a cycling picture
# (Threadsnake, T6b). The two hands play in the background (iigs.play);
# the loop keeps the picture moving, and while the mouse button is down
# the mouse plays, and draws, a third voice. Ctrl-C stops it.
# Pitches are in hundredths of a Hz: 44000 is A4.
from iigs import shr, palette, fill, plot, line, mouse, note, instrument, play, stop

STEP = 6          # frames a sixteenth
RH = [(52325, 8), (65926, 4), (78399, 4), (49388, 6), (52325, 1), (58733, 1),
      (52325, 8), (88000, 8), (78399, 4), (104650, 4), (78399, 4), (69846, 2),
      (65926, 2), (69846, 8), (65926, 4), (58733, 2), (52325, 2), (58733, 8),
      (52325, 16)]
LH = [(13081, 2), (19600, 2), (16481, 2), (19600, 2)] * 2 + \
     [(12347, 2), (19600, 2), (14683, 2), (19600, 2), (13081, 2), (19600, 2), (16481, 2), (19600, 2)] + \
     [(13081, 2), (22000, 2), (17461, 2), (22000, 2)] * 2 + \
     [(13081, 2), (19600, 2), (16481, 2), (19600, 2), (12347, 2), (19600, 2), (14683, 2), (19600, 2)] * 2 + \
     [(13081, 2), (19600, 2), (16481, 2), (19600, 2)] * 2
PENT = [26163, 29366, 32963, 39200, 44000, 52325, 58733, 65926, 78399, 88000, 104650]
RAMP = [0x000, 0x00F, 0x01F, 0x03E, 0x06D, 0x09B, 0x0C9, 0x0F7, 0x2F4, 0x5F2,
        0x8E1, 0xBC1, 0xE92, 0xF64, 0xF37, 0xF1A]

def track(notes):
    # each note a frame short of its length, then a frame's rest: detached
    out = []
    for p, d in notes:
        out.append((p, d * STEP - 1))
        out.append((0, 1))
    return out

def frame():
    # wait for the next vertical blank: the picture's pace, not the music's
    while peek(0xC019) & 128:
        pass
    while not peek(0xC019) & 128:
        pass

shr(320)
for i in range(16):
    palette(0, i, RAMP[i])
y = 0
while y < 200:
    fill(0, y, 319, y + 12, 1 + (y // 13) % 15)
    y += 13
for k in range(0, 160, 8):
    line(160, 100, k * 2, 0, 1 + k % 15)
    line(160, 100, 319 - k * 2, 199, 1 + (k + 7) % 15)

instrument(0, 'triangle', 210)
instrument(1, 'square', 70)
instrument(2, 'saw', 120)
right = track(RH)        # both built first; each track is timed from
left = track(LH)         # its own play() call, so the hands start
play(left, 1, True)      # together and loop together
play(right, 0, True)

rounds = 3
t = 0
shift = 0
while t < 96 * STEP * rounds:
    if t % 3 == 0:
        shift = (shift + 1) % 15
        for i in range(1, 16):
            palette(0, i, RAMP[1 + (i + shift) % 15])
    x, my, down = mouse()
    if down:
        note(2, PENT[x * len(PENT) // 320], 4)
        plot(x, my, 15)
    frame()
    t += 1
stop()
