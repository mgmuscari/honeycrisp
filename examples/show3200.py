# show3200.py: a 3200-colour picture (Threadsnake graphics U9).
#
# Super hi-res has 16 palettes of 16 colours, and each line names one.
# iigs.show3200 rewrites the palettes as the beam draws, so every one of
# the 200 lines gets its own 16 colours: 3200 on the screen at once.
#
# Here the picture is 16 upright bands, band i drawn in colour i on every
# line; only the palettes change. Line y's colour i is a gradient in all
# three channels: green rises down the screen, blue turns one step a
# line, and red climbs across the bands and turns every 25 lines. So the
# bands run in diagonal rainbows over a green dawn, nearly every one of
# the 3200 colours its own.
#
# Run it on the machine: load it, then run(). Building the palettes takes
# about 12 seconds (3,200 entries, in Python); any key ends the show.
import iigs

print('building 3200 colours...')
pal = bytearray(6400)               # line y's 16 colours at y * 32, $0RGB
o = 0
for y in range(200):
    g = (y * 16 // 200) << 4        # green: the low byte's high nibble
    r = y // 25
    for i in range(16):
        pal[o] = g | (i + y) & 15             # green, blue
        pal[o + 1] = (i * 2 + r) & 15         # red
        o += 2

row = bytearray(160)
for b in range(160):
    row[b] = (b // 10) * 17         # both pixels of byte b: colour b // 10
px = row * 200                      # 32,000 bytes: every line the same

print('any key ends it')
iigs.show3200(px, pal)
iigs.text()
