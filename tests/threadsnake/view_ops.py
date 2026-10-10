# A dict's keys and items views combine with any iterable (dictviews_and ...)
d = {1: 0, 2: 0}
print(d.keys() & {1: 2}, d.keys() | [3], d.items() & [(1, 0)], d.keys() - "x", [2, 5] & d.keys(), (9,) | d.keys())
print(d.keys() ^ (2, 3), [1] - d.keys(), d.keys() <= {1, 2, 3}, d.keys() == {1, 2}, sorted(d.items() | set()))
