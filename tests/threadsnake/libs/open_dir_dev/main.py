# open() of a directory is OSError [Errno 21] in Threadsnake, where CPython
# raises its subclass IsADirectoryError (T6a U5; docs/threadsnake-deviations.md).
# iigs: OSError [Errno 21] Is a directory: 'sub_dir'
try:
    open('sub_dir')
except OSError as e:
    print(type(e).__name__, e)
