# 10 try statements nested in except bodies (two blocks each): CPython's
# most, and Threadsnake's.
try:
    raise ValueError
except ValueError:
    try:
        raise ValueError
    except ValueError:
        try:
            raise ValueError
        except ValueError:
            try:
                raise ValueError
            except ValueError:
                try:
                    raise ValueError
                except ValueError:
                    try:
                        raise ValueError
                    except ValueError:
                        try:
                            raise ValueError
                        except ValueError:
                            try:
                                raise ValueError
                            except ValueError:
                                try:
                                    raise ValueError
                                except ValueError:
                                    try:
                                        raise ValueError
                                    except ValueError:
                                        x = 1
print(x)
