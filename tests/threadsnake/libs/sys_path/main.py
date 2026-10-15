# T6a U8: the importer reads sys.path each time: an entry appended, and
# the list rebound to a new one (relative entries: from the disk's root
# here, from the script's folder on CPython).
import sys
try:
    import lone
except ModuleNotFoundError as e:
    print(e)
sys.path.append('sub')
import lone
print(lone.X)
sys.path = ['sub2'] + sys.path
import ltwo
print(ltwo.Y, sys.path[0])
