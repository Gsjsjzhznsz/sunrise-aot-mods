"""Draws icon.png: the switch from the menu, 16x16 pixels enlarged to 128."""
import struct, zlib, pathlib
def mix(a,b,t): return tuple(round(a[i]+(b[i]-a[i])*t) for i in range(3))
h=lambda c:(c>>16&255,c>>8&255,c&255)
top,low=h(0x3A4684),h(0xF59048)
px=[[mix(top,low,(y/10)**1.4 if y<11 else 1) for x in range(16)] for y in range(16)]
for y in range(5,11):
    for x in range(5,11): px[y][x]=h(0xFFE3A0)
for y in range(6,11):
    for x in range(6,10): px[y][x]=h(0xFFF8E2)
far=[5,5,6,6,7,7,6,6,5,5,5,6,7,7,6,6]; near=[3,4,4,5,5,4,4,3,3,3,4,4,4,3,3,3]
for x in range(16):
    for y in range(16-far[x],16): px[y][x]=mix(low,h(0x1B1A22),.62)
    for y in range(16-near[x],16): px[y][x]=h(0x1B1A22)
S=8; rows=b''
for y in range(16*S):
    rows+=b'\0'+b''.join(bytes(px[y//S][x//S])+(b'\0' if (x//S,y//S) in {(0,0),(15,0),(0,15),(15,15)} else b'\xff') for x in range(16*S))
def ch(t,d): return struct.pack('>I',len(d))+t+d+struct.pack('>I',zlib.crc32(t+d))
pathlib.Path(__file__).parent.parent.joinpath('icon.png').write_bytes(b'\x89PNG\r\n\x1a\n'+ch(b'IHDR',struct.pack('>IIBBBBB',128,128,8,6,0,0,0))+ch(b'IDAT',zlib.compress(rows,9))+ch(b'IEND',b''))