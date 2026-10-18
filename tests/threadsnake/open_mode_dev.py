# open() takes 'r', 'w' and 'a' (text) in Threadsnake (T6a U5, T7b U8;
# docs/threadsnake-deviations.md): another mode is a ValueError, before the
# path is looked at.
# iigs: ValueError: Threadsnake's open() reads, writes and appends text: mode 'w+'
open('/no_such_dir_t6a/x.txt', 'w+')
