# Eight balls bouncing over a streaming starfield (Threadsnake graphics
# U7): the acceptance demo for bytearray, block poke, compiled sprites,
# vbl and ticks.
#
# Run it on the machine: run() after loading it (or save('sprites', ...)).
#
# How it stays cheap:
# - Each ball is a compiled sprite (iigs.sprite once, then iigs.draw: its
#   bitmap turned into 65816 stores) of a 20x20 bitmap whose outer 2 pixels are
#   black: a ball moves at most 2 pixels an update, so each draw erases
#   where it was. No background is saved or restored.
# - The stars never move. Each is a streak of 8 pixels in colours 1-8,
#   and those 8 palette entries rotate one place an update, with one
#   16-byte poke: a bright dot runs along every streak at once.
# - The balls wipe the streaks they cross; one streak every other update
#   is poked back, so the field heals.
# - iigs.vbl() starts each update in the vertical blank, so the rate is
#   steady: 60 / (frames an update takes) updates a second.
#
# Colour techniques:
# - Per-line palettes: SCB bits 0-3 (iigs.scb(y, v)) pick one of 16
#   palettes for line y, so up to 256 colours on screen (iigs.palette).
# - Palette cycling: rotate palette entries with one block poke to
#   $E19E00 + 32n and the screen animates without redrawing (the stars).
import iigs

UPDATES = 600                       # about 20 seconds at 30 a second
BALLS = 8
W = 20                              # pixels a side, margin included
BW = W // 2                         # bytes a row (320 mode: 2 pixels a byte)
PAL = 0xE19E00                      # palette 0
SHR = 0xE12000                      # the pixels: 160 bytes a line

seed = 7
def rnd(n):
    global seed
    seed = (seed * 75 + 74) % 65537
    return seed % n

def ball(c):
    # A 16-pixel ball in colour c with a white glint, in a 2-pixel margin.
    b = bytearray(BW * W)
    for y in range(16):
        for x in range(16):
            dx = 2 * x - 15
            dy = 2 * y - 15
            if dx * dx + dy * dy <= 225:
                v = 15 if (x - 5) * (x - 5) + (y - 5) * (y - 5) < 6 else c
                i = (y + 2) * BW + (x + 2) // 2
                if x % 2:
                    b[i] = b[i] | v
                else:
                    b[i] = b[i] | (v << 4)
    return b

iigs.shr(320)
# Colours: 0 black; 1-8 the star streaks (rotated); 9-14 the balls; 15 white.
iigs.palette(0, 0, 0x000)
for i, rgb in enumerate([0xF00, 0xF80, 0xFF0, 0x0F0, 0x08F, 0xC0F]):
    iigs.palette(0, 9 + i, rgb)
iigs.palette(0, 15, 0xFFF)
stars = bytearray([0xFF, 0x0F, 0xAA, 0x0A, 0x55, 0x05]) + bytearray(10)
turns = []                          # the 8 rotations, made once
for k in range(8):
    turns.append(stars)
    stars = stars[14:] + stars[:14]

streak = bytearray([0x12, 0x34, 0x56, 0x78])
spots = []
for i in range(60):
    a = SHR + rnd(200) * 160 + rnd(156)
    spots.append(a)
    poke(a, streak)

def bounce(lo, hi, step):
    # One axis's positions there and back, step at a time: a ball's x or y
    # is path[(n + offset) % len(path)], no tests in the loop.
    p = list(range(lo, hi + 1, step))
    return p + p[-2:0:-1]

imgs = [iigs.sprite(W, W, ball(9 + i % 6)) for i in range(BALLS)]
# The box the balls bounce in: x 10-290, y 30-170. Its sizes are chosen so
# every path repeats within STEPS updates (x: 280 at 2 pixels; y: 280 at 1
# row, 140 at 2), so the tables below wrap without a jump.
STEPS = 280
XP = bounce(10, 290, 2)
XS = []
YS = []
for i in range(BALLS):
    yp = bounce(30, 170, 1 + i % 2)
    ox = rnd(len(XP))
    oy = rnd(len(yp))
    XS.append([XP[(k + ox) % len(XP)] for k in range(STEPS)])
    YS.append([yp[(k + oy) % len(yp)] for k in range(STEPS)])

def animate(imgs, XS, YS, turns):
    # (In a function: its names are locals, quicker than globals.) Each
    # update is two list reads and a draw a ball.
    draw = iigs.draw
    vbl = iigs.vbl
    vbl()
    t0 = iigs.ticks()
    n = 0
    k = 0
    while n < UPDATES:
        vbl()
        poke(PAL + 2, turns[n % 8])
        for i in range(BALLS):
            draw(imgs[i], XS[i][k], YS[i][k])
        if n % 2:
            poke(spots[n % 60], streak)
        n += 1
        k += 1
        if k == STEPS:
            k = 0
    return n, iigs.ticks() - t0

n, t = animate(imgs, XS, YS, turns)
iigs.text()
print(n, 'updates in', t, 'frames:', n * 60 // t, 'a second,', t * 100 // n, 'hundredths of a frame each')
