# The collector doesn't move objects (deviations: "Memory is the IIgs's").
# Churn leaves the free space in pieces, so a list grown to tens of KB
# after it can find no piece that big: MemoryError, with plenty free.
# CPython, whose lists can be anywhere, prints the length.
# Deterministic: the oracle boots a fresh machine for each program and
# the emulator is exact, so only this file's own allocations decide it
# (10 of 10 runs alongside the other _dev programs, mailbox #27). Whether
# n=3000 fails does depend on that history (2,600 passed when measured), so
# a change to how the interpreter allocates can make this print the
# length. If it does: fragmentation moved, so re-pick n; or, if objects
# can now move or big ones have their own heap, delete this deviation.
# torture: skip
# iigs: MemoryError
def sub(o):
    p = ['[']
    for v in o:
        p.append(str(v))
    p.append(']')
    return ''.join(p)


def g(o):
    parts = ['[']
    for v in o:
        parts.append(', ')
        parts.append(sub(v))
    parts.append(']')
    return ''.join(parts)


try:
    print(len(g([[k] for k in range(3000)])))
except MemoryError:
    print('MemoryError')
