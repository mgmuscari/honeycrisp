# A dict changed while it is iterated, the same size each pass: CPython
# compacts its entries when they are used up, and the iterator stops
# at the end of the compacted ones (dictobject.c's sizes, mailbox #20).
d = {0: 0, 1: 1, 2: 2}
seen = []
for k in d:
    seen += [k]
    del d[k]
    d[k + 100] = 1
print(len(seen), seen, d)
