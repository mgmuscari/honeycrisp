a = [1, 2, 3]
print(a, len(a), a[0], a[-1], a[1])
print([], [[]], [1, [2, [3, []]], 'x', "it's"])
b = [1,
     2,   # a comment inside brackets
     3,]
print(b == a, a != [1, 2], [1, 2] < [1, 3], [1] < [1, 0], [2] > [1, 9])
print([1, 2] + [3], [0] * 3, 2 * [1, 2], [5] * 0, [5] * -2)
c = a
a += [4]
print(c)
a += (5, 6)
a += 'xy'
print(c)
d = [1, 2]
e = d
d *= 2
print(e)
d = d + [9]
print(d, e)
print(list(), list(range(4)), list('abc'), list((1, 2)), list([3]))
n = 0
for x in [10, 20, 30]:
    n += x
print(n)
for x in []:
    print("never")
print(not not [], not not [0], len([[], []]))
if [None]:
    print("truthy")
m = [[1, 2], [3, 4]]
print(m[1][0], m[-1][-1])
def total(xs):
    s = 0
    for v in xs:
        s += v
    return s
print(total([1, 2, 3, 4]), total(range(5)))
print([True, False, None], [-1, 0], ['a\nb'])
print([1, 'a'] == [1, 'a'], [[1]] == [[1]], [1] == [True], [] == [])
print(range(10)[3], range(10)[-1], range(1, 10, 3)[2], range(10, 0, -2)[1])
print(range(3) == range(0, 3), range(0) == range(2, 1), range(1, 2, 5) == range(1, 3, 7))
