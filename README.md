# Aurora

A console-style game launcher written in Rust (egui + gilrs). You just press **JOGAR** (Play).

> The on-screen text is currently in Brazilian Portuguese.

## Why "Aurora"?

*Aurora* is the Latin word for **dawn**, the first light of the day, and it is also the name of the polar lights. A launcher is the first thing you see before a game starts, and this one is meant to feel like turning on a console.

> Author's note: this section only explains the word. The author's own reason for choosing the name is not recorded in the project; add it here.

## Features
- Cover-carousel interface, fully navigable with a gamepad (Xbox/PlayStation through XInput) or the keyboard.
- Cover art downloaded automatically (libretro-thumbnails) with fuzzy name matching and a disk cache.
  PS3/PS4 games stored as folders use the game's own `ICON0.PNG`/`icon0.png` and the title from `PARAM.SFO`.
- Detects on its own: Nintendo Switch (Eden), PPSSPP, RPCS3, PCSX2,
  Xenia (Xbox 360), shadPS4 and KytyPS5 (PS5, experimental). Also Dolphin, DuckStation, Azahar, melonDS, mGBA, Mesen (NES), bsnes (Super Nintendo), BlastEm (Mega Drive), Project64 (Nintendo 64), Flycast
  One emulator per console.
- Controllers: Xbox and any other SDL/HID gamepad (PlayStation, Switch Pro, generic), up to 8 at once, each with its own player profile.
- Identifies ISOs (PSP/PS2/PS3/Xbox 360/GC/Wii) by their contents, even when they share one folder.
- Favorites, "recently played" and play time.

## Controls

Every screen also shows its own buttons at the bottom. They follow what you are using: touch the keyboard and the hints show keys, press a gamepad button and they show gamepad buttons again.

The keyboard is laid out like a gamepad: **arrows** to move, **I J K L** as the four face buttons (same positions), **Enter** as Start and **Backspace** as Select.

### While a game is running

**To close the game and go back to Aurora:**

| Step | Keyboard | Gamepad |
|---|---|---|
| 1. Open the in-game menu | **Backspace + Enter** (or **Ctrl+Alt+Q**) | Hold **Select + Start**, or press **Guide** |
| 2. Highlight **Fechar o jogo e voltar ao Aurora** (close the game) | Arrow keys | D-pad / left stick |
| 3. Confirm | **Enter** | **A** |

**Esc** (or **B**) closes the menu and returns to the game.

```mermaid
flowchart LR
    hold["Hold Select + Start"] --> menu(["In-game menu"])
    guide["Guide button"] --> menu
    keys["Backspace + Enter"] --> menu
    menu -- "A / Enter" --> pick["Choose an option"]
    menu -- "B / Esc" --> game["Back to the game"]
```

On the first run (and once after updating) a tour shows everything Aurora does, ending with the whole gamepad and keyboard drawn out. Open it again any time in **Settings > Como usar o Aurora**.

### In Aurora

| Gamepad | Keyboard | Action |
|---|---|---|
| D-pad / analog stick | Arrow keys | Navigate |
| A | K or Enter | Select / Play |
| B | L or Esc | Back |
| Y | I or F2 | Favorite |
| X | J or F4 | Game options (graphics, system, cover, hide) |
| Select | Backspace or F5 | Search with the on-screen keyboard (you can type there) |
| LB / RB | Q / E | Switch system |
| LT / RT | 1 / 3 (or Page Up / Page Down) | Skip 8 games |
| Start | O or F1 | Settings |
| — | F3 | Jump to the next letter |
| — | F11 | Fullscreen |

### In games

| Gamepad | Keyboard |
|---|---|
| Bottom / right / left / top button | K / L / J / I |
| Start / Select | Enter / Backspace |
| LB / RB | Q / E |
| LT / RT | 1 / 3 |
| Stick clicks (L3 / R3) | 2 / 4 |
| Right stick | T F G H |

Movement depends on the console's main control:

| Console | Arrow keys | W A S D |
|---|---|---|
| PlayStation 1, 2, 3, Xbox 360 | D-pad | Left stick |
| Nintendo 64, GameCube, 3DS | Analog stick | D-pad |

On Nintendo 64: **K** = A, **J** = B, **1** = Z, **Q** / **E** = L / R, **T F G H** = C buttons.

