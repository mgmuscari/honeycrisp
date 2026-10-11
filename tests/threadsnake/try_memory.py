# A MemoryError is caught, and what the frames it left held is free
# again: twice over, then three more big strs. CPython, with
# gigabytes, holds all 100.
# iigs: caught 2
# iigs: 3
# frames: 8000
def hog():
    keep = []
    for i in range(100):
        keep.append(str(i) * 30000)
    return len(keep)
n = 0
for i in range(2):
    try:
        hog()
    except MemoryError:
        n += 1
print("caught", n)
print(len(["y" * 60000, "z" * 60000, "w" * 60000]))
