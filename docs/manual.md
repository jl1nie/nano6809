English | [日本語](ja/manual.md)

# Using Nano6809

For the release. A PC is enough: the emulator in the app runs both systems. For the real machine you need a Tang Nano 20K and a USB cable, but no SD card (it works with one, too) and no FPGA tools. An HDMI display is optional: the board shows its console there by itself ([more](#on-an-hdmi-display)).

## The app: get it and start it

Take the archive for your computer from the [release](https://github.com/jl1nie/nano6809/releases/latest). Everything is in it: the app `nano6809`, FUZIX with its games, the bitstream for the board, and this manual. The programs are not signed, so the system may ask at the first start.

- **Windows**, `nano6809-…-windows-x64.zip`: right-click it, **Extract All…**, and start `nano6809.exe` in the new folder, not inside the zip. If Windows shows "Windows protected your PC": **More info**, then **Run anyway**.
- **macOS** with Apple silicon, `nano6809-macos-arm64.tar.gz`: a double click unpacks it. Then in Terminal, in the folder where it is:

  ```sh
  xattr -dr com.apple.quarantine nano6809-macos-arm64
  nano6809-macos-arm64/nano6809
  ```

- **Linux**, `nano6809-linux-x64.tar.gz`: `tar xzf nano6809-linux-x64.tar.gz`, then `nano6809-linux-x64/nano6809`. For the board your user needs access to the serial port, in most systems the group `dialout`.

Leave the files together in that folder: at the first start the app finds FUZIX and its games beside itself.

**A new version** comes in a folder of its own. What you saved in FUZIX is in `fuzix6809-system.img` of the old one. To keep an image from one version to the next, move it into the [images folder](#the-settings).

## 1. Write the machine to the board (once)

The bitstream, `rs6809fpga_6809.fs`, makes the FPGA a 6809 computer. It is written to the board's flash once; from then on the board starts as that machine whenever it has power. For the emulator alone this is not needed.

**Before:**

- Windows needs nothing else: it installs FTDI's driver by itself when it is online. If the board is not found, get it from <https://ftdichip.com/drivers/>.
- macOS and Linux need [openFPGALoader](https://github.com/trabucayre/openFPGALoader) (macOS: `brew install openfpgaloader`).

**Writing:**

![Writing the board's flash](gui-flash.png)

1. Connect the board by USB. Close other programs that use it.
2. In `nano6809`: the cog, **Board**, and at the bottom **Write the board's flash…**.
3. **Bitstream** must say `rs6809fpga_6809.fs`. If it says "none": **Choose…**.
4. Leave **First save what is in the flash now** on, press **Choose place…** and say where to save. Keep this file: it is the way back to the maker's design.
5. **Write to the board**. Do not unplug the board while it works; saving and writing take a minute or more.
6. "Done. The board now starts this design at power-on." If the board does not answer after that, unplug it and plug it in again.

**The way back:** the same, with the saved file (`.bin`) as the bitstream. This has not been tried on a board yet.

With the command line, on Windows: open the folder of the programs in Explorer, type `powershell` in its address bar and press Enter. Then:

```powershell
.\nano6809-cli.exe --save-flash before.bin
.\nano6809-cli.exe --write-flash rs6809fpga_6809.fs
```

On macOS and Linux:

```sh
nano6809-cli --save-flash before.bin
nano6809-cli --write-flash rs6809fpga_6809.fs
```

## 2. Start a system

A system needs a disk. There are three ways, and all of them use `nano6809`:

| | Disk | Needs |
|---|---|---|
| Board, no SD card | an image file on the PC, over the USB cable | the board |
| Board with an SD card | the card in the board's slot ([section 4](#4-with-an-sd-card)) | the board, a microSD card |
| Emulator | an image file on the PC | only the PC |

**FUZIX, the first time:**

1. Start `nano6809`. FUZIX is chosen already, with its games as the second disk. If the list has other images: the cog, **Add an image…**, and choose `fuzix6809-system.img`.
2. It runs on the emulator at first. With a board, written as in [section 1](#1-write-the-machine-to-the-board-once): the cog, **Board**, **Close**.
3. Press **Boot**. The program resets the machine and types `FUZIX` for you.
4. The date and the time are filled in for you. At `login:` type `root`.
5. At the end type `reboot`, wait for `CamelForth`, and press **Stop** ([why](#5-fuzix)).

**NitrOS-9, the first time:** the cog, **Make a NitrOS-9 disk…** ([below](#make-a-nitros-9-disk)).

### On an HDMI display

The board itself has a screen. Connect a display or a TV to its HDMI connector, and the console appears there as the 6809 writes it: 80 columns by 25 lines, in amber.

- **The FPGA draws it**, with a terminal made in hardware. It is not a copy of the PC's window: with an SD card, the picture goes on when the app is closed.
- There is nothing to set, in the app or in the system. It works for CamelForth, FUZIX and NitrOS-9, and for TurboKu.
- **The keyboard stays the PC's.** Type in the app; the output is on both screens.
- The picture is 720x480 at 60 Hz, without sound. The colour chosen in the app is for its window only.
- The emulator has no HDMI output.

If the display stays black: is the bitstream written ([section 1](#1-write-the-machine-to-the-board-once)), and does the display take 720x480 (480p)? Try another input, cable or display.

## 3. The app: `nano6809`

![nano6809 with TurboKu on NitrOS-9, on the emulator](nano6809.png)

The window is the machine's terminal, a VT100. Click it and type. What Boot would start, or what runs, is written beside the buttons.

### Above the terminal

| | |
|---|---|
| **Boot** | Starts what the settings say, from a reset. Also while something runs, to change to another system |
| **Reset** | Resets the machine, which then starts the same system again |
| **Stop** | Ends the connection to the board, or the emulator. End FUZIX with `reboot` first |
| **Go on** | After Stop, with an image on the board: continues where it stopped, without a reset |
| **Connect only** | With the SD card: joins a machine that runs already, without a reset |
| **not saved** | What the OS writes is lost at Stop, as the settings say so |
| **6.5 MHz** | The emulator's real speed. Amber: this computer cannot keep up with the clock chosen. **idle**: with a faster clock than the board's, while the 6809 only waits, for a key for example |
| the cog | The settings |

### The settings

![The settings](gui-settings.png)

A change counts from the next **Boot**; the clock and the colour change at once. The settings are kept for the next start of the app.

**System**

- **Board** or **Emulator**: the real machine, or a 6809 on this computer. The emulator is chosen at the first start.
- **Clock** (emulator): 6.5 MHz is about the speed of the real board, and **Real board speed** goes back to it. Faster uses more of the computer's CPU and battery; 1000 MHz means as fast as it can; what it reaches depends on your computer.
- **NitrOS-9** or **FUZIX**: which system starts. An image shows by itself what it has; one that no image has is grey.
- **Fill in the date and time**: answers the questions at a boot with this computer's time. On at first; without it, answer them yourself, or press Enter at each.

**Boot from**

- The list has your images, and with **Board** also **SD card**. Click a line to choose it. "boots" starts a system, "data only" can only be a second disk. **×** takes an image off the list; the file stays, and **Add an image…** brings it back.
- **Images folder** opens the place for your images: `TangNano20K` in your documents. Images that you put there come into the list by themselves, and leave it when you take them out. New disks are saved there, unless you say otherwise. A new version of the app finds them again.
- **Add an image…** puts image files (`.img`, `.dsk`) in the list, from any place. You can also drop them on the window.
- **Save what the OS writes in the image**: clear it to try something without changing the image.
- **Second disk**: one more disk for the system, `/usr/games` in FUZIX and `/d1` in NitrOS-9. **Another file…** takes a file that is not in the list; **New empty disk…** makes one of 4 MB for NitrOS-9.

**Terminal colour**: amber, green, or the white of a VT100.

**Board connection** (only with **Board**; stop the machine first)

- **Port**: "find the board" is right for most. Choose one if you have several boards.
- **Slow (115200)**: if the fast line gives errors.
- **Write the board's flash…**: [section 1](#1-write-the-machine-to-the-board-once).

### Make a NitrOS-9 disk

NitrOS-9 is not in the release. This makes a disk of it on your computer: Level 2 with BASIC09, the ku compiler, its editor TurboKu, and two games.

1. The cog, **Make a NitrOS-9 disk…**. The dialog says where the files come from and what is known of their licences. BASIC09 is not free: do not give the disk to others.
2. Choose **Board** or **Emulator** to run it on.
3. **Download, make and boot…**, and say where to save it; the images folder is offered. It needs the internet (2.3 MB). Under the name of the old disk it replaces that one, with all files on it.
4. NitrOS-9 starts by itself. Answer `Time ?`, for example `2026/12/29 10:00:00`. The disk is in the list from now on.

### Files in a NitrOS-9 image

![The files in an image](gui-files.png)

**Look inside…** at a NitrOS-9 image, in the settings, shows the files that are in it. This does not work for FUZIX disks. Press **Stop** first: the image in use is locked. Changes go straight into the image file, so keep a copy.

- A click on a folder opens it; the names at the top go back.
- **Put files into the image…** copies files of the computer into the folder shown. You can also drop them on the window.
- Tick files, then **Save on this computer…** or **Delete…**.
- **New folder…** makes one.
- **Convert line ends of texts**: OS-9 ends lines in another way than PCs. Leave it on; programs are not changed.

### Keys

F1-F12, Home, End, Ins, PgUp, PgDn and Alt with a letter send the codes of xterm (F1 `ESC O P`, F9 `ESC [ 2 0 ~`, Alt-F `ESC f`), for programs that use them. F1-F12 with Shift, Alt or Ctrl do so too (Ctrl-F9 `ESC [ 2 0 ; 5 ~`).

### The command line: `nano6809-cli`

The same for a terminal of your own, with the board only:

```sh
nano6809-cli --disk fuzix6809-system.img --disk2 fuzix6809-games.img
```

On Windows, in PowerShell in the folder of the programs. `--list` shows the ports; the board is found by itself, and `--port` is for when it is not:

```powershell
.\nano6809-cli.exe --list
.\nano6809-cli.exe --disk fuzix6809-system.img --disk2 fuzix6809-games.img
.\nano6809-cli.exe --port COM5 --disk fuzix6809-system.img
```

`--discard` leaves the images as they are. It fills in the date and time (`--no-clock`: it does not). S2 on the board resets, Ctrl-] ends. `nano6809-cli --help` has the rest.

## 4. With an SD card

The board reads the card itself, so the disk does not go through the PC. The PC is still the keyboard and the terminal.

**What you need:** a microSDHC or microSDXC card (4 GB or more) and a card reader. **Everything on the card is lost.** A copy of the file onto the card does not work: the image must be written over the whole card.

### Write the card

Use an `.img` file, such as `fuzix6809-system.img`. A `.dsk` file, also the one from **Make a NitrOS-9 disk…**, is laid out in another way and does not start from a card: use it from the PC.

With a program, on Windows, macOS or Linux:

- [Raspberry Pi Imager](https://www.raspberrypi.com/software/): as the operating system choose the custom image, then the file and the card. Do not let it apply settings of its own.
- [balenaEtcher](https://etcher.balena.io/): choose the file, the card, and flash.

On Windows, step by step:

1. Put the card in the reader. If Windows offers to format it, press **Cancel**.
2. Start Raspberry Pi Imager and choose the custom image: `fuzix6809-system.img` in the folder where you unpacked the zip.
3. Choose the card. Its size tells which one it is; take out other USB disks first, to be safe.
4. Write. Windows asks whether the program may make changes: **Yes**.
5. Windows may say "You need to format the disk" afterwards: **Cancel**. It cannot read this card, but the board can.

Check twice that the card is chosen, and not another disk. When it is done, the PC may say that the card is not readable and offer to format it: do not.

With the command line on macOS, where `disk4` is the card in `diskutil list`:

```sh
diskutil unmountDisk /dev/disk4
sudo dd if=fuzix6809-system.img of=/dev/rdisk4 bs=1m
```

**The games too.** On a card the second disk has a fixed place. Put both in one image, and write that one. On Windows, in PowerShell in the folder of the two images:

```powershell
Copy-Item fuzix6809-system.img card.img
$games = [IO.File]::ReadAllBytes("$PWD\fuzix6809-games.img")
$card = [IO.File]::OpenWrite("$PWD\card.img")
$card.Position = 266240 * 512
$card.Write($games, 0, $games.Length)
$card.Close()
```

On macOS and Linux:

```sh
cp fuzix6809-system.img card.img
dd if=fuzix6809-games.img of=card.img bs=512 seek=266240 conv=notrunc
```

### Start from the card

1. Put the card in the board's slot and connect the board by USB.
2. In `nano6809`: the cog, **Board**, and in **Boot from** the line **SD card**.
3. Choose the system that is on the card: **NitrOS-9**, **FUZIX**, or **CamelForth only**, which types nothing. The app cannot see what is on the card.
4. **Close**, then **Boot**.

What the system writes goes to the card. **Save what the OS writes…**, **Second disk** and **Look inside…** are for images and not for the card.

With the card the machine runs on when you press **Stop** or close the app; **Connect only** joins it again. Before you pull out the card or the USB cable, end FUZIX with `reboot` and wait for `CamelForth`.

## 5. FUZIX

FUZIX is a small Unix. Log in as `root`; there is no password.

```text
login: root
# ls /bin /usr/bin
# df
# vi /root/memo
```

**The games** are on the second disk. FUZIX mounts it on `/usr/games` when it starts:

```text
# ls /usr/games
# /usr/games/startrek
```

**Writing programs.** The disk has the compiler for [ku](https://github.com/jl1nie/turboku), a small language for the 6809, and TurboKu, its editor:

```text
# cd /usr/src/ku/examples
# tku hello.ku
```

F9 compiles, F4 runs, F1 shows the keys, Alt-X ends. F8 runs one statement (F7 goes into functions too), Ctrl-F8 or `^K P` sets a line to stop at, and F4 goes on from there; `^K L` or F11 shows the instructions beside the text, with their cycles. [All about TurboKu](https://github.com/jl1nie/turboku/blob/main/tku/README.md). Without the editor: `ku hello.ku`, then `./hello`. The compiler is written in ku and its source is on the disk: `sh /usr/src/ku/selfhost.sh` makes it anew with itself, twice, and compares: about 20 minutes at the board's speed, about 25 seconds in the emulator on an Apple silicon Mac with a high **Clock**. `sh /usr/src/ku/race/race.sh` compiles six programs and runs them against the same ones from GCC. [A tour](https://github.com/jl1nie/turboku/blob/main/DEMO.md). Images of v0.1.2 and before do not have ku.

**Before you stop or reset the machine**, end properly:

```text
# reboot
```

When `CamelForth` appears again, everything is on both disks. The program then starts FUZIX once more; press Stop when it asks for the login, or before.

**If it was stopped without that**, the next start checks the disk and asks. Answer both questions with `y` and Enter:

```text
Filesystem was not cleanly unmounted.
Device 0 has fsize = 16384 and isize = 128. Continue? y
Rebuild free list? y
```

It takes about a minute; the machine then starts again by itself. The second disk is checked in the same way, after the questions for the time, and FUZIX then goes on without a new start.

A copy of `fuzix6809-games.img` can also hold your own files; as the second disk it is on `/usr/games` too.

The images of v0.1.1 and before do not mount the second disk by themselves: there, type `mount /dev/hda2 /usr/games` after logging in.

This is FUZIX's Multicomp09 port with four changes: the switch of the memory map is safe from interrupts, `reboot` works, the terminal is set to this console, and the second disk is mounted at the start. The change and the build are in [fuzix6809/](../fuzix6809). Some games of FUZIX are left out, as they are not free software or have no licence of their own.

## 6. NitrOS-9

```text
OS9:dir /dd/cmds
OS9:basic09
```

Ctrl-E stops a program. `edit` is a line editor; the [README](../README.md#nitros-9-without-an-sd-card-6809) has a short session and a BASIC09 demo.

**ku and TurboKu** are on the disk that the app makes, with the same language as on FUZIX:

```text
OS9:chd /dd/examples
OS9:tku hello.ku
```

F9 compiles, F4 runs, Alt-X ends; the other keys, also those of the debugger, are as on FUZIX. Without the editor: `ku hello.ku`, then `/dd/examples/hello`. A program outside `/dd/cmds` needs its whole path.

**A disk for your files.** The system disk has about 500 KB free. For more, choose **New empty disk…** as the **Second disk** in the settings (`nano6809-cli --new-disk data.dsk`), 4 MB. It is `/d1`:

```text
OS9:makdir /d1/WORK
OS9:copy /dd/examples/hello.ku /d1/WORK/hello.ku
OS9:dir /d1/WORK
OS9:free /d1
```

With your files on `/d1`, a new system disk does not touch them. Level 1 images and Level 2 images made before December 25, 2026 have no `/d1` (`ERROR #221`).

## 7. When something is wrong

| | |
|---|---|
| "the board does not answer" | Try again once. If it stays, unplug the board's USB cable and plug it in again: its USB chip can stop. After that: is the bitstream written, and is another program using the port? |
| The board is not found | FTDI's driver; another USB cable (some only carry power); `nano6809-cli --list`. On Windows the Device Manager must show a "USB Serial Port (COM…)" under Ports |
| `FUZIX` or `NITROS9` is typed, but nothing starts | The image is not for this machine; its line in the list must say "boots" |
| The screen stops while the PC program is closed | The machine waits for its disk. Start again |
| The SD card does not start | It is written with an `.img`, over the whole card, and not copied as a file? Is the system chosen that is on it? Try another card |
| The ICE | `rs6809 --fpga tcp:127.0.0.1:6820 --ice` while the program runs |
