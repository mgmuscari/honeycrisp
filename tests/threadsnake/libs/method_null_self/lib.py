def f(*a, **k):
    return a, sorted(k.items())
def two(a, b=5):
    return a * 10 + b
class K:
    def __init__(self, v):
        self.v = v
    def get(self, n):
        return self.v + n
