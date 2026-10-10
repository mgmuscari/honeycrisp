# str.rsplit: split from the right
print("a b  c ".rsplit(), "  a b c".rsplit(None, 1), "a b c".rsplit(maxsplit=1), "".rsplit(), "   ".rsplit())
print("a,b,,c".rsplit(","), "a,b,c".rsplit(",", 1), "a,b,c".rsplit(sep=",", maxsplit=0), ",a,".rsplit(","))
print("aaa".rsplit("aa"), "x--y--z".rsplit("--", 1), "abc".rsplit("abc"), "".rsplit(","), "a\tb\nc".rsplit(None, 5))
print(" a  b ".rsplit(None, 0), " a  b ".rsplit(None, 1), "a b".rsplit(" ", -1))
