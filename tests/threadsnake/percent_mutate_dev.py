# str % a mapping whose value's __str__ changes the mapping: <pmod>'s
# second pass looks every key up again (deviations: the NOPL format
# line's neighbour, "% looks a mapping's keys up twice").
d = {'n': 1}
class M:
    def __str__(self):
        d['n'] = 2
        return 'm'
d['x'] = M()
print('%(n)d %(x)s' % d)
# iigs: 2 m