The same layout is set up for PlayStation 1, 2 and 3, PSP, PS Vita, Nintendo 64, GameCube, 3DS, DS, NES, Super Nintendo, Game Boy, Mega Drive, Dreamcast, PS4 and Xbox 360. Each key stands for a gamepad button, so the game reacts as it does to that button. A key mapping you changed yourself is kept.

- On 3DS, Nintendo 64, PS3 and Xbox 360 the keyboard is used when no gamepad is connected as the game starts.
- On PS4 (shadPS4) it applies from the second time a game is opened, because the emulator creates its file on the first one.
- Switch (Eden) and PS5 (KytyPS5) keep their own factory keys. On KytyPS5, J is Cross and K is Square.

## Building
```
cargo build --release
```
If the project path is long, set `CARGO_TARGET_DIR` to a short folder (the linker has a 260-character path limit).

Data (config, library, covers) lives in `%LOCALAPPDATA%\aurora\Aurora\data`.

## Tests

The end-to-end tests (`tests/`, one file per area, with shared helpers in `tests/common/mod.rs`) open the real `Aurora.exe` with isolated data and press the buttons from a script (`AURORA_SCRIPT`, e.g. `settings,to:FPS,accept,back`; `to:text` moves down to the Settings row with that text). They check what the program logs (`AURORA_LOG`), writes (`config.toml`, `library.json`) or does. They cover: starting up, navigating games and systems, favorites (also after a restart), settings, search, game options, quitting, first run, launching a game (with a fake emulator, `fakeemu`), play time, the save cycle (goes to the cloud by itself and comes back on a new PC), the command line and setup of each emulator, the in-game menu, and the controller mapping of each emulator. The test instance never touches the real OneDrive.

Aurora has an automatic test suite so that nothing that already works breaks without warning:

```powershell
cargo test --release
```

What it covers:

- **Controller**: every button (gilrs and XInput) does the right action in the menu, analog dead zone, repeat while held, and the controller setup in RPCS3, PCSX2, Dolphin, mGBA and bsnes (BlastEm already maps Xbox/PlayStation pads, and Aurora removes its on-screen menu shortcuts) (a mapping the user made is never overwritten).
- **Sound**: the intro and effects are valid WAV files for Windows, audible, not clipping and with the right length.
- **Emulators**: the console/emulator table is consistent; each emulator's command line passes the game and opens no windows (Dolphin, RPCS3, PCSX2, DuckStation).
- **Library**: the scan finds games of every console (file and folder), ignores updates, DLC and system folders, and keeps favorites and choices when rescanning.
- **Configuration, resolutions, updates, cloud saves, archive extraction, firmware and Vita**.
- **Installer**: version matches the program, accents (UTF-8 with BOM) and the antivirus message.
- **Real execution**: opens `Aurora.exe` with isolated data and checks that it does not crash, builds the library and survives corrupted files.

On every `git push`, GitHub runs everything again (the *Actions* tab) and emails you if something fails. On CI, the tests that open a window are skipped (`AURORA_SKIP_GUI_TESTS=1`); on your computer they run. The controller tests only run with an Xbox controller connected, and print "PULADO" (skipped) otherwise.

Code style follows the Rust defaults: `cargo fmt` (see `rustfmt.toml`) and `cargo clippy`.

## Did Windows say it is a virus?

Windows Defender may flag `Aurora.exe` with a name such as `Trojan:Win32/Bearfoos.A!ml` and remove it. The `!ml` suffix marks an **automatic** suspicion (machine learning) about new programs without a digital signature, and this kind of alert is often wrong. Aurora is an open-source project, and everything it does is in this repository: it opens emulators, downloads emulators and firmware from their official sites, copies saves to the OneDrive folder and shows the performance panel. No part of it sends your data to the project's servers.

You do not have to take my word for it. Check:

1. **Code:** read the code in `src/` or build it yourself (see "Building"). What you build is equivalent to the release.
2. **File:** on the release page, GitHub shows the SHA-256 of each file. Compare it with the file you downloaded:
   ```powershell
   Get-FileHash .\Aurora-Setup.exe -Algorithm SHA256
   ```
3. **Other antivirus engines:** upload the file to https://www.virustotal.com and see what each one says.

**If Defender deleted the program and you decided to trust it:**
1. Open **Windows Security → Virus & threat protection → Protection history**, find the Aurora item and choose **Restore** (or **Allow**).
2. To keep it from happening again, under **Manage settings → Exclusions → Add or remove exclusions → Add an exclusion → Folder**, choose `%LOCALAPPDATA%\Programs\Aurora`.

