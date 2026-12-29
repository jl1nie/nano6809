Nano6809: a 6809 computer, on your desktop or on a Tang Nano 20K
================================================================
https://github.com/jl1nie/rs6809-fpga

  nano6809               the window: writes the board's flash, boots images,
                         shows the console, copies files
  nano6809-cli           the same for the command line (./nano6809-cli --help)
  rs6809fpga_6809.fs     the 6809 machine for the FPGA (GW2AR-18C)
  fuzix6809-system.img   FUZIX, a small Unix, with the ku compiler and
                         the editor TurboKu
  fuzix6809-games.img    its games, a second disk
  manual.md, manual-ja.md    how to use it all, in English and Japanese

macOS: the programs are not signed. After unpacking, in Terminal:
  xattr -dr com.apple.quarantine nano6809-macos-arm64
Linux: your user needs access to the serial port (group dialout) and to USB
(openFPGALoader's udev rules).

Start nano6809 and press "Boot": FUZIX starts on the emulator, with its games.
Log in as root. End with "reboot", then "Stop": see the manual.

With a board, write the 6809 machine to it once. Install openFPGALoader
(macOS: brew install openfpgaloader), then in nano6809 the cog, "Board",
"Write the board's flash...", or:
  ./nano6809-cli --save-flash before.bin
  ./nano6809-cli --write-flash rs6809fpga_6809.fs

The Linux programs passed their automatic tests but were not tried with a board.

After that "Boot" starts the same on the board, if "Board" is chosen.

If the board was found before and stops answering: unplug its USB cable and
plug it in again. (Its USB chip can stop; the FPGA is not the cause.)

NitrOS-9 is not included, but nano6809 makes a disk of it, with BASIC09 and
TurboKu: the cog, "Make a NitrOS-9 disk...". It downloads 2.3 MB with curl. The
dialog says where from, and what is known of the licences.

Licences: LICENSES/README.txt. The programs: GPL-3.0-or-later, source at the
address above.
In nano6809: LWTOOLS' assembler, (C) William Astle, GPL-3.0-or-later, source in
host/lwasm; the ku compiler and TurboKu, MIT, LICENSES/TURBOKU-LICENSE.txt.
The Rust crates inside: LICENSES/THIRD-PARTY.txt. Console font: Spleen,
LICENSES/spleen.txt.

The emulator in nano6809 has the boot ROM of the machine: CamelForth for the
Motorola 6809, (C) 1995 Bradford J. Rodriguez, GPL-3.0-or-later, as changed for
Multicomp09 by Neal Crook. Source: https://github.com/nealcrook/multicomp6809
