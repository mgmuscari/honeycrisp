# #58.1's pin (the reviewer's rv_a): __enter__'s wrong arity is the op's,
# not the with region's, so __exit__ doesn't run and swallow it.
class CM:
    def __enter__():
        return 1
    def __exit__(s, *a):
        print('exit')
        return True
try:
    with CM():
        print('body')
    print('after')
except TypeError:
    print('TE')
