# T6a U2: the program is the module __main__, its globals a dict.
print(__name__)
print(__name__ == '__main__')
x = 1
g = globals()
print(type(g).__name__, g['x'], g['__name__'])
g['y'] = 5
print(y)
g['x'] = 7
print(x)
del g['y']
try:
    print(y)
except NameError as e:
    print(e)
len = 3
print(len)
del len
print(len([1, 2]))
try:
    del len
except NameError as e:
    print(e)
print('x' in globals(), 'len' in globals(), '__name__' in globals())
class C:
    z = x + 1
    def m(self):
        return x + C.z
print(C.z, C().m())
def outer():
    def inner():
        return x * 2
    return inner()
print(outer())
def setg():
    global w
    w = 'w'
setg()
print(w, globals()['w'])
print(sorted(k for k in globals() if not k.startswith('__')))
abcdefghijklmnopqrstu = 21
print(globals()['abcdefghijklmnopqrstu'])
globals()['zyxwvutsrqponmlkjihg'] = 20
print(zyxwvutsrqponmlkjihg)
