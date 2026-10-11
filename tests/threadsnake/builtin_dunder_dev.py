# A builtin type's dunder called as a method (d.__setitem__(k, v),
# d.__getitem__(k), (1).__add__(2)) works in CPython; Threadsnake's
# builtin types have no such attributes (a pinned deviation, #37).
# iigs: AttributeError 'dict' object has no attribute '__setitem__'
# iigs: AttributeError 'int' object has no attribute '__add__'
d = {}
try:
    d.__setitem__('k', 1)
    print(d)
except AttributeError as e:
    print('AttributeError', e)
try:
    print((1).__add__(2))
except AttributeError as e:
    print('AttributeError', e)
