# A function under the module passes its child's globals on as globals
# (no free slots, no closure tuples per call: mailbox #22).
def outer(n):
    def inner(k):
        return len(str(k)) + n
    return inner(n * 10)
t = 0
for i in range(200):
    t += outer(i)
print(t)
