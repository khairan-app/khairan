#!/usr/bin/env python3
"""Marks a symbol that a Mach-O object defines as a weak definition: next to another library that defines it too, the linker
then keeps one of the two instead of refusing both. `make echo-canceller` does it with Rust's exception routine. Apple's
tools do not offer it, and the `objcopy` that comes with Rust does not start without the `llvm-tools` component.

    scripts/weaken-symbol.py <object.o> <symbol>
"""

import struct
import sys

MH_MAGIC_64, MH_OBJECT = 0xFEEDFACF, 1
LC_SYMTAB = 2
N_STAB, N_TYPE, N_SECT, N_EXT = 0xE0, 0x0E, 0x0E, 0x01
N_WEAK_DEF = 0x0080


def weaken(data: bytearray, symbol: bytes) -> int:
    """Weakens the external definitions of `symbol` in `data`; answers how many there were."""
    magic, _, _, kind, commands, _, _, _ = struct.unpack_from("<8I", data, 0)
    if (magic, kind) != (MH_MAGIC_64, MH_OBJECT):
        raise SystemExit("not a 64-bit Mach-O object")
    found, at = 0, 32
    for _ in range(commands):
        command, size = struct.unpack_from("<2I", data, at)
        if command == LC_SYMTAB:
            symbols, count, strings, _ = struct.unpack_from("<4I", data, at + 8)
            for entry in range(symbols, symbols + 16 * count, 16):
                name, what, _, description = struct.unpack_from("<IBBH", data, entry)
                start = strings + name
                defined = not what & N_STAB and what & N_TYPE == N_SECT and what & N_EXT
                if defined and data[start : start + len(symbol) + 1] == symbol + b"\0":
                    struct.pack_into("<H", data, entry + 6, description | N_WEAK_DEF)
                    found += 1
        at += size
    return found


def main() -> None:
    path, symbol = sys.argv[1:]
    with open(path, "rb") as file:
        data = bytearray(file.read())
    if weaken(data, symbol.encode()) != 1:
        raise SystemExit(f"{path} does not define {symbol}")
    with open(path, "wb") as file:
        file.write(data)


if __name__ == "__main__":
    main()
