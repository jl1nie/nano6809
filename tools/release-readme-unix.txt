FUZIX and NitrOS-9 on a Tang Nano 20K: the PC programs for macOS and Linux
==========================================================================
https://github.com/jl1nie/rs6809-fpga

  tn20k-gui              the window: writes the board's flash, boots images,
                         shows the console, copies files
  tn20k                  the same for the command line (./tn20k --help)
  rs6809fpga_6809.fs     the 6809 machine for the FPGA (GW2AR-18C)
  fuzix6809-system.img   FUZIX, a small Unix, with the ku compiler and
                         the editor TurboKu
  fuzix6809-games.img    its games, a second disk
  manual.md, manual-ja.md    how to use it all, in English and Japanese

macOS: the programs are not signed. After unpacking, in Terminal:
  xattr -dr com.apple.quarantine tn20k-macos-arm64
Linux: your user needs access to the serial port (group dialout) and to USB
(openFPGALoader's udev rules).

Start tn20k-gui and press "Boot": FUZIX starts on the emulator, with its games.
Log in as root. End with "reboot", then "Stop": see the manual.

With a board, write the 6809 machine to it once. Install openFPGALoader
(macOS: brew install openfpgaloader), then in tn20k-gui the cog, "Board",
"Write the board's flash...", or:
  ./tn20k --save-flash before.bin
  ./tn20k --write-flash rs6809fpga_6809.fs

The Linux programs passed their automatic tests but were not tried with a board.

After that "Boot" starts the same on the board, if "Board" is chosen.

If the board was found before and stops answering: unplug its USB cable and
plug it in again. (Its USB chip can stop; the FPGA is not the cause.)

NitrOS-9 is not included, but tn20k-gui makes a disk of it, with BASIC09 and
TurboKu: the cog, "Make a NitrOS-9 disk...". It downloads 2.3 MB with curl. The
dialog says where from, and what is known of the licences.

Licences: LICENSES/README.txt. The programs: GPL-3.0-or-later, source at the
address above.
In tn20k-gui: LWTOOLS' assembler, (C) William Astle, GPL-3.0-or-later, source in
host/lwasm; the ku compiler and TurboKu, MIT, LICENSES/TURBOKU-LICENSE.txt.
The Rust crates inside: LICENSES/THIRD-PARTY.txt. Console font: Spleen,
LICENSES/spleen.txt.

The emulator in tn20k-gui has the boot ROM of the machine: CamelForth for the
Motorola 6809, (C) 1995 Bradford J. Rodriguez, GPL-3.0-or-later, as changed for
Multicomp09 by Neal Crook. Source: https://github.com/nealcrook/multicomp6809
