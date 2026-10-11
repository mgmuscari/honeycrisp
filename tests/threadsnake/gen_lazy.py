# The short-circuiting consumers stop early, as CPython's do: any, all,
# `in`, unpacking (one past), zip (at the shortest).
def count():
    i = 0
    while True:
        print("gave", i)
        yield i
        i += 1

print(any(count()))
print(3 in count())

def noisy(n):
    for i in range(n):
        print("item", i)
        yield i

print(all(noisy(3)))
print(list(zip(noisy(5), "ab")))
print(list(zip("ab", noisy(5))))
it = noisy(5)
for pair in enumerate(it):
    print(pair)
    if pair[0] == 1:
        break
print(next(it))
