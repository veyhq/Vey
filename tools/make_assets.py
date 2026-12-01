import io, os

OUT = os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "dvizhgo", "assets")
SRC_3D = r"C:\Users\superstilist\Downloads\dvizhgo-logo-3d-transparent.svg"
SRC_FLAT = r"C:\Users\superstilist\Downloads\dvizhgo-logo-transparent.svg"

s = io.open(SRC_3D, encoding="utf-8").read()
head = s[: s.index('<g id="dvizhgo-3d"')]
tail = "</svg>"

word_paths = [
    '<path d="M0,-200 H52 A100,100 0 0 1 52,0 H0 Z M50,-152 H52 A52,52 0 0 1 52,-48 H50 Z" fill="#F0E9D8"/>',
    '<path d="M162,-140 L216,-140 L232,-90.22 L248,-140 L302,-140 L257,0 L207,0 Z" fill="#F0E9D8"/>',
    '<path d="M310,-140 H360 V0 H310 Z" fill="#F0E9D8"/>',
    '<path d="M370,-140 L496,-140 L496,-98 L434,-42 L496,-42 L496,0 L370,0 L370,-42 L432,-98 L370,-98 Z" fill="#F0E9D8"/>',
    '<path d="M506,-200 H556 V-137.08 A70,70 0 0 1 646,-70 V0 H596 V-70 A20,20 0 0 0 556,-70 V0 H506 Z" fill="#F0E9D8"/>',
]
go_paths = [
    '<path d="M852.94,-165.56 A90,102 0 1 0 874,-100 H788 V-60 H811.99 A40,56 0 1 1 814.64,-136 Z" fill="#F0E9D8"/>',
    '<path d="M884,-100 A90,102 0 1 1 1064,-100 A90,102 0 1 1 884,-100 Z M934,-100 A40,56 0 1 1 1014,-100 A40,56 0 1 1 934,-100 Z" fill="#F0E9D8" fill-rule="evenodd"/>',
    '<path d="M963.88,-126.51 Q959,-130 959,-124 L959,-76 Q959,-70 963.88,-73.49 L996.12,-96.51 Q1001,-100 996.12,-103.49 Z" fill="#FF5A2E"/>',
]
plate = '<path d="M660,-229 Q660,-235 666,-235 L1062,-235 Q1068,-235 1072.24,-230.76 L1093.76,-209.24 Q1098,-205 1098,-199 L1098,29 Q1098,35 1092,35 L696,35 Q690,35 685.76,30.76 L664.24,9.24 Q660,5 660,-1 Z" fill="#171714"/>'
plate_shift = '<path d="M660,-229 Q660,-235 666,-235 L1062,-235 Q1068,-235 1072.24,-230.76 L1093.76,-209.24 Q1098,-205 1098,-199 L1098,29 Q1098,35 1092,35 L696,35 Q690,35 685.76,30.76 L664.24,9.24 Q660,5 660,-1 Z" fill="#FF5A2E" transform="translate(12 12)"/>'


def write(name, frag):
    io.open(os.path.join(OUT, name), "w", encoding="utf-8").write(head + frag + tail)


frag = '<g id="dvizhgo-3d" transform="translate(40 287.5)">'
for i, p in enumerate(word_paths):
    frag += '<g class="lg-piece" id="lg-w%d">%s</g>' % (i, p)
for i, p in enumerate(go_paths):
    frag += '<g class="lg-piece" id="lg-g%d">%s</g>' % (i, p)
frag += '<circle id="lg-ball" cx="335" cy="-175" r="25" fill="url(#ball)"/>'
frag += "</g>"
write("logo-pieces.svg", frag)

frag2 = '<g id="dvizhgo-3d" transform="translate(40 287.5)"><g id="wordmark">'
frag2 += "".join(word_paths)
frag2 += '<circle cx="335" cy="-175" r="25" fill="url(#ball)"/></g>'
frag2 += '<g id="go-tag">' + plate_shift + plate + "".join(go_paths) + "</g></g>"
write("logo-final.svg", frag2)

f = io.open(SRC_FLAT, encoding="utf-8").read()
f = f.replace('fill="#1A1914"', 'fill="#F0E9D8"')
f = f.replace('fill="#EEE6D6"', 'fill="#F0E9D8"')
write("logo-flat.svg", f[f.index('<g id="dvizhgo"'):])
print("assets written")
