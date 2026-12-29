Nano6809: a 6809 computer, on your desktop or on a Tang Nano 20K
================================================================
https://github.com/jl1nie/rs6809-fpga

  nano6809.exe           the window: writes the board's flash, boots images,
                         shows the console, copies files
  nano6809-cli.exe       the same for the command line (nano6809-cli --help)
  rs6809fpga_6809.fs     the 6809 machine for the FPGA (GW2AR-18C)
  fuzix6809-system.img   FUZIX, a small Unix, with the ku compiler and
                         the editor TurboKu
  fuzix6809-games.img    its games, a second disk
  manual.md, manual-ja.md    how to use it all, in English and Japanese

Without a board: start nano6809.exe and press "Boot". FUZIX starts on the
emulator. Log in as root.

First time with a board
1. Connect the board by USB. Windows installs FTDI's driver by itself when it
   is online; otherwise: https://ftdichip.com/drivers/
2. Start nano6809.exe, press the cog, "Board", then "Write the board's
   flash...". Choose where to save what is in the flash now, and press "Write
   to the board". Keep the saved file: it puts the maker's design back.
   With the command line:
     nano6809-cli --save-flash before.bin
     nano6809-cli --write-flash rs6809fpga_6809.fs
3. With "Board" chosen, press "Boot": FUZIX is chosen, with its games as the
   second disk (if you had other images in the list, press the cog, "Add an
   image..." for the two, and choose them). Log in as root. The console also
   appears on HDMI. End with "reboot", then "Stop": see the manual.

If the board was found before and stops answering: unplug its USB cable and
plug it in again. (Its USB chip can stop; the FPGA is not the cause.)

NitrOS-9 is not included, but nano6809 makes a disk of it, with BASIC09 and
TurboKu: the cog, "Make a NitrOS-9 disk...". It downloads 2.3 MB. The dialog
says where from, and what is known of the licences.

The programs are not signed, so Windows may ask before it starts them.

The bitstream and the programs of one release belong together.

Licences: LICENSES\README.txt
