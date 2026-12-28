[English](../manual.md) | 日本語

# Tang Nano 20K の 6809 マシンの使い方

リリースを使う人向けの説明です。用意するものは、ボード、USB ケーブル、PC です。SD カードと FPGA の開発ツールは要りません（SD カードも使えます）。ボードがなくても、アプリのエミュレータで同じ OS を動かせます。HDMI のディスプレイをつなぐと、同じコンソールがアンバーの文字で表示されます（なくても使えます）。

## 1. ボードに書き込む（最初に 1 回）

ビットストリーム `rs6809fpga_6809.fs` は、FPGA を 6809 のコンピュータにするデータです。ボードのフラッシュに一度書き込むと、以後は電源を入れるだけで 6809 マシンとして起動します。エミュレータだけを使うときは要りません。

**用意するもの：**

- ビットストリーム。Windows の zip には入っています。macOS と Linux では、[リリース](https://github.com/jl1nie/rs6809-fpga/releases)から別にダウンロードし、`tn20k-gui` と同じフォルダに置きます。
- Windows では、zip を右クリックして **すべて展開** を選び、できたフォルダの `tn20k-gui.exe` を起動します（zip の中から直接起動しないでください）。署名がないので「Windows によって PC が保護されました」と出ることがあります。そのときは **詳細情報** → **実行** を押します。ほかに必要なものはありません。ネットにつながっていれば FTDI のドライバが自動で入ります。ボードが見つからないときは <https://ftdichip.com/drivers/> から入れてください。
- macOS と Linux では [openFPGALoader](https://github.com/trabucayre/openFPGALoader) が必要です（macOS は `brew install openfpgaloader`）。

**書き込む：**

![フラッシュへの書き込み](../gui-flash.png)

1. ボードを USB でつなぎます。ボードを使っているほかのプログラムは閉じます。
2. `tn20k-gui` の歯車を開き、**Board** を選び、一番下の **Write the board's flash…** を押します。
3. **Bitstream** が `rs6809fpga_6809.fs` になっているかを確かめます。"none" なら **Choose…** で選びます。
4. **First save what is in the flash now**（今の内容を先に保存する）は入れたままにし、**Choose place…** で保存先を決めます。このファイルは、購入時の状態に戻すときに使うので、残しておいてください。
5. **Write to the board** を押します。保存と書き込みには 1 分以上かかります。その間、ボードを抜かないでください。
6. "Done. The board now starts this design at power-on." と出れば完了です。そのあとボードが応答しないときは、USB ケーブルを抜いて挿し直します。

**元に戻す：** 同じ手順で、保存したファイル（`.bin`）をビットストリームに選んで書き込みます。元に戻すところは、実機ではまだ試していません。

コマンドラインを使う場合、Windows では、プログラムのフォルダをエクスプローラーで開き、アドレスバーに `powershell` と入力して Enter を押します。開いた画面で次を実行します。

```powershell
.\tn20k.exe --save-flash before.bin
.\tn20k.exe --write-flash rs6809fpga_6809.fs
```

macOS と Linux では次のとおりです。

```sh
tn20k --save-flash before.bin
tn20k --write-flash rs6809fpga_6809.fs
```

## 2. OS を起動する

OS にはディスクが要ります。使い方は次の 3 通りで、どれも `tn20k-gui` から使えます。

| | ディスク | 必要なもの |
|---|---|---|
| ボード（SD カードなし） | PC にあるイメージファイル。USB ケーブル経由で読み書きする | ボード |
| ボードと SD カード | ボードに挿した SD カード（[4 章](#4-sd-カードで使う)） | ボード、microSD カード |
| エミュレータ | PC にあるイメージファイル | PC だけ |

**はじめて FUZIX を動かす：**

1. `tn20k-gui` を起動します。リリースのイメージが同じフォルダにあれば、FUZIX と、2 台目のディスクのゲームが、もう選ばれています。なければ、右上の歯車から **Add an image…** で `fuzix6809-system.img` を選びます。
2. ボードがないときは、歯車で **Emulator** を選び、**Close** で閉じます。
3. **Boot** を押します。マシンがリセットされ、`FUZIX` が自動で入力されます。
4. 日付と時刻の質問に答えます（Enter だけでも進みます）。`login:` と出たら `root` と入力します。
5. 終わるときは `reboot` と入力し、`CamelForth` と出てから **Stop** を押します（[理由](#5-fuzix)）。

**はじめて NitrOS-9 を動かす：** 歯車から **Make a NitrOS-9 disk…** を使います（[手順](#nitros-9-のディスクを作る)）。

## 3. アプリの使い方：`tn20k-gui`

![エミュレータの NitrOS-9 で TurboKu を動かしている tn20k-gui](../tn20k-gui.png)

ウィンドウ全体が、マシンの端末（VT100）です。クリックしてから文字を打ちます。ボタンの右には、Boot で起動するもの、または動いているものが出ます。

### 上に並ぶボタンと表示

| | |
|---|---|
| **Boot** | 設定で選んだものを、リセットから起動する。動作中に押すと、別の OS に切り替えられる |
| **Reset** | マシンをリセットし、同じ OS をもう一度起動する |
| **Stop** | ボードとの接続、またはエミュレータを終える。FUZIX は先に `reboot` で終える |
| **Go on** | Stop のあと、止めたところからリセットせずに続ける（ボードでイメージを使うとき） |
| **Connect only** | もう動いているマシンに、リセットせずにつなぐ（SD カードのとき） |
| **not saved** | OS が書いた内容が、Stop で消える設定になっている |
| **6.5 MHz** | エミュレータの実際の速さ。オレンジ色なら、設定した速さに PC が追いついていない |
| 歯車 | 設定を開く |

### 設定

![設定の画面](../gui-settings.png)

変更は次の **Boot** から効きます。クロックと色は、すぐに変わります。設定は、アプリを次に起動したときも残ります。

**System（何で、何を動かすか）**

- **Board** / **Emulator**：本物のボードか、PC の中の 6809 かを選びます。
- **Clock**（エミュレータのとき）：6.5 MHz が、本物のボードとほぼ同じ速さです。**Real board speed** を押すと、この速さに戻ります。速くするほど PC の CPU と電池を使います。1000 MHz は「出せるだけ出す」という意味です。
- **NitrOS-9** / **FUZIX**：起動する OS です。イメージに入っている OS は自動で分かります。どのイメージにもない OS は、灰色になります。
- **Fill in the date and time**：起動時の日付と時刻の質問に、PC の時刻で自動で答えます。最初はオフです。

**Boot from（どのディスクから起動するか）**

- 手持ちのイメージが並びます。**Board** のときは **SD card** も出ます。行をクリックして選びます。"boots" は起動できるもの、"data only" は 2 台目にだけ使えるものです。ほかの場所のイメージは **×** で一覧から外せます（ファイルは消えません）。
- **Images folder**：イメージの置き場所を開きます。「書類」（ドキュメント）の中の `TangNano20K` です。ここに入れたイメージは自動で一覧に出て、取り出すと一覧からも消えます。新しく作るディスクの保存先も、初めはここになります。アプリを新しい版に替えても、そのまま使えます。
- **Add an image…**：ほかの場所にあるイメージ（`.img`、`.dsk`）を一覧に加えます。ウィンドウにファイルを落としても加えられます。
- **Save what the OS writes in the image**：OS が書いた内容をイメージに保存します。外すと、イメージを変えずに試せます。
- **Second disk**：2 台目のディスクです。FUZIX では `/usr/games`、NitrOS-9 では `/d1` になります。**Another file…** で一覧にないファイルを選べます。**New empty disk…** は、NitrOS-9 用の 4 MB の空のディスクを作ります。

**Terminal colour（文字の色）**：アンバー、グリーン、VT100 の白から選びます。

**Board connection（ボードとの接続）**：**Board** のときだけ出ます。先に Stop で止めてから変えます。

- **Port**：ふつうは "find the board"（自動で探す）のままで構いません。ボードが何枚もあるときに選びます。
- **Slow (115200)**：速い通信でエラーが出るときに入れます。
- **Write the board's flash…**：[1 章](#1-ボードに書き込む最初に-1-回)の書き込みです。

### NitrOS-9 のディスクを作る

NitrOS-9 はリリースに入っていません。このボタンで、BASIC09、ku のコンパイラ、エディタの TurboKu、ゲーム 2 つの入った Level 2 のディスクを、自分の PC で作れます。

1. 歯車から **Make a NitrOS-9 disk…** を押します。ファイルの入手元と、ライセンスについて分かっていることが表示されます。BASIC09 は自由に配れるソフトではないので、作ったディスクを人に渡さないでください。
2. 動かす先を **Board** か **Emulator** から選びます。
3. **Download, make and boot…** を押し、保存する場所を決めます。初めはイメージの置き場所が開きます。インターネットの接続が要ります（2.3 MB）。前のディスクと同じ名前にすると、中のファイルごと置き換わります。
4. NitrOS-9 が自動で起動します。`Time ?` には `2026/12/29 10:00:00` のように答えます。作ったディスクは一覧に残ります。

### NitrOS-9 のイメージの中のファイル

![イメージの中のファイル](../gui-files.png)

設定で NitrOS-9 のイメージの **Look inside…** を押すと、中のファイルが見えます。FUZIX のディスクでは使えません。使用中のイメージは変更できないので、先に **Stop** を押します。変更はイメージのファイルに直接書かれるので、コピーを残しておいてください。

- フォルダはクリックで開きます。上に並ぶ名前をクリックすると戻ります。
- **Put files into the image…**：PC のファイルを、表示中のフォルダに入れます。ウィンドウに落としても入ります。
- ファイルにチェックを入れると、**Save on this computer…**（PC に保存）と **Delete…**（削除）が使えます。
- **New folder…**：フォルダを作ります。
- **Convert line ends of texts**：OS-9 と PC では改行の文字が違うので、テキストだけ自動で変換します。ふつうは入れたままで構いません。

### キー

F1〜F12、Home、End、Ins、PgUp、PgDn と、Alt+文字は、xterm と同じコードで届きます（F1 は `ESC O P`、F9 は `ESC [ 2 0 ~`、Alt+F は `ESC f`）。Shift、Alt、Ctrl を付けた F1〜F12 も同じです（Ctrl+F9 は `ESC [ 2 0 ; 5 ~`）。使うかどうかはプログラムしだいです。

### コマンドライン版：`tn20k`

ふだん使っている端末から、同じことができます。ボード専用です。

```sh
tn20k --disk fuzix6809-system.img --disk2 fuzix6809-games.img
```

Windows では、プログラムのフォルダで開いた PowerShell で実行します。`--list` はポートの一覧です。ボードは自動で見つかるので、`--port` は見つからないときだけ使います。

```powershell
.\tn20k.exe --list
.\tn20k.exe --disk fuzix6809-system.img --disk2 fuzix6809-games.img
.\tn20k.exe --port COM5 --disk fuzix6809-system.img
```

`--discard` を付けると、イメージを変えません。日付と時刻は自動で答えます（`--no-clock` で止められます）。リセットはボードの S2、終了は Ctrl-] です。ほかは `tn20k --help` で見られます。

## 4. SD カードで使う

ボードがカードを直接読み書きするので、ディスクの中身は PC を通りません。キーボードと端末には、これまでどおり PC を使います。

**用意するもの：** microSDHC か microSDXC のカード（4 GB 以上）と、カードリーダー。**カードの中身は全部消えます。** イメージをファイルとしてカードにコピーしても起動しません。カード全体に書き込みます。

### カードに書き込む

`fuzix6809-system.img` のような `.img` を使います。`.dsk` は配置が違うので、カードに書いても起動しません。**Make a NitrOS-9 disk…** で作ったものも `.dsk` です。PC に置いたまま使ってください。

専用のソフトを使う方法（Windows、macOS、Linux）：

- [Raspberry Pi Imager](https://www.raspberrypi.com/software/)：OS の選択でカスタムイメージを選び、ファイルとカードを指定します。独自の設定は適用しないでください。
- [balenaEtcher](https://etcher.balena.io/)：ファイルとカードを選んで書き込みます。

Windows での手順：

1. カードをリーダーに挿します。フォーマットするかを聞かれたら **キャンセル** を押します。
2. Raspberry Pi Imager を起動し、カスタムイメージとして、zip を展開したフォルダの `fuzix6809-system.img` を選びます。
3. 書き込む先にカードを選びます。容量で見分けられます。念のため、ほかの USB ディスクは先に外しておきます。
4. 書き込みます。「変更を加えることを許可しますか」と聞かれたら **はい** を押します。
5. 終わったあとに「フォーマットする必要があります」と出ても、**キャンセル** を押します。Windows では読めませんが、ボードでは読めます。

書き込む先がカードで、ほかのディスクではないことを、必ず確かめてください。書き終わると、PC が「読み取れない」と表示し、フォーマットを勧めることがあります。**フォーマットはしないでください。**

macOS のコマンドラインを使う方法。`disk4` は、`diskutil list` で確かめたカードの名前に変えます。

```sh
diskutil unmountDisk /dev/disk4
sudo dd if=fuzix6809-system.img of=/dev/rdisk4 bs=1m
```

**ゲームも入れる：** カードでは、2 台目のディスクの場所が決まっています。先に 1 つのイメージにまとめて、それを書き込みます。Windows では、2 つのイメージがあるフォルダで PowerShell を開いて実行します。

```powershell
Copy-Item fuzix6809-system.img card.img
$games = [IO.File]::ReadAllBytes("$PWD\fuzix6809-games.img")
$card = [IO.File]::OpenWrite("$PWD\card.img")
$card.Position = 266240 * 512
$card.Write($games, 0, $games.Length)
$card.Close()
```

macOS と Linux では次のとおりです。

```sh
cp fuzix6809-system.img card.img
dd if=fuzix6809-games.img of=card.img bs=512 seek=266240 conv=notrunc
```

### カードから起動する

1. カードをボードに挿し、ボードを USB でつなぎます。
2. `tn20k-gui` の歯車を開き、**Board** を選び、**Boot from** で **SD card** を選びます。
3. カードに入っている OS を **NitrOS-9**、**FUZIX**、**CamelForth only**（何も自動で打たない）から選びます。カードの中身はアプリからは見えません。
4. **Close** で閉じて、**Boot** を押します。

OS が書いた内容はカードに残ります。**Save what the OS writes…**、**Second disk**、**Look inside…** はイメージ用で、カードには使えません。

カードで動かしているときは、**Stop** を押したりアプリを閉じたりしても、マシンは動き続けます。**Connect only** でつなぎ直せます。カードや USB ケーブルを抜く前に、FUZIX では `reboot` と入力し、`CamelForth` と出るまで待ってください。

## 5. FUZIX

FUZIX は小さな Unix です。`root` でログインします。パスワードはありません。

```text
login: root
# ls /bin /usr/bin
# df
# vi /root/memo
```

**ゲーム**は 2 台目のディスクに入っています。起動時に自動で `/usr/games` にマウントされます。

```text
# ls /usr/games
# /usr/games/startrek
```

**プログラムを書く：** 6809 用の小さな言語 [ku](https://github.com/jl1nie/turboku) のコンパイラと、そのエディタ TurboKu が入っています。

```text
# cd /usr/src/ku/examples
# tku hello.ku
```

F9 でコンパイル、F4 で実行します。F1 でキーの一覧を表示し、Alt+X で終了します。エディタを使わないときは `ku hello.ku`、続けて `./hello` です。コンパイラは ku で書かれていて、ソースもディスクに入っています。`sh /usr/src/ku/selfhost.sh` を実行すると、セルフコンパイルを 2 回行い、結果が一致するかを確かめます（SD カードで 17 分）。`sh /usr/src/ku/race/race.sh` は、6 つのプログラムをその場でコンパイルし、GCC でコンパイルした C 版と速度を比べます。詳しくは[デモの手順](https://github.com/jl1nie/turboku/blob/main/docs/ja/DEMO.md)へ。v0.1.2 までのイメージには ku が入っていません。

**止める前やリセットする前には**、終了処理をします。

```text
# reboot
```

`CamelForth` がもう一度表示されたら、2 台とも、すべてディスクに書かれています。そのあとプログラムが FUZIX をもう一度起動するので、ログインの表示までに Stop を押してください。

**終了処理をせずに止めたときは**、次の起動でディスクの点検が始まり、質問が出ます。2 回とも `y` と Enter で答えます。

```text
Filesystem was not cleanly unmounted.
Device 0 has fsize = 16384 and isize = 128. Continue? y
Rebuild free list? y
```

1 分ほどかかり、終わると自動で起動し直します。2 台目のディスクも、日付と時刻の質問のあとに同じように点検されます。こちらは起動し直さず、そのまま続きます。

`fuzix6809-games.img` をコピーすれば、自分のファイル用のディスクとしても使えます。2 台目に選ぶと、同じく `/usr/games` に入ります。

v0.1.1 までのイメージは、2 台目を自動ではマウントしません。ログインしてから `mount /dev/hda2 /usr/games` を実行してください。

中身は FUZIX の Multicomp09 版で、変更は 4 点です。メモリ配置の切り替え中に割り込みが入っても暴走しないこと、`reboot` が動くこと、端末の設定をこのコンソールに合わせたこと、2 台目のディスクを起動時にマウントすることです。変更点と作り方は [fuzix6809/](../../fuzix6809) にあります。FUZIX のゲームのうち、フリーソフトでないものと、ライセンスの記述がないものは外しています。

## 6. NitrOS-9

```text
OS9:dir /dd/cmds
OS9:basic09
```

プログラムは Ctrl-E で止まります。行エディタ `edit` の使い方と BASIC09 のデモは [README](README.md) にあります。

**ku と TurboKu** は、アプリで作ったディスクに入っています。言語は FUZIX のものと同じです。

```text
OS9:chd /dd/examples
OS9:tku hello.ku
```

F9 でコンパイル、F4 で実行、Alt+X で終了です。エディタを使わないときは `ku hello.ku`、続けて `/dd/examples/hello` です。`/dd/cmds` の外にあるプログラムは、フルパスで実行します。

**自分のファイル用のディスク：** システムのディスクの空きは約 500 KB です。足りなければ、設定の **Second disk** で **New empty disk…** を選ぶと、4 MB のディスクができます（コマンドラインでは `tn20k --new-disk data.dsk`）。NitrOS-9 からは `/d1` に見えます。

```text
OS9:makdir /d1/WORK
OS9:copy /dd/examples/hello.ku /d1/WORK/hello.ku
OS9:dir /d1/WORK
OS9:free /d1
```

自分のファイルを `/d1` に置いておけば、システムのディスクを作り直しても消えません。Level 1 のイメージと、2026 年 12 月 25 日より前に作った Level 2 のイメージには、`/d1` がありません（`ERROR #221` になります）。

## 7. うまくいかないとき

| 症状 | 確認すること |
|---|---|
| "the board does not answer" と出る | もう一度試します。直らなければ、ボードの USB ケーブルを抜いて挿し直します（ボードの USB チップが止まることがあります）。それでもだめなら、書き込みが済んでいるか、ほかのプログラムがポートを使っていないかを確認します |
| ボードが見つからない | FTDI のドライバ、USB ケーブル（充電専用のものがあります）、`tn20k --list` の表示。Windows では、デバイスマネージャーの「ポート」に "USB Serial Port (COM…)" が出ているか |
| `FUZIX` や `NITROS9` が入力されても起動しない | このマシン用のイメージではありません。一覧に "boots" と出るものを使います |
| PC のプログラムを閉じたら画面が止まった | ディスクを待っています。起動し直してください |
| SD カードから起動しない | `.img` を、ファイルのコピーではなく、カード全体に書き込んだか。カードに入っている OS を選んだか。別のカードでも試す |
| ICE を使いたい | プログラムの実行中に `rs6809 --fpga tcp:127.0.0.1:6820 --ice` |
