# #58.1's pin (the reviewer's rv_b): __exit__'s wrong arity leaves no stale
# exception being handled (a bare raise after finds none).
class CM:
    def __enter__(s):
        return s
    def __exit__(s):
        pass
try:
    try:
        with CM():
            raise ValueError('v')
    except TypeError as e:
        print('TE', type(e.__context__).__name__)
    raise
except RuntimeError:
    print('RT')
except ValueError:
    print('stale ValueError')
