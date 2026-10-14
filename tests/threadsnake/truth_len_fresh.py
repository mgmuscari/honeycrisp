# NOT (and the jumps) pop x, then look up its __bool__ and __len__, which
# may allocate a key: x is held meanwhile (U16; under torture at 86eb620
# the __len__ frame got a freed self).
class Box:
    def __init__(self, *xs):
        self.xs = list(xs)
    def __len__(self):
        return len(self.xs)
print(not Box(), not Box(1))
if Box():
    print('never')
while Box():
    print('never')
print(Box(1) and 'and', Box() or 'or')
