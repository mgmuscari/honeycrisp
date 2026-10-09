# Names, assignment, if/elif/else, while, break, continue, booleans,
# None, and/or/not with short-circuit.
i = 0
total = 0
while i < 10:
    i += 1
    total = total + i
print(i, total)

# FizzBuzz without strings in the conditions
n = 1
while n <= 20:
    if n % 15 == 0:
        print("FizzBuzz")
    elif n % 3 == 0:
        print("Fizz")
    elif n % 5 == 0:
        print("Buzz")
    else:
        print(n)
    n += 1

# break, continue, while/else
k = 0
while True:
    k += 1
    if k % 2 == 0:
        continue
    if k > 7:
        break
    print("odd", k)
print("after", k)
j = 0
while j < 3:
    j += 1
else:
    print("else ran", j)
j = 0
while j < 3:
    j += 1
    if j == 2:
        break
else:
    print("not printed")
print("broke at", j)

# nested loops
a = 0
while a < 3:
    b = 0
    while b < 3:
        if b == a:
            b += 1
            continue
        print(a, b)
        b += 1
    a += 1

# booleans, None, truthiness
x = None
print(x, x == None, not x)
print(True and False, True or False, not True, not None)
print(0 or "", 0 or 5, 3 and 4, 0 and 7)
print(1 < 2 and 2 < 3, 1 > 2 or 2 > 3)
flag = False
if not flag:
    print("not flag")
if flag: print("one line, not printed")
else: print("one line else")

# short-circuit: the right side would fail
y = 0
print(y != 0 and 10 // y > 1)
print(y == 0 or 10 // y)
z = q = 7
print(z, q)
z -= 2; q *= 3
print(z, q)
q //= 4
q %= 3
print(q)
w = 10
w += w * 2
print(w)
