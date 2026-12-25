"""python tests/demo.py <file.md>
Makes a small program for the console, entirely ours: noise on both planes and in the sprites, moved each time by a long sum in memory.
It stands for a game wherever none can be, and is about as heavy as one gets."""
import struct, sys
c=bytearray()
def w(h): c.extend(bytes.fromhex(h.replace(' ','')))
def dbra(d,lab): c.extend(struct.pack('>Hh',0x51C8|d,lab-(len(c)+2)))
w('46FC2700 41F900C00004 43F900C00000')
for r in (0x8004,0x8144,0x8230,0x8328,0x8407,0x8578,0x8700,0x8AFF,0x8B03,0x8C81,0x8D3F,0x8F02,0x9011,0x9100,0x9200): w('30BC%04X'%r)
w('7401 20BC40000000 323C7FFF'); l=len(c); w('3282 06421357'); dbra(1,l)
w('20BCC0000000 723F'); l=len(c); w('3282 06420357'); dbra(1,l)
top=len(c); w('47F900FF0000'); m=len(c)
w('361B D443 B543 3743FFFE C4C3 B7FC00FFF000'); c.extend(bytes([0x65,(m-len(c)-2)&255]))
w('20BC40000010 3282'); c.extend(bytes([0x60,(top-len(c)-2)&255]))
r=bytearray(0x20000); r[0:8]=bytes.fromhex('00FFFE0000000200')
for k in range(8,0x100,4): r[k:k+4]=bytes.fromhex('00000200')
r[0x100:0x110]=b'SEGA MEGA DRIVE '; r[0x110:0x1F0]=b' '*0xE0; r[0x1A0:0x1A8]=bytes.fromhex('000000000001FFFF'); r[0x1F0:0x200]=b'JUE'.ljust(16)
r[0x200:0x200+len(c)]=c
open(sys.argv[1], 'wb').write(r)
