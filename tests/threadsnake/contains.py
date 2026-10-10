# in, not in, is, is not, and chains of comparisons with them.
print(1 in [1, 2], 3 in [1, 2], 3 not in [1, 2])
print(2 in (1, 2), "b" in ("a", "b"), [1] in [[1], 2])
print("bc" in "abc", "" in "abc", "abcd" in "abc", "x" not in "abc")
print(3 in range(0, 10, 3), 4 in range(0, 10, 3), -3 in range(0, -10, -3))
print(10 in range(10), True in range(2), "a" in range(3))
print(True in [1], 0 in [False], None in [None])
x = [1]
y = x
print(x is y, x is [1], x is not y, None is None, None is not None)
print(True is True, x is None, None is not True)
print(1 < 2 in [2], 1 in [1] in [[1]], 1 < 2 < 3 in (3,), 3 > 2 not in [2])
a = 5
print(0 < a < 10, 0 < a > 10, a in [5] in [[5]] in [[[5]]])
r = range(100, 0, -7)
print(2 in r, 9 in r, 100 in r, 0 in r)
print(not 1 in [1], not 1 not in [1])
lst = [[1, 2], (3, 4), "56"]
print((3, 4) in lst, [1, 2] in lst, "56" in lst, "5" in lst)
