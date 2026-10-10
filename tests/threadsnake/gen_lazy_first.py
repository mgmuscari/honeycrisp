# The first generator use after boot is a sort keyed by a lambda over a
# star-passed generator: the helper (<via>) is compiled there, and the
# collect-at-every-allocation run must find everything it needs held
# (mailbox #87).
print(sorted(*[(x for x in [3, 1, 2])], key=lambda v: -v))
