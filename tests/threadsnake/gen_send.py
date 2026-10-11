# send(): the value of the yield expression; next() sends None.
def echo():
    got = yield "ready"
    while got != "stop":
        got = yield got * 2
    yield "stopped"

e = echo()
print(next(e))
print(e.send(3))
print(e.send("ab"))
print(e.send(5))
print(e.send("stop"))

def acc():
    total = 0
    while True:
        x = yield total
        if x is None:
            return total
        total += x

a = acc()
next(a)
for i in range(4):
    print(a.send(i))
print(next(a, "finished"))
