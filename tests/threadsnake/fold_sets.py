# Int operators on literals fold at compile time, as CPython's AST
# optimizer folds them, so a set display of them is a constant and
# iterates in CPython's order.
print({8 + 0, 16 + 0, 0 + 0, 32, 1 << 6})
print({1 << 7, 2 ** 3, 3 * 3, -(-5), ~-2, 100 // 7, 100 % 7})
print({64, 1 + 2 * 3, (1 + 2) * 3, -1 - -1, 0 | 32, 33 & 31, 5 ^ 1})
print({+8, -(8), 2 ** 2 ** 2, 1 << 4 >> 1, 9 - 1})
s = {8 + 0, 16 + 0, 0 + 0, 32, 1 << 6, 128 + 0, 7, 64 - 1, 2 * 2, 255 + 1, 9, 10, 11, 12, 13, 14 + 0, 15, 17, 19, 23, 512 + 0}
print(s)
print(len(s))
x = 3
print({x + 0, 8 + 0, 16, 0})
print({8 + 0, 16, 0, x})
# what folds leaves errors for run time, as CPython does
print(1 if x else 1 // 0)
print({1, 2 ** 40 if x == 4 else 5, 3})
print(2 + 3, -(-(1 << 29)), 7 // -2, -7 % 3)
print(1 // 0)
