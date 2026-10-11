# T3 U2: assert raises AssertionError, with its message if given.
assert 1 == 1
assert [1], 'not raised'
try:
    assert 1 == 2
except AssertionError as e:
    print('plain', repr(e), e.args)
try:
    assert False, 'with ' + 'message'
except AssertionError as e:
    print('msg', e)
def f(x):
    assert x > 0, x
    return x
print(f(3))
try:
    f(-4)
except AssertionError as e:
    print('arg', e.args)
assert 0, ['last', 1]
