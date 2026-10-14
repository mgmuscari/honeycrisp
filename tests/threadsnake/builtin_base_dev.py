# A builtin type as a base is refused (U17, mailbox #6 Q1,
# docs/threadsnake-deviations.md): class L(list) and type('L', (list,), {})
# are TypeErrors. CPython makes them (bool and range it refuses too, in
# other words). object and the exception classes are bases as CPython's.
# iigs: list Threadsnake can't subclass the builtin type 'list'
# iigs: dict Threadsnake can't subclass the builtin type 'dict'
# iigs: str Threadsnake can't subclass the builtin type 'str'
# iigs: int Threadsnake can't subclass the builtin type 'int'
# iigs: tuple Threadsnake can't subclass the builtin type 'tuple'
# iigs: set Threadsnake can't subclass the builtin type 'set'
# iigs: frozenset Threadsnake can't subclass the builtin type 'frozenset'
# iigs: bool Threadsnake can't subclass the builtin type 'bool'
# iigs: range Threadsnake can't subclass the builtin type 'range'
# iigs: type() Threadsnake can't subclass the builtin type 'list'
# iigs: mixed Threadsnake can't subclass the builtin type 'dict'
# iigs: object ok ValueError ok
def t(name, f):
    try:
        f()
        print(name, 'made')
    except TypeError as e:
        print(name, e)
def mk(b):
    def f():
        class X(b):
            pass
    return f
for b in (list, dict, str, int, tuple, set, frozenset, bool, range):
    t(b.__name__, mk(b))
t('type()', lambda: type('L', (list,), {}))
class M:
    pass
def mixed():
    class Y(M, dict):
        pass
t('mixed', mixed)
class O(object):
    pass
class V(ValueError):
    pass
print('object', 'ok' if O() else '', 'ValueError', 'ok' if V() is not None else '')
