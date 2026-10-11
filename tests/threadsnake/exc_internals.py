# Deviations of T3 U2 (docs/threadsnake-deviations.md): an exception's
# __traceback__ reads None (its traceback is the unwinder's, of frames,
# not yet for programs), and a SyntaxError's str() is its message alone
# (CPython adds the file and line).
try:
    1 // 0
except ZeroDivisionError as e:
    print(e.__traceback__ is None)
try:
    exec('x = (')
except SyntaxError as e:
    print(e)
# iigs: True
# iigs: '(' was never closed
