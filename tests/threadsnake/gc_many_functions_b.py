# More live functions than the mark worklist holds (448), while garbage is
# made and freed: every collection overflows, rescans a heap with freed
# blocks in it, and keeps all 500. Each returns its own string. Split from
# gc_many_functions (T6b-0): the 500 defs are gc_many_functions_a; here the
# functions are made in a loop, as 500 defs and this loop together take
# 96% of the torture budget.
fs = []
i = 0
while i < 500:
    fs.append(lambda v='v' + str(i): v)
    i += 1
total = ''
i = 0
while i < 300:
    total = total + 'garbage' * 50
    total = ''
    i += 1
print(fs[0](), fs[123](), fs[447](), fs[448](), fs[499]())
