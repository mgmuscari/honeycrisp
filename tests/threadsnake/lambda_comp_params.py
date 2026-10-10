# A lambda's own parameters inside a comprehension are its own, not the
# comprehension's hidden locals (mailbox #20; s1 was a silent wrong value).
print([z for z in range(2)])
print([(lambda i, b: i)(7, 8) for i in range(2)])
print([z for z in range(2)])
print([(lambda i: i)(7) for i in range(2)])
print([i for i in range(2)])
print([(lambda i=i: i)() for i in range(2)])
print([i for i in range(2)])
print([(lambda i=5: i)() for i in range(2)])
def w_p7():
    print([i for i in range(2)])
    print([(lambda i=i: i)() for i in range(2)])
w_p7()
print([i for i in range(2)])
print([f() for f in [lambda i=i: i for i in range(2)]])
