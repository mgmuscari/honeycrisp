# The iigs module is the machine's own (T6b): Threadsnake has it, CPython
# hasn't (ModuleNotFoundError). docs/threadsnake-deviations.md, "The iigs
# module".
try:
    import iigs
    print('iigs', iigs.__name__, callable(iigs.plot))
except ImportError as e:
    print(type(e).__name__)
# iigs: iigs iigs True
