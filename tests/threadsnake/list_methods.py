# List, tuple and range methods; attributes; bound methods.
a = [3, 1, 2]
a.append(5)
a.extend([8, 7])
a.extend("xy")
a.extend(range(2))
a.insert(0, -1)
a.insert(100, "end")
a.insert(-2, "mid")
print(a, len(a))
print(a.pop(), a.pop(0), a.pop(-3), a)
a.remove("x")
print(a, a.index(5), a.index(1, 2), a.count(1), [1, 1, 2, 1].count(1))
b = [5, 2, 9, 1, 5, 6]
b.sort()
print(b)
b.sort(reverse=True)
print(b)
b.reverse()
print(b, b.copy(), b.copy() is b)
c = b
c.clear()
print(b, c)
words = ["pear", "apple", "fig", "banana"]
words.sort()
print(words)
pairs = [(2, "b"), (1, "z"), (2, "a"), (1, "a")]
pairs.sort()
print(pairs)
big = list(range(300, 0, -3))
big.sort()
print(big[:5], big[-3:], len(big))
mixed = [3, True, 0, False, 2]
mixed.sort()
print(mixed)
t = (1, 2, 3, 2)
print(t.index(2), t.count(2), t.index(2, 2))
r = range(0, 20, 4)
print(r.start, r.stop, r.step, r.index(8), r.count(8), r.count(9), range(5).start)
s = slice(1, 10)
print(s.start, s.stop, s.step)
f = a.append
f(99)
print(a)
m = [].append
print(m == m, [1].count(1) == 1)
n = []
for i in range(5):
    n.append(i * i)
print(n)
n.sort(reverse=True)
print(n)
print([1, 2].index(2, -1), [1, 2, 3].index(3, 0, 3))
q = [1, 2, 3]
q.extend(q)
print(q)
q.insert(0, q.pop())
print(q)
