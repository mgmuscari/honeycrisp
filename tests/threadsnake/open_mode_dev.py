# open() only reads in Threadsnake (T6a U5; docs/threadsnake-deviations.md):
# a mode that writes is a ValueError, before the path is looked at.
# iigs: ValueError: Threadsnake's open() only reads: mode 'w'
open('/no_such_dir_t6a/x.txt', 'w')
