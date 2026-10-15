class Names:
    def __getitem__(self, i):
        return 'ab'[i]
a = 1
b = 2
__all__ = Names()
