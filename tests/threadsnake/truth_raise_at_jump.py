# #10's first discriminating pin (#47.1, #49, the verifier's p47): a
# conditional jump can be a try region's LAST instruction, so __bool__'s
# TypeError must be raised AT the jump (dn_truthret's @start), or the
# handler is missed. CPython prints both lines.
class B:
    def __bool__(s): return 1
try:
    if B(): pass
except TypeError:
    print('caught')
def f():
    try:
        if B(): pass
    except TypeError:
        print('caught in f')
f()
