# Using Honeycrisp

The web page and the desktop app: power, keys and mouse, disks, the library, hard disks, looks and settings.

---

## Using Honeycrisp {#contents}

Honeycrisp runs in two places: a web page, and a Mac app with a launcher and a command line. Both run the same machine.

### The web page

- [Power on](#power-on), [the machine's window](#machine-window), [activity lights](#lights)
- Menus: [File](#menu-file), [Machine](#menu-machine), [the others](#menu-others); [desktop icons](#icons)
- [Keyboard](#keyboard), [function keys](#f-keys), [mouse](#mouse), [joystick](#joystick)
- Phones: [layout](#phone), [key row](#key-row), [chords](#chords)
- Disks: [inserting](#disks), [blank disks](#blank-disks), [saving changes](#saving), [the Disk Library](#library)
- [Hard disks](#hard-disks), [hard-disk changes](#hd-changes), [ROMs](#roms)
- [Preferences](#prefs), [more Preferences](#prefs-2), [monitor looks](#looks), [full screen](#full-screen)
- [Getting Started](#coach), [phone tutorial](#tutorial), [what stays in your browser](#privacy)

### The Mac app

- [The launcher](#launcher), [its rows](#launcher-rows), [disk changes](#launcher-changes), [network and agent](#launcher-more)
- [The emulator window's keys](#app-keys)
- Command line: [basics](#cli), [disks](#cli-disks), [looks and faults](#cli-looks), [headless runs](#cli-headless), [modem and agent](#cli-more)

---

## Power On {#power-on}

Click **Power On** in the machine's window (or Machine > Power On). Sound starts with the machine: the click is what lets the browser play it. If the browser gives no sound, the info bar says "no sound" and the machine runs on the clock.

With no ROM chosen, Honeycrisp boots **Palimpsest**, its own ROM, to Threadsnake's `>>>` prompt. See [Palimpsest](30-palimpsest) and [Threadsnake](40-threadsnake).

New here? A first ten minutes: [try `6 * 7` at >>>](40-threadsnake#start), then [draw on super hi-res](50-iigs#drawing), then [get the deck library](60-deck#get-deck) and open a window.

What is in the machine (ROM, memory, accelerator, disks, board, hard disks) is listed above the button while it is off.

To turn it off: Machine > Power Off, the **Power Off** button, or the window's close box. If a disk or hard disk was written to, you are asked whether to save it first; Cancel keeps the machine running.

A ROM, board, memory or accelerator change takes effect at the next power on. Disks can go in and out while it runs.

Next: [the machine's window](#machine-window).

---

## The Machine's Window {#machine-window}

- **Title bar:** drag it to move the window. The close box powers off; the zoom box goes [full screen](#full-screen). Double-click the title bar to put the window back where it opens.
- **Info bar:** the ROM, memory, accelerator, frames per second (or a short note), and the [activity lights](#lights).
- **The screen:** click it to give it the keyboard.
- **Buttons:** Reset, Self-Test, Joystick, Monitor (next look), Tube (next age), Full Screen, Capture Mouse, Power Off.

Drag any edge or corner to resize; the picture keeps its shape inside. The page remembers the size and place. Machine > Reset Window Size forgets them.

---

## Activity Lights {#lights}

The info bar shows a lamp for each thing present:

- **D1, D2:** the drives, one colour for 3.5", another for 5.25".
- **HD0 to HD6:** each hard disk, by SCSI ID.
- **HS AA CD OH RD SD TR MR:** the modem's front panel, while the modem is on.

The Disk and Hard Disks icons on the desktop light up too while their drive works.

---

## The File Menu {#menu-file}

| Item | Does |
|---|---|
| Insert Disk 1... / 2... | choose a disk image for a drive |
| New Blank Disk 1... / 2... | [format an empty disk](#blank-disks) |
| Disk Library... | [disks from the library](#library) |
| Choose ROM... | [Apple's ROM](#roms) instead of Palimpsest |
| Attach Hard Disk... | [a hard disk](#hard-disks) on the SCSI card |
| New Blank Hard Disk... | a formatted, empty one |
| Choose SCSI ROM... | the card's ROM |
| Import Board Twin... | a [board profile](20-machine#board-faults) (.json) |
| Save Disk 1 / 2 Copy | download the disk as it is now |
| Eject Disk 1 / 2 | take it out (offers to save) |
| Forget Remembered Files | [clear this browser's copies](#privacy) |

---

## The Machine Menu {#menu-machine}

| Item | Does |
|---|---|
| Power On / Off | start or stop the machine |
| Reset (F12) | the Reset key |
| Self-Test (F7) | Control-Open-Apple-Option-Reset |
| Joystick Mode (F11) | [arrows are the stick](#joystick) |
| Capture Mouse | [lock the pointer](#mouse) to the machine |
| Full Screen (F8) | [the picture alone](#full-screen) |
| Reset Window Size | desktops only |
| Board Faults... | [break the board](20-machine#board-faults) |
| Preferences... | [settings](#prefs) |
| Modem... | [turn the modem on](20-machine#modem) |
| Modem Log | each call's lines, this visit |

Reset, Self-Test, Capture Mouse and Full Screen need the machine on.

---

## The Other Menus {#menu-others}

- **Honeycrisp:** About Honeycrisp, and Where to Get ROMs and Software (links only; the page hosts nothing).
- **Pythia:** Run Agent, KILL Agent (F5), Take Over / Resume (F4), End Session (F3), Show Agent Log, Save Run Logs, Pythia Settings. See [Pythia](80-pythia).
- **Monitor:** every monitor look (the one in use starred), Tube with its age (F9), and Faults..., which opens Preferences.
- **Help:** Honeycrisp Manual, Where to Get ROMs and Software, Keyboard and Mouse, Pythia Endpoints, and Getting Started (desktops) or Phone Tutorial (phones).

---

## Desktop Icons {#icons}

The column on the right: **ROM**, **Disk 1**, **Disk 2**, **Hard Disks**, **Monitor**, **Board**, **Pythia** and **Trash**.

- **Double-click** an icon (or select it and press Return) to open it: a window for the ROM, a disk, the hard disks or the monitor; the board editor; Pythia's settings.
- **Drop a file** on an icon to put it there.
- **Drop a file anywhere else** on the desktop and it goes where it looks like it belongs: `.json` is a board, 128K or 256K a ROM, 16K the SCSI ROM, a hard-disk image the SCSI card, anything else the first empty drive (drive 1 if both are full).
- **Drag** the ROM, a disk or the board to the **Trash** to remove it: a disk ejects (offering to save), the ROM goes back to Palimpsest, the board to stock.

---

## The Keyboard {#keyboard}

Click the screen first: it takes the keys only while it has focus.

- **Command** is Open-Apple. **Option** (Alt) is Option.
- Shift, Control and Caps Lock are themselves; the arrows, Return, Escape, Tab and Delete send their Apple II codes; the numeric keypad is the IIgs keypad.
- To press Control-Open-Apple-Reset, hold Control and Command and press F12.

The browser keeps Command-W, -T and -Q, and some function keys, whatever the page asks. Help > Keyboard and Mouse has a summary.

Next: [function keys](#f-keys).

---

## Function Keys {#f-keys}

| Key | Does |
|---|---|
| F3 | End the agent's session |
| F4 | Take over from the agent, or resume it |
| F5 | KILL the agent |
| F7 | Self-test |
| F8 | Full screen |
| F9 | Next tube age |
| F10 | Next monitor look |
| F11 | Joystick mode on or off |
| F12 | Reset |

They work while the screen has the keys. F3 to F5 are for [Pythia](80-pythia); they do nothing without an agent.

---

## The Mouse {#mouse}

The IIgs mouse follows your pointer over the screen: move to a spot and it goes there; click to press its button. When the guest draws its own pointer, the page hides yours over the screen.

Games that read the mouse's motion work better with it captured: **Capture Mouse** (the button, or the Machine menu) locks your pointer to the machine and sends raw movement. **Esc** lets it go.

On a phone, tapping the screen clicks the IIgs mouse there.

---

## Joystick Mode {#joystick}

**F11**, the Joystick button, or Machine > Joystick Mode turns it on and off; the menu stars it while on, and the page remembers the choice.

While it is on:

- the **arrow keys** push the stick fully left, right, up or down, and it springs back to the middle when you let go;
- **Open-Apple** and **Option** are buttons 0 and 1;
- the arrows are not sent as keys.

On a phone, long-press an arrow on the key row to hold the stick over; tap it to let go.

---

## On a Phone {#phone}

A touch screen up to 900 pixels wide, or any screen up to 600, gets one column: the screen, its buttons, and a [key row](#key-row) under them.

- **Menu**, in the menu bar, opens all the menus as a sheet.
- **keyboard**, on the key row, raises your phone's keyboard; what you type goes to the IIgs. While it is up, the buttons step aside so the screen and key row fit.
- Typing fast, or pasting, is fed to the machine one key at a time, as it reads them.
- Curly quotes and dashes become plain ASCII; other characters the IIgs lacks are dropped.

The first visit on a phone starts the [phone tutorial](#tutorial).

---

## The Key Row {#key-row}

The keys a phone's keyboard lacks:

- **esc**, **tab**, **return**, and the arrows **< ^ v >**;
- **ctrl**, **option**, **open-apple**, **shift**: modifiers, see [chords](#chords);
- **ctrl-c**: stops a running program. It goes in at once, even if the last key hasn't been read.
- **reset**: the Reset key, with any modifiers you have armed;
- **keyboard**: raises or lowers the phone's keyboard.

The keys never take focus, so the phone's keyboard stays up while you use them.

---

## Chords on a Phone {#chords}

Nothing is held on a touch screen, so modifiers stick:

- **Tap** ctrl, option, open-apple or shift: it applies to the next key, then lets go. Tap several to stack them.
- **Long-press** a modifier to lock it on across keys; tap it to unlock.
- **Long-press any other key** to hold it down (an arrow, for a joystick); tap it to let go.

**ctrl**, **open-apple**, then **reset** restarts the IIgs (Control-Open-Apple-Reset).

---

## Inserting Disks {#disks}

File > Insert Disk 1... or 2..., a drop on a Disk icon, or the Disk window (double-click the icon: Choose Disk...).

| Image | Size | Goes in |
|---|---|---|
| `.po` (ProDOS order) | 800K | the 3.5" drive |
| `.po` | 140K | the 5.25" drive |
| `.dsk`, `.do` (DOS order) | 140K | the 5.25" drive |
| `.2mg`, `.2img` | either | by the size inside |

Disk 1 and Disk 2 are each a 3.5" and a 5.25" drive in one: the size picks which. Anything else is refused with a reason.

Disks go in and out with the machine on or off. A disk inserted while it runs replaces the one there (offering to save its changes first).

Hard-disk images go on the [SCSI card](#hard-disks) instead.

---

## Blank Disks {#blank-disks}

File > New Blank Disk 1... or 2... (or New Blank... in a Disk window) makes a formatted, empty ProDOS disk and inserts it.

- **Size:** 5.25", 140K; or 3.5", 800K.
- **Volume name:** a letter, then letters, digits or periods; 15 at most; upper case (what you type is raised). The dialog says what's wrong as you type.

The disk is named after the volume (`BLANK.po`). It holds an empty name map, so Threadsnake can save any Python file name to it ([disks in Threadsnake](50-iigs)).

To keep what you write to it, [save a copy](#saving).

---

## Saving Changes {#saving}

A disk's changes live in the running machine. To keep them, download a copy:

- **File > Save Disk 1 Copy** (or 2), or **Save a Copy** in the Disk window: a download under the disk's name, as it is now.
- **Eject** or **Power Off** with a changed disk asks: Save, Don't Save, or Cancel. Save downloads it.

The remembered copy in this browser stays as the disk was when you inserted it. To carry changes to your next visit, insert the saved copy.

Leaving the page asks first while a hard disk has unsaved changes or Pythia's runs are unsaved.

---

## The Disk Library {#library}

File > Disk Library... lists disks you can put straight in a drive: programs and libraries for Threadsnake, such as deck and Minesweeper.

- Each disk shows its name, version, kind (library, app or data), size and a description.
- **Insert in Drive 1** or **Drive 2** fetches it and puts it in.
- Every disk is checked against the library's SHA-256 before it goes in.
- With files remembered, fetched disks are kept in this browser, so they work offline; the list shows "Offline" with the date it was last seen.
- A disk this Honeycrisp can't use is listed, greyed, with the reason.

**Library** is the list's URL. The default is `https://disks.ontologi.dev/library.json`; type another and press **Load** (or Return) to use it. The page asks the library nothing until this window opens.

---

## Hard Disks {#hard-disks}

Honeycrisp has Apple's SCSI card in slot 7, with up to seven hard disks (SCSI IDs 0 to 6). The card needs its ROM, 341-0437-A (16K), which you supply: File > Choose SCSI ROM... The card goes in only when a hard disk is attached.

- **File > Attach Hard Disk...**, or a drop on the Hard Disks icon: a partitioned image (`.hda`, `.img`), or a ProDOS volume (`.hdv`, or a `.po`/`.2mg` bigger than a floppy). It takes the lowest free ID.
- **File > New Blank Hard Disk...:** 20 MB (one volume), 40 MB as the Apple Hard Disk 40SC (two), 80 MB as the 80SC (three), or 160 MB (five). Volumes are at most 32 MB, named from one name and numbered (HD1, HD2...). It is saved as `.hda`.

Double-click the Hard Disks icon for its window: each disk by ID with **Remove** and **Save a Copy**, the card's ROM, New Blank... and Attach....

GS/OS needs Apple's SCSI drivers on its startup disk; ProDOS 8 and Palimpsest don't. See [the SCSI card](20-machine#scsi).

---

## Hard-Disk Changes {#hd-changes}

A hard disk goes on or comes off only with the power off. While the machine runs, attaching or removing one waits: the Hard Disks window says what will change "at the next restart" and offers **Restart Now** (Power Off, with its save offers, then Power On).

- **Save a Copy** downloads a disk in the form it came in: an `.hdv` comes back an `.hdv`. With files remembered, the copy kept in this browser becomes this one too.
- **Remove** offers to save a disk with changes first; the other disks keep their IDs.
- A disk over 64 MB says so while it is being remembered. If the browser runs out of room, the page says so: the disk is still attached, so save a copy to keep it.

---

## ROMs {#roms}

Palimpsest is built in and needs nothing. For Apple's ROM 01 or ROM 03 (to run GS/OS or Applesoft), you need your own dump: **File > Choose ROM...**, a drop on the ROM icon, or the ROM window's **Choose ROM...**.

A ROM is 128K (ROM 01) or 256K (ROM 03); anything else is refused. The new ROM is used at the next power on.

To go back, click **Use Palimpsest** in the ROM window, or drag the ROM icon to the Trash.

Where to find a ROM: Help > Where to Get ROMs and Software, and [ROM choices](20-machine#roms).

---

## Preferences {#prefs}

Machine > Preferences... **Accept** applies; **Cancel** drops the changes.

- **Memory:** 256K, 1.1 MB (a 1 MB card, the default), 4.1 MB or 8.1 MB.
- **Accelerator:** None, or a ZipGS model with its clock, cache and switches ([accelerators](20-machine#accelerators)).
- **Monitor** and **Tube:** the [looks](#looks).
- **Picture Faults** and **Sound Faults:** tick one to turn it on; its slider sets the strength, 0 to 2. See [CRT faults](20-machine#crt-faults) and [audio faults](20-machine#audio-faults).

Memory and accelerator changes take effect at the next power on; the rest at once.

Next: [more Preferences](#prefs-2).

---

## More Preferences {#prefs-2}

- **Drive Sound:** the hard disks' seeks and spindle. Volume 0 to 100% (50% as tuned, 0 silent), and where you hear the drive from: a bare drive, or a 40SC on the desk, in a small room, or under the desk.
- **Files:** "Remember ROM and disks on this browser" (on by default). Turning it off forgets them. **Forget Them Now** clears them at once.
- **Saved Setups:** settings by name. Type a name and click **Save As**; select one and click **Use** (or double-click it) to apply it; **Delete** removes it. A setup holds the settings (memory, looks, faults and the like), not the files.

---

## Monitor Looks {#looks}

How the screen is drawn. The machine underneath is the same; [Pythia](80-pythia) always sees clean pixels.

- **Monitor:** Clean pixels (the default), RGB color monitor (shadow mask), Trinitron (aperture grille), Composite color TV (slot mask), Green monochrome, Amber monochrome, Paper-white monochrome.
- **Tube:** New, Used, Worn, Failing: from steady to fringes, jitter and a rolling bar.

To change them: the Monitor and Tube buttons (or F10 and F9) step through them; the Monitor menu picks one; double-click the Monitor icon for a list; or Preferences. The Monitor icon is labelled with the look in use.

The page remembers your choice.

---

## Full Screen {#full-screen}

F8, the Full Screen button, the window's zoom box, or Machine > Full Screen shows the picture alone, as big as the display, kept sharp where that costs little. F8 or Esc comes back. The machine must be on.

---

## Getting Started {#coach}

On a desktop's first visit, a **Getting Started** panel floats at the right. It walks you through two parts:

1. Open the Disk Library, put deck in drive 1 and Minesweeper in drive 2, power on, start the game (`import MINES`, then `MINES.main()`) and play.
2. Set up [Pythia](80-pythia), have the agent make the game harder, and play that.

It moves on by itself as you do each step, and points at what to click; it never does a step for you. **Skip**, **Not Now** or the close box ends it; **Help > Getting Started...** brings it back.

The Pythia part makes paid calls to the model provider you choose.

---

## Phone Tutorial {#tutorial}

On a phone's first visit, a short tutorial shows how to use Honeycrisp there: Power On, typing, the key row, chords, the mouse, and the Menu. **Next** and **Back** move through it; **Skip** ends it. **Help > Phone Tutorial...** shows it again.

---

## What Stays in Your Browser {#privacy}

The page runs entirely in your browser. No file you load is sent anywhere.

- **Remembered files:** with Remember on (the default), your ROM, disks, board, SCSI ROM, hard disks and library downloads are kept in this browser's storage (IndexedDB), and come back on your next visit.
- **Settings** and saved setups are kept in this browser too.
- **File > Forget Remembered Files** (or Preferences > Forget Them Now) clears the files and the library's copies. Settings stay.
- In a private window, storage may not work: nothing is remembered.

The page connects to nothing on its own. The Disk Library fetches from its URL when you open it; [Pythia](80-pythia) calls only the endpoint you name, with your key; the [modem](20-machine#modem), if you turn it on, dials through your relay.

---

## The Launcher {#launcher}

On a Mac, `scripts/make-app.sh` builds **Honeycrisp.app** in `~/Applications`: the launcher, the emulator and the web relay. Or run it from the source tree:

```sh
cargo run --release --bin honeycrisp-launcher
```

The launcher keeps **machines**: saved configurations. The list on the left has **New**, **Duplicate** and **Delete**; click **Rename** by a machine's name to change it.

Pick one and click **Launch**: it starts the emulator in its own window with that machine's settings. Each launch writes a log to `~/Library/Application Support/Honeycrisp/logs/`, and the status line names it. Several machines can run at once.

Settings live in `~/Library/Application Support/Honeycrisp/`.

Next: [its rows](#launcher-rows).

---

## Launcher Rows {#launcher-rows}

- **ROM:** Built-in Palimpsest, or Choose ROM file...
- **ADB micro ROM:** a 3K or 4K dump, for the self-test ([ADB ROM](20-machine#adb-rom)).
- **Drive 1, Drive 2:** Choose..., Eject, or New: a blank 5.25" or 3.5" disk, saved where you say.
- **Hard disks:** Add..., Remove, New Blank...; the card's ROM and slot; drive sound.
- **Memory:** 128K (no card), 1.125, 4.125 or 8.125 MB.
- **Accelerator**, **Monitor**, **Condition** (tube age), picture **Faults**, **Sound** faults.
- **Board:** Healthy or Broken; Roll a random board, Import twin..., Export twin..., Show the faults.
- **Window:** start full screen; run the ROM self-test at launch.
- **Input:** start in joystick mode.

Next: [disk changes](#launcher-changes).

---

## Disk Changes in the App {#launcher-changes}

The launcher's **Disk changes** row decides what happens when the IIgs writes to a disk:

- **Keep in a private copy:** the first launch copies each image into the launcher's folder; saves go there and stay. Your files are never touched. **Reset private copies** (by Launch) starts again from the originals.
- **Discard (read-only):** everything written is lost when you quit.
- **Write to the original files:** saves go straight into the files you chose.

A new blank disk made in the launcher is always written to.

---

## Network, Library and Agent {#launcher-more}

- **Libraries:** "Library disk in drive 2" puts the deck library disk (volume DECK: deck, socket, ssl, json, http) in drive 2. Drive 2 must be empty.
- **Network:** "Modem on the modem port", and a **Refuse** list. See [the modem](20-machine#modem).
- **Web relay** panel: **Start relay**, **Copy token**, **Stop**. It lets the web page's modem dial out through this Mac.
- **Agent:** Pythia, its goal, target, model server and limits. See [Pythia](80-pythia).

The launcher's foot lists the emulator window's keys.

---

## The Emulator Window's Keys {#app-keys}

| Key | Does |
|---|---|
| F12 | Reset |
| F11 | Joystick mode (arrows; Open-Apple, Option are buttons 0, 1) |
| F10 / F9 | Next monitor look / tube condition |
| F8 | Full screen |
| F7 | ROM self-test |
| F3 to F6 | [Pythia](80-pythia): end, take over, KILL, type to it |

Command is Open-Apple; Option is Option.

**Control+Command**, pressed and released alone, captures the mouse (raw movement) or lets it go. With another key (Control-Command-Escape, the desk accessories) the chord goes to the IIgs.

---

## The Command Line {#cli}

The emulator itself, `honeycrisp`, takes flags; the launcher just builds them. From the source tree:

```sh
cargo run --release                         # Palimpsest, in a window
cargo run --release -- --rom roms/rom01.bin --disk roms/gsos604_System.Disk.po
cargo run --release -- --disk game.dsk      # 5.25": type P at the * prompt
```

| Flag | Does |
|---|---|
| `--rom FILE` | a 128K or 256K ROM (default: Palimpsest) |
| `--adb-rom FILE` | the ADB micro's 3K or 4K ROM |
| `--ram KB` | fast RAM, with the board's 128K (default 1152) |
| `--accel SPEC` | an [accelerator](20-machine#accelerators) |
| `--joystick`, `--fullscreen` | start that way |
| `--self-test` | run the self-test once it is up |

`honeycrisp --help` prints them all.

---

## Disk Flags {#cli-disks}

| Flag | Does |
|---|---|
| `--disk FILE`, `--disk2 FILE` | drive 1, drive 2 (800K or 140K) |
| `--hd FILE` | a hard disk at the lowest free SCSI ID (repeat, up to 7) |
| `--hd-id N FILE` | a hard disk at ID N (0-6) |
| `--scsi-rom FILE` | the card's ROM (default `roms/341-0437-A.bin`) |
| `--scsi-slot N` | the card's slot (default 7) |
| `--writeback` | save every disk's changes to its file on exit |
| `--writeback-drive N` | drive N (1 or 2) only |
| `--writeback-hd` | hard disks only |
| `--writeback-hd-id N` | the hard disk at ID N only |
| `--drive-volume N` | hard-disk sound, 0-100 (default 50) |
| `--no-drive-sound` | the same as volume 0 |
| `--drive-place P` | bare, desk, room or under-desk (default) |

Without a writeback flag, image files are never changed.

---

## Look and Fault Flags {#cli-looks}

| Flag | Takes |
|---|---|
| `--crt NAME` | clean, rgb, trinitron, composite, green, amber, white |
| `--crt-age AGE` | new, used, worn, failing |
| `--crt-faults LIST` | psu, smear, ghost, pin, rf, tracking |
| `--audio-faults LIST` | bass, buzz, muffle, hiss, crackle, distort, alias |
| `--board FILE` | a board profile (JSON) |
| `--board-random N` | a broken board rolled from seed N |

A fault list is comma-separated, each with an optional strength 0-2, as `psu=0.4,ghost`. The default strength is 1 (psu 0.4, buzz 0.5); `alias` runs 0-1. What they do: [the machine](20-machine#crt-faults).

---

## Headless Runs {#cli-headless}

Run without a window, type, and keep a picture:

```sh
cargo run --release -- --frames 300 --type 'S\n' --screenshot shr.png
```

| Flag | Does |
|---|---|
| `--frames N` | run N frames (60 a second) with no window, then exit |
| `--type TEXT` | keys to type (headless or in a window) |
| `--type-delay N` | frames before typing starts (default 30) |
| `--screenshot OUT` | save the last frame as PNG (headless) |

In `--type`, `\n` is Return, `\w` waits 10 seconds, and `\xHH` is any byte (a control code is sent with Control held).

---

## Modem and Agent Flags {#cli-more}

| Flag | Does |
|---|---|
| `--modem` | the Hayes modem on, dial-out only |
| `--modem-deny LIST` | addresses never dialled (turns the modem on) |
| `--modem-pin HOST=PEM` | trust exactly this certificate for HOST (repeatable) |
| `--pythia` | the Pythia card in slot 4 |
| `--agent GOAL` | run the agent toward GOAL |

The modem's calls are logged to the emulator's output. See [the modem](20-machine#modem).

The agent has many more flags (`--agent-palimpsest`, `--agent-keyboard`, `--agent-steps`, `--agent-log` and the rest): see [Pythia](80-pythia) and `--help`.
