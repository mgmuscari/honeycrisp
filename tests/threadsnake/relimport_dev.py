# Relative imports aren't in Threadsnake (T6a U6; docs/threadsnake-
# deviations.md): `from . import x` is a SyntaxError, where CPython
# imports from the package (or, in a script, says there's none).
# iigs: SyntaxError: relative imports aren't in Threadsnake
from . import x
