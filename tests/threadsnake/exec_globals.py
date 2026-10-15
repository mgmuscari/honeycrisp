# exec() with a dict of globals runs there (T6a U2; refused, a deviation,
# until modules).
d = {}
exec("x = 1", d)
print(d['x'], 'x' in globals())
