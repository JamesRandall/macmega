# MacMega

A Sega Mega Drive (or Genesis) emulator for the Mac and Linux: a Rust core with a native app for each (SwiftUI and Metal, or GTK 4 and libadwaita), a Game Library, a debugger that steps backwards, and an MCP server for AI agents.

![The welcome screen](docs/welcome.jpg)

It comes with three small programs of its own, so there's something to run. It doesn't come with games: use cartridges you own.

MacMega is a sibling of the [Acorn Playground](https://acornplayground.org) emulators, and is built the way they are:

- **[MacBeeb](https://github.com/acorn-playground/macbeeb)**: the BBC Micro
- **[MacElk](https://github.com/acorn-playground/macelk)**: the Acorn Electron
- **[MacArch](https://github.com/acorn-playground/macarch)**: the Acorn Archimedes

You can try all three in your browser at [acornplayground.org](https://acornplayground.org).

## Build and run

You need macOS 26, Xcode 26 and Rust (`rustup`, with the `aarch64-apple-darwin` target, and `x86_64-apple-darwin` for universal builds).

```sh
scripts/build-app.sh && open build/MacMega.app
DEV=1 scripts/build-app.sh      # while working on it: quicker
```

`scripts/release.sh` makes a signed and notarised release.

### On Linux

MacMega is a GNOME app on Linux, with the same core, library, debugger and agent tools. Releases have a `.deb` for Ubuntu and Debian (26.04's libraries or later) and a `.tar.xz` with an installer for others, for Intel and Arm. To build it you need Swift 6.2, Rust, GTK 4 and libadwaita:

```sh
scripts/linux-deps.sh           # what it builds against
scripts/install-linux.sh        # builds it, and installs it in ~/.local
```

Shortcuts use Ctrl where this page has ⌘. [docs/linux.md](docs/linux.md) has the rest.

## The app

![Comets, one of the programs that come with it](docs/console.jpg)

- **Welcome screen**, with ways into the console, the library and the debugger. Choose what opens first at its foot.
- **Cartridges**: MD, GEN, BIN and SMD, zipped or not. **Source**: `.asm` files are assembled and run. Open one, drop it on the window, or double-click it in the Finder.
- **Game Library** (⌘L): drag in ROMs or whole folders. They stay where they are. Covers are yours to choose. The Mega Classics shelf is a Top 25 that lights up as you add your own.
- **States**: Quick Save ⌘S, Quick Load ⌥⌘S, four slots, or files. Games continue where you left them.
- **Saved games**: a cartridge's own memory, battery or EEPROM, is kept as an `.srm` file, which you can copy in and out.
- **Rewind** (⌘Z, or ⌥⌘Z for the timeline) over the last minute.
- **Controllers**: anything that works with your Mac, for two players, with six buttons or three. Or the keyboard: arrows, Z, X and C are A, B and C, A, S and D are X, Y and Z, Return Start, Space Mode. Change them in Settings. Your mouse can be the Mega Mouse.
- American, Japanese and European consoles, chosen by the cartridge or by you; sharp, smooth or CRT display, screenshots, movies, full speed.

## The debugger (⌘D)

![The debugger, stopped at the end of a picture](docs/debugger.png)

Disassembly with your source lines, for the 68000 and the Z80; an editor for every kind of memory; registers, the call stack and the hardware. Breakpoints on code, reads, writes, interrupts, crashes and lines of the picture, with conditions, counts, and messages instead of stopping. Step over F6, into F7, out F8, a frame F9, **back ⇧F7**, and run backwards to a breakpoint ⇧F5. Trace, profile, and change instructions as it runs.

**Video Memory** (⇧⌘D) shows the planes, tiles, sprites and colours. **Hardware** shows each register written on the way down the picture, the eleven voices (six FM, the samples, and the PSG's four; click one to silence it), and DMA.

Expressions work wherever an address does: `a0 + 4`, `w[$FF8002]`, `Main`. Symbols come from the assembler, or from a C compiler's ELF file, vasm's or vlink's listings, or a plain list of names and addresses.

**VS Code**: `Tools/vscode` is an extension that debugs in the app's window. Any editor with DAP can use `macmega-mcp --dap --attach`.

## AI agents (MCP)

MCP ▸ Connect an AI Agent… has the command for Claude Code or Codex. With `--attach` agents use the console in the window as you watch, and the Activity Log shows what they did; without it, `macmega-mcp` has a hidden one of its own. There are tools to play, look, search memory, set breakpoints, step, patch, trace and profile.

## Layout

| | |
|---|---|
| `core/` | The console, in Rust: the 68000, the Z80, the VDP and its DMA, the YM2612 and PSG, cartridges; rewind, debugger, assembler, symbols. `session.rs` puts them behind named commands |
| `ffi/` | The C interface Swift uses |
| `cli/` | `macmega-cli`: runs, inspects and measures without a window |
| `resources/programs/` | Hello, Marbles and Comets, in 68000 source |
| `Apps/MegaKit` | Swift over the C interface |
| `Apps/MacMega` | The app; its Linux interface is in `Linux/` |
| `Apps/System` | The libraries it uses on Linux |
| `Tools/MegaAgent`, `Tools/macmega-mcp` | MCP and DAP |

The core is deterministic: the same input gives the same machine to the cycle, which is what makes rewind and stepping backwards work.

## Tests

```sh
cargo test --profile quick                    # the core
swift test                                    # the agent tools (after scripts/build-core.sh)
Tests/scripts/agents.py mcp build/MacMega.app/Contents/MacOS/macmega-mcp resources/programs/Comets.asm
Tests/scripts/agents.py dap build/MacMega.app/Contents/MacOS/macmega-mcp resources/programs/Comets.asm
Tests/scripts/selftest.sh FOLDER              # the app
Tests/scripts/wasm.mjs WEBSITE                 # the WebAssembly build (after scripts/build-wasm.sh)
```

`selftest.sh` goes through the app's windows, and leaves pictures and `results.txt` in the folder. It keeps its settings and files apart from yours.

The core's own tests cover stepping and going back, states, breakpoints, DMA, cartridges and controllers. Besides those:

- **68000**: all 317,500 cases in 127 files of SingleStepTests' m68000 suite, for registers, memory, each bus access and time. Set `SST_68000` to its `v1` folder.
- **Z80**: all 1,604 files of the z80 suite (`SST_Z80`), and ZEXALL's 67 tests.
- **YM2612**: twelve scripts of register writes sound exactly as they do from Nuked OPN2.
- **Whole console**: 65 of 72 moments in AYTHER Homebrew's test ROM match its reference pictures (`AYTHER`). The other seven differ, as far as we can tell because they were caught mid-load, where a fraction of a frame shows; the test names them and allows for them.
- **Homebrew**: 35 free ROMs, mostly SGDK's samples, start and show what we'd expect by eye, but for SGDK's Bad Apple (below). SGDK's flash save sample finds no flash memory, which isn't emulated.

## What it doesn't do yet

- The SVP chip (Virtua Racing), the 32X and the Mega-CD.
- Master System games, and the VDP's mode 4.
- Controller adapters for four players, J-Cart, light guns and lock-on cartridges.
- The dots seen when colours change mid-line, and the window's glitch beside a scrolled plane.
- Cartridges that save to flash memory.
- The Z80 gives up its bus between instructions, where the real one can in the middle of one. SGDK's Bad Apple sample replaces the Z80's program without a reset, and stops at a black screen here.
- A save state made mid-picture doesn't have the part already drawn.

## Thanks

To the authors of [SingleStepTests](https://github.com/SingleStepTests), of ZEXALL, and of [Nuked OPN2](https://github.com/nukeykt/Nuked-OPN2), which the FM sound was checked against; and to AYTHER Homebrew and [SGDK](https://github.com/Stephane-D/SGDK) for ROMs to test with. Licences are in `Licences/`.

MacMega is free under the GPL, version 3 or later. Mega Drive and Genesis are trademarks of Sega, which has nothing to do with this.

## Licensing

This project is publicly distributed under the GNU General Public License, version 3 or later.

James Randall, as copyright holder, retains the right to distribute and license his original code under alternative terms, including incorporation into proprietary commercial products published under the Playable Things brand.

Third-party components remain subject to their respective licences. This statement does not alter the rights granted to recipients under the GNU General Public License.
