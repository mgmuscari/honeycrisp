# A deviation (docs/threadsnake-deviations.md, "Sets of strs ... another
# order"): a str's hash isn't CPython's number, and that includes the empty
# str, whose hash CPython fixes at 0 in every process.
# iigs: False True
print(hash('') == 0, hash('') == hash(''[:0]))
