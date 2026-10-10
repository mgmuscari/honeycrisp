# A set of tuples, strs or frozensets iterates in a different order from
# CPython's: their hashes differ (ints hash as CPython's, so int sets
# match). The corpus prints such sets through sorted().
# iigs: {(5, 6), (3, 4), (1, 2)}
print({(1, 2), (3, 4), (5, 6)})
