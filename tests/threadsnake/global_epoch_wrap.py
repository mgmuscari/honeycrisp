# T6a U3b: the global sites' epoch wraps after 65,536 changes to modules'
# keys; every code object's slots are emptied then (gl_scrub), so none
# reads a stale place. Reads before, across and after the wrap.
# frames: 14000
# torture: skip
x = 1
def rd():
    return x
print(rd())
g = globals()
for i in range(34000):
    g['k'] = i
    del g['k']
    if i == 16000:
        x = 2
        print(rd())
print(rd(), x)
x = 3
print(rd())
