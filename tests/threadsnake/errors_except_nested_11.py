# 11 try statements nested in except bodies: SyntaxError, as CPython's.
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
                                        try:
                                            raise ValueError
                                        except ValueError:
                                            x = 1
print(x)
