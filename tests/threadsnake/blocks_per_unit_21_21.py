# 21 nested loops, then a def nesting 21 more inside them: each unit is
# at CPython 3.13's limit, and both compile (#59).
for _ in [0]:
 for _ in [0]:
  for _ in [0]:
   for _ in [0]:
    for _ in [0]:
     for _ in [0]:
      for _ in [0]:
       for _ in [0]:
        for _ in [0]:
         for _ in [0]:
          for _ in [0]:
           for _ in [0]:
            for _ in [0]:
             for _ in [0]:
              for _ in [0]:
               for _ in [0]:
                for _ in [0]:
                 for _ in [0]:
                  for _ in [0]:
                   for _ in [0]:
                    for _ in [0]:
                     def f():
                      for _ in [0]:
                       for _ in [0]:
                        for _ in [0]:
                         for _ in [0]:
                          for _ in [0]:
                           for _ in [0]:
                            for _ in [0]:
                             for _ in [0]:
                              for _ in [0]:
                               for _ in [0]:
                                for _ in [0]:
                                 for _ in [0]:
                                  for _ in [0]:
                                   for _ in [0]:
                                    for _ in [0]:
                                     for _ in [0]:
                                      for _ in [0]:
                                       for _ in [0]:
                                        for _ in [0]:
                                         for _ in [0]:
                                          for _ in [0]:
                                           print('inner', 21 + 21)
                     f()
