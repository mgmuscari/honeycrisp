# T4 U6e (#35): getattr, hasattr and delattr with a name the program never
# spelled (so never interned) still find it as a key in an instance's
# dict or a class's namespace; vars(o) of a fresh instance is its dict.
class C:
    pass
o = C()
o.seed = 0
key = 'q' + 'w' + 'e'
o.__dict__[key] = 'v'
print(sorted(o.__dict__), hasattr(o, key), getattr(o, key, 'missing'), getattr(o, key))
delattr(o, key)
print(sorted(o.__dict__), hasattr(o, key))
try:
    delattr(o, key)
except AttributeError as e:
    print('AttributeError', e)
p = C()
vars(p)['z'] = 9
print(p.z, vars(p) is p.__dict__)
q = C()
vars(q)['r' + 'x'] = 1
print(hasattr(q, 'r' + 'x'), getattr(q, 'r' + 'x'))
T = type('T', (), {'dy' + 'n': property(lambda self: 'dyn prop'), 'me' + 'th': lambda self: 'bound', 'pl' + 'ain': 1})
t = T()
t.__dict__['dy' + 'n'] = 'own'
print(getattr(t, 'dy' + 'n'), getattr(t, 'me' + 'th')(), getattr(T, 'pl' + 'ain'), hasattr(T, 'no' + 'pe'))
print(getattr(t, 'pl' + 'ain'), hasattr(t, 'zz' + 'z'))
