# map() is a generator here (the prelude's), so it has throw(), send()
# and close(); CPython's map object has none (an AttributeError).
# iigs: thrown ValueError: no
m = map(abs, [1, 2])
try:
    m.throw(ValueError('no'))
except ValueError as e:
    print('thrown ValueError:', e)
except AttributeError:
    print('no throw()')
