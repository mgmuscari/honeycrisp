# list.sort(key=) takes the items out while the keys are computed, as
# listobject.c does (mailbox #39): the key sees an empty list.
d = [3, 1, 2]
def show(x):
    print(len(d), d)
    return x
d.sort(key=show)
print(d)
c = [3, 1, 2]
def clears(x):
    c.clear()
    return x
c.sort(key=clears)
print(c)
outer = [3, 1, 2]
inner = [9, 7, 8]
def nested(x):
    inner.sort(key=neg)
    return x
def neg(x):
    return -x
outer.sort(key=nested)
print(outer, inner)
e = []
e.sort(key=show)
print(e, sorted([2, 1], key=neg))
