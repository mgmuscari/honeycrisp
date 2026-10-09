# Builds and drops 100,000 strings and as many frames: far more than the
# heap holds at once, so it needs many collections.
# frames: 60000
# torture: skip
def label(n):
    return "item " + str(n)

i = 0
kept = ""
total = 0
while i < 100000:
    s = label(i)
    total += len(s)
    if i % 20000 == 0:
        kept = kept + s + ";"
    i += 1
print(i, total)
print(kept)
