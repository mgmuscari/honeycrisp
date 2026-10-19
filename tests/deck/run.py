"""deck's cases on CPython alone, with the fake iigs: the quick loop.
    python3 tests/deck/run.py [NAME-PREFIX...]
The full check (each case on the machine too, screens compared) is
cargo test --release --test threadsnake_deck.
"""
import os
import subprocess
import sys

here = os.path.dirname(os.path.abspath(__file__))
repo = os.path.normpath(os.path.join(here, '..', '..'))
env = dict(os.environ, PYTHONPATH=os.path.join(here, 'fake') + os.pathsep + os.path.join(repo, 'libs'), DECK_REPO=repo)
want = sys.argv[1:]
bad = 0
for name in sorted(os.listdir(os.path.join(here, 'cases'))):
    if not name.endswith('.py') or want and not any(name.startswith(w) for w in want):
        continue
    try:
        p = subprocess.run([sys.executable, '-B', '-s', os.path.join(here, 'cases', name)], env=env, capture_output=True, text=True, timeout=60)
    except subprocess.TimeoutExpired:
        bad += 1
        print('FAIL', name, '(over 60 s)')
        continue
    if p.returncode:
        bad += 1
        print('FAIL', name)
        print(p.stdout[-2000:] + p.stderr[-2000:])
    else:
        print('ok  ', name)
sys.exit(1 if bad else 0)
