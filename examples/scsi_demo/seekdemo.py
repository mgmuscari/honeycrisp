"""The hard disk's seeks, to listen to: reads files spread over the 40SC."""
# On the disk examples/scsi_demo builds: HD1 and HD2 each hold three
# small files, a cylinder apart, at their start, middle and end
# (seekplan.FILES, with the cylinder each starts on). `import seekdemo`
# opens them in an order that mixes short seeks (a cylinder or two),
# medium ones (a quarter to half the stroke) and the full stroke, for
# about half a minute, saying each seek before it happens.
#
# An open reads the volume's directory first, from the drive's cache when
# it still holds it, else from the disk: HD1's is at cylinder 0, HD2's at
# its start (390). So a move to the other volume always lands on its
# start files, beside its directory: a trip there costs a step of a
# cylinder or two at most and changes no seek's kind. The full stroke is
# HD2's end back to HD1's start. (The drive may also add a one-cylinder
# step of its own as it reads ahead.)
import seekplan

FILES = seekplan.FILES
# By index into FILES: HD1 start 0-2, middle 3-5, end 6-8; HD2 start
# 9-11, middle 12-14, end 15-17.
ORDER = [0, 2, 5, 8, 9, 11, 14, 17, 1, 4, 7, 10, 13, 16, 0, 6, 3, 11, 15, 2, 9, 17]
ROUNDS = 5


def kind(d):
    if d <= 10:
        return 'short'
    if d >= 700:
        return 'long'
    return 'medium'


def go(at, cyl, what):
    if cyl != at:
        print('seek: ' + kind(abs(at - cyl)) + ' (' + str(abs(at - cyl)) + ' cyl) ' + what)
    return cyl


def read(path):
    f = open(path)  # reads the file (2 KB): the seeks are here
    f.read()
    f.close()


def main():
    print('seek demo: ' + str(len(ORDER) * ROUNDS) + ' files')
    at = FILES[0][1]
    for r in range(ROUNDS):
        for i in ORDER:
            path = FILES[i][0]
            at = go(at, FILES[i][1], path)
            read(path)
    print('seek demo done')


main()
