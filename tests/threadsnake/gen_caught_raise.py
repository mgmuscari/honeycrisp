# A raise caught inside a for loop's body over a generator leaves the
# generator running; one caught outside the loop leaves it suspended,
# and it can be resumed.
def g():
    for i in range(3):
        yield i
    print("g done")

for x in g():
    try:
        raise ValueError(x)
    except ValueError as e:
        print("caught", e)

it = g()
try:
    for x in it:
        if x == 1:
            raise KeyError(x)
except KeyError:
    print("left at", x)
print(list(it))
