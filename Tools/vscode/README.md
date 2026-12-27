# MacMega: Mega Drive debugger

Debug Mega Drive programs from VS Code, running in [MacMega](../../README.md)'s window.

Press F5 in some 68000 source, or with a configuration like this in `launch.json`:

```json
{ "type": "macmega", "request": "launch", "name": "Run", "program": "${workspaceFolder}/main.asm" }
```

MacMega assembles `.asm` files itself. If you build with something else, make `program` the ROM and `symbols` its listing (from vasm’s `-L`, or AS, which has your source lines), its ELF file, or a `.sym` or `.map`. `"request": "attach"` joins whatever's running in the window.

There are breakpoints on lines, functions, instructions and data, with conditions, counts and log messages; stepping back and running backwards, over the last minute; registers (which you can change), memory and disassembly.

To install it from here: `npx @vscode/vsce package` in this folder, then *Install from VSIX…* in VS Code.
