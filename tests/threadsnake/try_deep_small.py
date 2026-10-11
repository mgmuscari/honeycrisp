# try_deep.py at a tenth, for the torture run (a collection at every
# allocation): a 50-deep raise-and-catch chain, finally blocks, a repr.
# frames: 6000
def down(n):
    if n == 0:
        raise ValueError(0)
    try:
        down(n - 1)
    except ValueError as e:
        raise ValueError(e.args[0] + 1)
try:
    down(50)
except ValueError as e:
    print('top', e)
def deep(n):
    try:
        if n:
            return deep(n - 1)
        raise KeyError('bottom')
    finally:
        pass
for i in range(3):
    try:
        deep(40)
    except KeyError as k:
        pass
print('again', k if False else 'ok')
x = []
for i in range(50):
    x = [x]
print(len(repr(x)))
