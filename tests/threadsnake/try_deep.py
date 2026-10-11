# T3 U2: a 500-deep raise-and-catch chain unwinds in the heap: each level
# catches and raises again, and the native stack is flat after (a deep
# repr still has its room).
# frames: 6000
# torture: skip (try_deep_small.py is its torture twin)
def down(n):
    if n == 0:
        raise ValueError(0)
    try:
        down(n - 1)
    except ValueError as e:
        raise ValueError(e.args[0] + 1)
try:
    down(500)
except ValueError as e:
    print('top', e)
def deep(n):
    try:
        if n:
            return deep(n - 1)
        raise KeyError('bottom')
    finally:
        pass
for i in range(30):
    try:
        deep(400)
    except KeyError as k:
        pass
print('again', k if False else 'ok')
x = []
for i in range(500):
    x = [x]
print(len(repr(x)))
