# U3: deck.font's faces, built from iigs.font(): thin (the built-in),
# bold, and a 12-row display face; measure().
from deck import font, screen
screen.start(320, 'neon')
b = font.bold()
d = font.display()
print(len(b), len(d), font.height(b), font.height(d), font.height(None))
print(font.measure('deck'), font.measure('two\nlines!', d), font.measure(''))
i = ord('I') - 32
print(list(font.thin()[i * 8:i * 8 + 8]), list(b[i * 8:i * 8 + 8]))
print(b is font.bold(), d is font.display())
screen.text(4, 4, 'Bold face', screen.FG, screen.BG, b)
screen.text(4, 20, 'Display', screen.ACCENT, None, d)
screen.text(4, 40, 'thin', screen.FG, None, font.thin())
