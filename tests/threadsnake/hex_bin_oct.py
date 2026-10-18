# hex, bin and oct (U0: a NameError in Maddy's boids run).
print(hex(0), hex(255), hex(-255), hex(1073741823), hex(-1073741824))
print(oct(0), oct(8), oct(-8), oct(1073741823), oct(-1073741824))
print(bin(0), bin(5), bin(-5), bin(1073741823), bin(-1073741824))
print(hex(True), bin(False), oct(True))
print(hex(0xC02E), bin(0b1011), oct(0o777))
print(type(hex(1)).__name__, int(hex(48879), 16))
for f in (hex, oct, bin):
    try:
        f('1')
    except TypeError as e:
        print(e)
    try:
        f(None)
    except TypeError as e:
        print(e)
try:
    hex()
except TypeError as e:
    print(e)
try:
    bin(1, 2)
except TypeError as e:
    print(e)