This changes a protection of your Windows, so the decision is yours.

**Help fix the alert:** submit the file as a false positive at https://www.microsoft.com/wdsi/filesubmission (choose "Software developer"). Once Microsoft clears it, the warning goes away for everyone. Aurora is not digitally signed yet, because the certificate is paid.

## In-game menu
While playing, hold **Select + Start** (or the Guide button) on the gamepad, or **Ctrl+Alt+Q** on the keyboard.
Aurora comes to the front with: back to the game, close the game and return, save backup.

## Graphics
In Settings you set the global profile (resolution, renderer, VSync). Each game (X) can use its own profile.
Aurora writes the profile into the emulator's configuration before opening the game (keeping an `.aurora.bak` copy) and restores the original values
when the profile goes back to "Default". Supported: PCSX2, RPCS3, PPSSPP, Xenia, Ryujinx and Eden/Yuzu (renderer and VSync).

## Cloud saves (OneDrive or Dropbox, automatic)

Aurora uses the **OneDrive** folder that already comes with Windows, or your **Dropbox** folder if you have the Dropbox app installed: no sign-in inside Aurora and no setup. When both exist, pick one under **Settings → Saves in the cloud → Cloud service** (◄► switches). Switching never deletes anything from the other service; Aurora just sends your saves to the new one.
Everything is automatic: on start it downloads whatever is newer from the cloud and uploads what only exists on the PC;
before each game it brings the newest saves and, when the game closes, it uploads the new ones.

While a game is open, Aurora copies the save into the synced folder every few seconds as soon as the emulator writes it (and once more when the emulator closes), so the OneDrive or Dropbox app sees it right away. The upload itself is done by that app: Aurora starts it if it is closed, but cannot force it if it is paused or offline.

