# T6a U6, deviations (docs/threadsnake-deviations.md): a module's file is
# its path on the disk ('/greet.py'), so its repr and ImportError's text
# name that, where CPython names the host's path. A circular pair in
# sys.path[0] gets 3.13's "consider renaming" words; one in a package,
# its "partially initialized" words (U7, reviewer #20).
# iigs: <module 'greet' from '/greet.py'> /greet.py
# iigs: cannot import name 'Y' from 'circ_a' (consider renaming '/circ_a.py' if it has the same name as a library you intended to import)
# iigs: cannot import name 'X' from partially initialized module 'circ.x' (most likely due to a circular import) (/circ/x.py)
# iigs: ImportError: cannot import name 'nope' from 'greet' (/greet.py)
import greet
print(greet, greet.__file__)
import circ_a
try:
    import circ.x
except ImportError as e:
    print(e)
from greet import nope
