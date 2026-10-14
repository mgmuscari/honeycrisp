# __format__ and __class__ on builtin values and types (T5 U6, mailbox
# #17, #21): a user __format__ that hands off.
print(int.__format__(5, 'x'), (5).__format__('>3'), 'a'.__format__('^5'), str.__format__('b', '>2'))
print(True.__format__(''), [1].__format__(''), list.__format__([2], ''), object.__format__(3, ''))
print((5).__class__, 'a'.__class__.__name__, None.__class__, int.__class__, [].__class__, True.__class__)
class N:
    def __init__(self, n):
        self.n = n
    def __format__(self, spec):
        return 'N' + int.__format__(self.n, spec)
class S(N):
    def __format__(self, spec):
        return '[' + super().__format__(spec) + ']'
class O:
    def __format__(self, spec):
        return object.__format__(self, '')[:10] if not spec else spec
print(f'{N(255):x}', format(S(7), '03'), '{:>4}'.format(N(1)), f'{O()}', f'{O():z}')
try:
    'x'.__format__('d')
except ValueError as e:
    print('ValueError:', e)
print((3).__class__.__name__, (3).__class__(7))