Layout: `OneDrive\Aurora\Saves\<Console>\<Game>\` (with one `aurora.json` per game). Memory cards that are not split per game
(PS2) go in the console's `_Compartilhado` (shared) folder. Save states do not go to the cloud. It only copies newer files and never deletes anything.

In a game's menu (X) you can turn syncing off for that game or upload/download right away. In Settings:
"Download the saves of all games from the cloud" (useful on a new PC) and "Cloud folder" to choose another folder.

## Startup

On start, Aurora shows an animation with the logo and plays the startup sound (any action button skips it). To turn it off: the `AURORA_NOSPLASH` variable; to mute all sounds: `AURORA_MUTE`.

## Emulator store

Under **Settings → Emulator store** Aurora lists the supported emulators (Eden, Dolphin, RPCS3, PCSX2, DuckStation, PPSSPP, shadPS4, Xenia Canary, KytyPS5, Azahar, melonDS, mGBA, Mesen, bsnes, BlastEm, Project64 and Flycast), each with its icon. With **A** it downloads the latest version from the official repository (Dolphin, BlastEm and Project64 from their official sites), checks the SHA-256 hash (when the project publishes one), extracts it into `%LOCALAPPDATA%\aurora\Aurora\data\emulators` and sets the path for you. Emulators you already have installed are not touched. Updating overwrites only the emulator's files, without deleting data.

Eden (Switch) is downloaded from the project's own site (git.eden-emu.dev).

## Nintendo 64
Put your games (`.z64`, `.n64`, `.v64`) in a folder called `N64` and install **Project64** from the emulator store (the 4.0 development build from pj64-emu.com). Before each game Aurora skips its welcome window, turns on the interpreter CPU core (the fast recompiler of this build shows a black screen), follows your "full screen games" setting and uses the N-Rage plugin in XInput mode: left stick = analog stick, right stick = C buttons, LT = Z, RT = R. Full screen keeps your monitor in the mode it is already using (on its own, Project64 may switch the refresh rate and leave some monitors black). Only Xbox-style (XInput) controllers are set up automatically; a plugin or `NRage.ini` you configured yourself is left alone.

## Performance

When idle, Aurora redraws only 4 times per second and wakes up by itself when the gamepad moves: about 0.2% CPU and 100 MB of memory.

## User and profiles

On first run Aurora asks for your user name and sets up, by itself, in the background and without windows, the emulators that need an account (a profile in Xenia; a name in RPCS3 and PPSSPP). In **Settings**, each connected controller (player 1 to 4) picks its profile: ◄► switches and **A** creates another. In Xenia the first-run notice is marked as seen. Use only games you own.

## Compressed games

A `.zip` or `.7z` inside a console's folder (e.g. `D:\PS1`) is unpacked automatically into a folder beside it; the original is kept. Password-protected archives, or ones that contain programs, are ignored.

## PS1

**PlayStation 2** needs the BIOS dumped from your own console; Aurora never downloads it. If none is found (in a `BIOS` folder near your games, or in PCSX2's `bios` folder), Aurora asks for the file on its own screen, controller in hand, before starting the game. PCSX2's setup wizard never shows up.

Aurora opens DuckStation already configured, with no wizard and with the controller mapped. If your console's BIOS is in the `PS1` folder (e.g. `scph5501.bin`), it is used; if not, Aurora downloads [OpenBIOS](https://github.com/grumpycoders/pcsx-redux/tree/main/src/mips/openbios), which is free and open, with lower compatibility than the original.

## PS3

If RPCS3 does not have firmware yet, Aurora downloads the official package from Sony's server and installs it without showing windows.

## Graphics and performance

In **Settings** (or in each game's options) choose the emulator's default, the console's native resolution, 720p, 1080p, 2K or 4K. Each emulator has its own steps, so the value applied is the closest one; on Xbox 360, 2K uses the same as 1080p. shadPS4 and mGBA have no such setting through Aurora.

**Ultra performance mode** (Settings, or a game's own graphics options) is meant for weak PCs. It trades picture quality for speed: native resolution (below native on PS3 and Switch), VSync off, the emulator process gets a higher priority, and each emulator gets its lighter options:

| Emulator | What changes |
|---|---|
| PCSX2 (PS2) | EE cycle rate -1 and cycle skip 1, multithreaded VU1 (4+ threads), basic blending, unsynchronized GPU readbacks, no filtering extras |
| DuckStation (PS1) | No MSAA, nearest texture filtering, no PGXP |
| PPSSPP (PSP) | Frame skipping, no anisotropic filtering or texture upscaling |
| Dolphin (GameCube/Wii) | Skips drawing while shaders compile, no MSAA/SSAA, unscaled EFB copies |
| RPCS3 (PS3) | 50% resolution scale, no MSAA, async shader recompiler |
| Project64 (N64) | GLideN64 at native resolution |
| Azahar (3DS), melonDS (DS), Flycast (Dreamcast), Vita3K | Lighter renderer and shader options |

Mega Drive, SNES, NES and Game Boy emulators are already light. Speed tricks can cause visual glitches or uneven motion in some games (above all on PS2): turn the mode off for that game, and Aurora puts the emulator's previous values back. It does not make a PC that is too weak run every game at full speed.

**Show FPS, CPU, GPU and memory in game** puts a panel in the corner of the screen. FPS is the number of frames delivered to the screen (limited to the monitor's refresh rate).

**Flickering screen on some notebooks:** Aurora makes the full-screen game window 2 pixels taller than the screen (clipped, nothing shows outside it) so the graphics driver does not switch it to exclusive full screen. This is automatic. Nintendo 64 games use the GLideN64 video plugin that ships with Project64, which shows only finished frames, unless you chose another video plugin yourself.

## PS Vita

With Vita3K (in the Emulator store), Aurora lists the games you extracted from your console: `.vpk`, `.zip` (inside a `PSVITA` folder) or the game folder. The official firmware is downloaded from Sony the first time. Store `.pkg` packages are encrypted and not supported.

## Covers

Downloaded automatically and shown whole, in each console's box shape (Switch has no automatic source yet). On PS3 the box cover is used (public [GameTDB](https://www.gametdb.com) database), found by the code stored in the game; the internal icon only shows until the cover is downloaded.

## Like a console

While you use the gamepad in fullscreen, the mouse pointer is hidden in the corner of the screen. If Xenia opens in a window with "Fullscreen games" on, Aurora switches to fullscreen. To leave a game: **Select + Start**.

## Update notices

On start, Aurora checks whether a new stable version of Aurora itself, or of an installed emulator, has been released. The notice appears at the top of the screen and in Settings. Emulators installed from the Store are updated with **A**. RPCS3, Xenia and DuckStation publish continuous builds and do not raise a notice.
