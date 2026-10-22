from deck import screen, wm, widgets, start, Window, on_key, run, quit as dquit
IX = wm.INSET_X
IY = wm.INSET_Y
CS = 16
COLS = 10
ROWS = 9
MINES = 16
FLAG = chr(70)
COUNT = 0
class Board(widgets.Widget):
 """The grid: click a cell to uncover it."""
 def __init__(self, x, y, on_change=None):
  widgets.Widget.__init__(self, x, y, COLS * CS, ROWS * CS)
  self.on_change = on_change
  self.flagmode = False
  self.new()
 def new(self):
  global COUNT
  COUNT = COUNT + 1
  n = COLS * ROWS
  self.cells = [0] * n
  self.state = [0] * n
  self.flags = 0
  self.hidden = n
  self.over = False
  self.won = False
  self.placed = False
  self.seed = COUNT * 7919 + 13
  self.redraw()
  self.tell()
 def place(self, skip):
  n = COLS * ROWS
  s = self.seed
  k = 0
  while k < MINES:
   s = (s * 251 + 97) % 65521
   i = s % n
   if i != skip and self.cells[i] != 9:
    self.cells[i] = 9
    k = k + 1
  self.seed = s
  for i in range(n):
   if self.cells[i] == 9:
    continue
   c = 0
   for j in self.near(i):
    if self.cells[j] == 9:
     c = c + 1
   self.cells[i] = c
  self.placed = True
 def reveal(self, i):
  if self.over or self.state[i] != 0:
   return
  if not self.placed:
   self.place(i)
  ch = []
  if self.cells[i] == 9:
   self.over = True
   self.won = False
   for j in range(COLS * ROWS):
    if self.cells[j] == 9:
     self.state[j] = 3
     ch.append(j)
    elif self.state[j] == 1:
     self.state[j] = 4
     ch.append(j)
   if i not in ch:
    ch.append(i)
   for k in ch:
    self.paint_cell(k)
   self.tell()
   return
  st = [i]
  while st:
   k = st.pop()
   if self.state[k] != 0:
    continue
   self.state[k] = 2
   self.hidden = self.hidden - 1
   ch.append(k)
   if self.cells[k] == 0:
    for j in self.near(k):
     if self.state[j] == 0:
      st.append(j)
  for k in ch:
   self.paint_cell(k)
  if self.hidden <= MINES:
   self.over = True
   self.won = True
   for j in range(COLS * ROWS):
    if self.state[j] == 0:
     self.state[j] = 1
     self.paint_cell(j)
   self.flags = MINES
  self.tell()
 def near(self, i):
  r = i // COLS
  c = i % COLS
  out = []
  for dr in (-1, 0, 1):
   for dc in (-1, 0, 1):
    if dr == 0 and dc == 0:
     continue
    rr = r + dr
    cc = c + dc
    if 0 <= rr < ROWS and 0 <= cc < COLS:
     out.append(rr * COLS + cc)
  return out
 def paint(self):
  for i in range(COLS * ROWS):
   self.paint_cell(i)
 def paint_cell(self, i):
  win = self.win
  r0 = win.rect
  x0 = r0[0] + IX + self.x
  y0 = r0[1] + IY + self.y
  c = i % COLS
  r = i // COLS
  x = x0 + c * CS
  y = y0 + r * CS
  st = self.state[i]
  v = self.cells[i]
  if st == 0:
   screen.fill(x, y, CS, CS, screen.DIM, win)
   screen.frame(x, y, CS, CS, screen.ACCENT, win)
  elif st == 1:
   screen.fill(x, y, CS, CS, screen.DIM, win)
   screen.frame(x, y, CS, CS, screen.ACCENT, win)
   screen.text(x + 5, y + 4, FLAG, screen.WARN, screen.DIM, None, win)
  elif st == 3:
   screen.fill(x, y, CS, CS, screen.WARN, win)
   screen.text(x + 5, y + 4, FLAG, screen.BG, screen.WARN, None, win)
  elif st == 4:
   screen.fill(x, y, CS, CS, screen.DIM, win)
   screen.text(x + 4, y + 4, chr(88), screen.ACCENT, screen.DIM, None, win)
  else:
   screen.fill(x, y, CS, CS, screen.DIM, win)
   screen.fill(x + 1, y + 1, CS - 2, CS - 2, screen.BG, win)
   if v == 9:
    screen.text(x + 4, y + 4, chr(42), screen.WARN, screen.BG, None, win)
   elif v > 0:
    screen.text(x + 4, y + 4, str(v), screen.FG, screen.BG, None, win)
 def on_down(self, x, y):
  if self.over:
   return
  c = x // CS
  r = y // CS
  if c < 0 or c >= COLS or r < 0 or r >= ROWS:
   return
  i = r * COLS + c
  if self.flagmode:
   self.toggle_flag(i)
  else:
   self.reveal(i)
 def toggle_flag(self, i):
  if self.over or self.state[i] >= 2:
   return
  if self.state[i] == 0:
   if self.flags >= MINES:
    return
   self.state[i] = 1
   self.flags = self.flags + 1
  else:
   self.state[i] = 0
   self.flags = self.flags - 1
  self.paint_cell(i)
  self.tell()
 def tell(self):
  if self.on_change is not None:
   self.on_change(self)
 def toggle_mode(self):
  self.flagmode = not self.flagmode
  self.tell()
 def on_key(self, code, mods):
  if code == 102:
   self.toggle_mode()
   return True
  if code == 110:
   self.new()
   return True
  return False
def show(bd):
 s = 'FLAG ' if bd.flagmode else 'OPEN '
 s = s + 'flags %d/%d' % (bd.flags, MINES)
 if bd.over:
  s = 'YOU WIN! click NEW' if bd.won else 'BOOM!  click NEW'
 lab.set(s)
def main():
 global lab
 start(320, 'amber')
 w = Window('MINESWEEPER', 60, 4, 200, 190, on_close=dquit)
 b = Board(0, 0)
 w.add(b)
 lab = w.add(widgets.Label('', 0, 146))
 w.add(widgets.Button('NEW', 0, 156, on_click=b.new))
 w.add(widgets.Button('FLAG', 40, 156, on_click=b.toggle_mode))
 b.on_change = show
 show(b)
 on_key(b.on_key)
 run()
