# A dunder that isn't a Python function (a builtin, a staticmethod ...)
# runs in CPython as the descriptor protocol makes it (len here: called
# with the other operand alone, 2). Threadsnake runs only a Python
# function as a dunder (a pinned deviation).
# iigs: TypeError a dunder must be a Python function in Threadsnake
class A:
    __add__ = len
try:
    print(A() + [1, 2])
except TypeError as e:
    print('TypeError', e)
