# Indentation edge cases: odd widths, comments at other indents, tabs,
# brackets and backslashes joining lines, one-line suites.
if True:
        if True:
            if 1:
                    x = 1
    # a comment at another indent
print(x)
total = (1 +
         2 +
   3)
print(total)
y = 1 + \
    2
print(y)
i = 0
while i < 5:
    i += 1
    if i == 1:
        pass
    elif i == 2:
        continue
    elif i == 3:
        pass
    else:
        if i == 5:
            break
    print("i", i)
print("end", i)
if 0:
    pass
elif 0:
    pass
print("empty branches")
a = b = c = 5
print(a, b, c)
n = 3
while n:
    n -= 1
    print(n)
if True:
	print("tab")
v = 10
while v > 0: v -= 3
print(v)
if v < 0: print("neg"); print("two")
