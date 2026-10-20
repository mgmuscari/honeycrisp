# The collector doesn't move objects (deviations: "Memory is the IIgs's").
# Churn leaves the free space in pieces, so a list grown to tens of KB
# after it can find no piece that big: MemoryError, with plenty free.
# CPython, whose lists can be anywhere, prints the length.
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
