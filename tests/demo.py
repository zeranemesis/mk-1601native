"""Fabrique un petit programme libre pour Mega Drive : des rayures qui défilent et changent de couleur. Aucune ROM du commerce ici.

    python tests/demo.py demo.md
"""
import struct, sys

code = bytes.fromhex(
    "46FC 2700  41F9 00C0 0004  43F9 00C0 0000"  # sans interruptions ; a0 : commandes, a1 : donnees de l'image
    "30BC 8004  30BC 8144  30BC 8230  30BC 8407  30BC 8700  30BC 8B00  30BC 8C81  30BC 8D2F  30BC 8F02  30BC 9001"
    "20BC C000 0000  32BC 0420  32BC 0E00  32BC 00EE  32BC 0EEE"  # couleurs
    "20BC 4020 0000"  # carreaux 1 (uni) et 2 (raye)
    + "22BC 1111 1111" * 8 + "22BC 2222 2222  22BC 3000 0003" * 4 +
    "20BC 4000 0003  343C 07FF  3602  E64B  B543  0243 0001  5243  3283  51CA FFF0"  # rayures
    # Une fois par image : attendre, puis changer une couleur et faire defiler.
    "3210  0801 0003  67F8  3210  0801 0003  66F8"
    "5240  20BC C002 0000  3200  E449  0241 0EEE  3281  20BC 7C00 0002  3280"
)
code += bytes.fromhex("60") + struct.pack("b", 0)  # remplace juste apres
start = code.index(bytes.fromhex("3210 0801 0003 67F8"))
code = code[:-1] + struct.pack("b", start - len(code))
rom = bytearray(0x20000)
rom[:8] = struct.pack(">II", 0xFFFE00, 0x200)
for at in range(8, 0x100, 4): rom[at:at + 4] = struct.pack(">I", 0x200 + len(code))
rom[0x100:0x200] = (b"SEGA MEGA DRIVE " + b"(C)LIBRE 2026.12" + b"ESSAI LIBRE".ljust(48) * 2 + b"GM 00000000-00" + b"\0\0" + b"J".ljust(16)
                    + struct.pack(">IIII", 0, len(rom) - 1, 0xFF0000, 0xFFFFFF)).ljust(0xF0) + b"JUE".ljust(16)
rom[0x200:0x200 + len(code) + 2] = code + bytes.fromhex("4E73")  # RTE pour tout le reste
rom[0x18E:0x190] = struct.pack(">H", sum(struct.unpack(">%dH" % ((len(rom) - 0x200) // 2), rom[0x200:])) & 0xFFFF)
open(sys.argv[1], "wb").write(rom)
