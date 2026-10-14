# str % args runs each value's __str__ where CPython does: before an
# error further on (T5 U5c, mailbox #18, #19).
class P:
    def __str__(self):
        raise ValueError('from str')
class Q:
    def __str__(self):
        print('Q.str')
        return 'q'
def t(f, v):
    try:
        print(f % v)
    except (ValueError, TypeError) as e:
        print(type(e).__name__, e)
t('%s %d', (P(), 'x'))
t('%s', (P(), 1))
t('%s %d', (Q(), 'x'))
t('%s %s %d', (Q(), Q(), None))
t('%s %s', (Q(), P()))
t('%s %s', (Q(),))
