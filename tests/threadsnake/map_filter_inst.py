# U16b (the verifier's repro): map() and filter() take an instance whose
# class has __iter__ (or the old protocol's __getitem__), as CPython does.
class It:
    def __init__(self):
        self.i = 0
    def __iter__(self):
        return self
    def __next__(self):
        self.i += 1
        if self.i > 3:
            raise StopIteration
        return self.i
print(list(map(str, It())), list(filter(None, It())))
print(''.join(map(str, It())), str.join(',', map(str, It())))
print(list(map(lambda a, b: a + b, It(), It())))
class Seq:
    def __getitem__(self, i):
        if i > 2:
            raise IndexError
        return i * 10
print(list(map(str, Seq())), list(filter(lambda x: x > 0, Seq())))
class E(Exception):
    def __iter__(self):
        return iter(self.args)
print(list(map(str, E(1, 2))))
try:
    map(str, 5)
except TypeError as e:
    print(e)
