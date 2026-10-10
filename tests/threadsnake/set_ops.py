# Set operators: & | ^ - and the subset comparisons, for sets and frozensets.
a = {1, 2, 3, 4}
b = {3, 4, 5}
print(a & b, a | b, a ^ b, a - b, b - a, a & set(), set() | b)
f = frozenset({2, 3})
print(f & a, f | {9}, a & f, a - f, f ^ {3, 4}, f | a)
print(a <= a, a < a, f < a, f <= a, a >= f, a > f, b > a, {1} < {1, 2}, set() <= f, a == {4, 3, 2, 1})
print({1, 2} & {2: "x", 1: "y"}.keys(), {1: 0}.keys() | {5}, {7, 8} - {8: 0}.keys())
c = {1, 2}
d = c
c |= {3}
c &= {1, 3, 5}
c -= {5}
c ^= {7, 1}
print(c, d, c is d)
g = frozenset({1})
h = g
g |= {2}
print(g, h, g is h)
