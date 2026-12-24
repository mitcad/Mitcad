# SPDX-License-Identifier: MIT
"""McMaster-Carr's articles of MitCad's metric and inch fasteners
(mitcad#6180, mitcad#6333), read from the supplier's public product and
table pages on 2026-12-22 and 2026-12-23 (each group's date). Only the part
numbers, materials with their strength class and finishes are recorded
here: no pack size, price, text, picture, model or dimension.

Every number is written in full, as the page shows it, and none is worked
out from another one: the supplier says that its numbers are not to be
constructed. A size whose
number was not seen has no article. To add one, open its product page and
hold it against the row; read single pages, not the catalogue.

An article is here only when its standard, thread, length, strength class
and finish are those of a row of make-fastener-library.py
(tools/cli/supplier-articles-test.py checks what the rows can tell):
- a screw's `threading` is its row's: "full" when the row's shank without
  thread is at most five pitches, the thread's run-out, else "partial";
- a DIN 934 nut from M5 on is the DIN row of its size, as in
  fastener_suppliers.py;
- `18-8` is a material of its own and never A2 or A2-70: the supplier states
  70,000 psi (about 480 MPa) for its 18-8 screws, A2-70 has 700 MPa.
make-fastener-library.py puts each article on the row of its own material
(the option Material).

Seen, but left out, as they fit a row only nearly:
- screws threaded to the head where the row is not: ISO 10642 from M3x25,
  M4x30, M5x30, M6x35, M8x40 and M10x50 on, the Grade 5 hex cap screws
  1/4-20 x 1 1/4 and x 2, the Grade 8 one 5/16-18 x 1 1/4;
- screws threaded partially where the row is threaded to the head: ISO
  10642 zinc plated M5x25, M6x25 and M6x30 and 18-8 M10x45, the Grade 8 hex
  cap screw 1/2-13 x 1 1/2;
- 18-8 inch hex nuts, whose pages name ASTM F594 and not ASME B18.2.2;
- narrow (SAE) washers of Grade 5, whose page names no standard;
- metric washers of class 8.8 and without a class (Rockwell B91 and B75,
  the rows' 200 HV is more);
- black-oxide 18-8 nuts; DIN 931 screws of M10, which are partially
  threaded.
"""

# The days the pages were read.
FIRST, SECOND = "2026-12-22", "2026-12-23"

SUPPLIER = {"id": "mcmaster", "name": "McMaster-Carr", "url": "https://www.mcmaster.com"}

# (component, standards the pages state, material, finish, threading, articles):
# a line per size, `length:part number`. The metric lengths are in mm, the
# inch ones in inches (`1-1/4`). Read on the FIRST day.
SCREWS = [
    ("iso4762", "ISO 4762 / DIN 912", "12.9", "black-oxide", "full", """
M3 8:91290A113 16:91290A120
M5 25:91290A252
"""),
    ("iso4762", "ISO 4762 / DIN 912", "18-8", "plain", "full", """
M4 10:91292A116
M6 20:91292A137
"""),
    ("iso10642", "DIN 7991", "10.9", "black-oxide", "full", """
M3 8:91294A128 10:91294A130 12:91294A132 16:91294A134 20:91294A136
M4 8:91294A188 10:91294A190 12:91294A192 16:91294A194 20:91294A196 25:91294A198
M5 8:91294A207 10:91294A208 12:91294A210 16:91294A212 20:91294A214 25:91294A216
M6 8:91294A232 10:91294A234 12:91294A236 16:91294A238 20:91294A240 25:91294A242 30:91294A244
M8 10:91294A278 12:91294A280 16:91294A282 20:91294A284 25:91294A286 30:91294A287 35:91294A288
M10 12:91294A320 16:91294A326 20:91294A328 25:91294A330 30:91294A332 35:91294A334 40:91294A335 45:91294A336
"""),
    ("iso10642", "DIN 7991", "10.9", "zinc-plated", "full", """
M3 8:91263A823 10:91263A824 12:91263A825 16:91263A864 20:91263A866
M4 8:91263A827 10:91263A828 12:91263A829 16:91263A830 20:91263A871 25:91263A872
M5 8:91263A831 10:91263A832 12:91263A833 16:91263A834
M6 8:91263A886 10:91263A887 12:91263A837 16:91263A838 20:91263A839
M8 10:91263A911 12:91263A912 16:91263A843 20:91263A844 25:91263A845 30:91263A846 35:91263A916
M10 12:91263A925 16:91263A926 20:91263A848 25:91263A849 30:91263A850 40:91263A851 45:91263A927
"""),
    ("iso10642", "DIN 7991", "10.9", "zinc-plated", "partial", """
M6 40:91263A842
"""),
    ("iso10642", "ISO 10642 / DIN 7991", "18-8", "plain", "full", """
M3 8:92125A128 10:92125A130 12:92125A132
M4 8:92125A188 10:92125A190 12:92125A192 25:92125A202
M5 8:92125A206
M8 10:92125A278 16:92125A282 20:92125A284
M10 16:92125A330
"""),
    ("iso4017", "ISO 4017 / DIN 933", "8.8", "zinc-plated", "full", """
M3 6:91280A102 8:91280A104 10:91280A106 12:91280A108 16:91280A112 20:91280A116 25:91280A121
M4 6:91280A127 8:91280A128 10:91280A132 12:91280A134 14:91280A135 16:91280A136 20:91280A140 22:91280A142
M4 25:91280A144 30:91280A148 35:91280A150 40:91280A152
M5 6:91280A221 8:91280A223 10:91280A222 12:91280A224 14:91280A225 16:91280A226 18:91280A161 20:91280A230
M5 22:91280A232 25:91280A234 30:91280A238 35:91280A240 40:91280A242 45:91280A244 50:91280A246
M6 6:91280A975 8:91280A321 10:91280A322 12:91280A324 14:91280A325 16:91280A326 18:91280A328 20:91280A330
M6 22:91280A332 25:91280A334 30:91280A338 35:91280A340 40:91280A342 45:91280A344 50:91280A346
M8 8:91280A978 10:91280A522 12:91280A524 14:91280A525 16:91280A526 18:91280A527 20:91280A530 22:91280A532
M8 25:91280A534 30:91280A538 35:91280A540 40:91280A542 45:91280A544 50:91280A546
"""),
    ("iso4017", "ISO 4017 / DIN 933", "8.8", "plain", "full", """
M3 6:91280A039 8:91280A040 10:91280A041 12:91280A042
M4 10:91280A043 16:91280A044 20:91280A045 25:91280A046 35:91280A047 40:91280A048
M5 10:91280A049 12:91280A050 14:91280A051 16:91280A052 20:91280A053 22:91280A054 25:91280A055 30:91280A056
M5 35:91280A057 40:91280A058 50:91280A059
M6 8:91280A060 10:91280A061 12:91280A062 14:91280A063 16:91280A064 18:91280A065 20:91280A066 22:91180A131
M6 25:91280A067 30:91280A068 35:91280A069 40:91280A070 45:91280A071 50:91280A072
M8 10:91280A078 12:91280A079 14:91280A080 16:91280A081 18:91280A082 20:91280A083 25:91280A084 30:91280A085
M8 35:91280A086 40:91280A087 45:91280A088
"""),
    ("iso4017", "ISO 4017 / DIN 933", "10.9", "zinc-plated", "full", """
M8 16:91310A528 20:91310A529 25:91310A531 30:91310A532 35:91310A534 40:91310A811
"""),
    ("iso4017", "ISO 4017 / DIN 933", "10.9", "plain", "full", """
M5 10:91310A121 12:91310A122 16:91310A123 20:91310A124 25:91310A125
M6 10:91310A126 12:91310A330 22:90447A120
"""),
    ("inch-hex-cap-screw", "ASME B18.2.1", "Grade 8", "zinc-yellow-chromate-plated", "full", """
1/4-20 1/2:92620A537 5/8:92620A539 3/4:92620A540 1:92620A542
5/16-18 1/2:92620A578 3/4:92620A581 1:92620A583
3/8-16 3/4:92620A622 1:92620A624 1-1/4:92620A626
"""),
    ("inch-hex-cap-screw", "ASME B18.2.1", "Grade 8", "zinc-yellow-chromate-plated", "partial", """
1/4-20 1-1/4:91257A544 1-1/2:91257A546 1-3/4:91257A548 2:91257A550 2-1/2:91257A552 3:91257A554
5/16-18 1-1/2:91257A587 1-3/4:91257A589 2:91257A591 2-1/2:91257A593 3:91257A595
3/8-16 1-1/2:91257A628 1-3/4:91257A630 2:91257A632 2-1/2:91257A634 3:91257A636
"""),
]

# (component, standards the pages state, material, finish, articles): a nut's
# or a washer's size and its part number. ASME B18.21.1 holds the plain
# washers of ASME B18.22.1, the rows' standard, since 2009; the supplier's
# SAE washers are its narrow series.
SIZED = [
    ("iso4032", "DIN 934", "8", "zinc-plated",
     "M3=90591A250 M4=90591A255 M5=90591A260 M6=90591A151 M8=90591A161 M10=90591A171"),
    ("iso4032", "DIN 934", "8", "plain",
     "M3=90592A085 M4=90592A090 M5=90592A095 M6=90592A016 M8=90592A022 M10=90592A024"),
    ("iso4032", "DIN 934", "18-8", "plain", "M5=91828A241 M8=91828A410 M10=91828A415"),
    ("iso7089", "ISO 7089 / DIN 125", "18-8", "plain", "M3=93475A210 M4=93475A230 M5=93475A240 M10=98689A214"),
    ("inch-plain-washer", "ASME B18.21.1", "Grade 8", "zinc-yellow-chromate-plated",
     "1/4=98023A029 5/16=98023A030 3/8=98023A031 1/2=98023A033"),
    ("inch-plain-washer", "ASME B18.21.1", "18-8", "plain",
     "1/4=96659A106 5/16=96659A107 3/8=96659A108 1/2=96659A110"),
]

# Read on the SECOND day (mitcad#6333). The Grade 8 screws 1/2-13 of 1,
# 1 1/4, 1 3/4 and 2 1/2 in name a military specification beside ASME
# B18.2.1 and SAE J429.
MORE_SCREWS = [
    ("iso4762", "ISO 4762 / DIN 912", "12.9", "black-oxide", "full", """
M3 10:91290A115
M4 10:91290A144 12:91290A148
"""),
    ("iso4762", "ISO 4762 / DIN 912", "18-8", "plain", "full", """
M3 6:91292A111 8:91292A112
M4 12:91292A117
"""),
    ("iso10642", "DIN 7991", "18-8", "passivated", "full", """
M5 10:92125A208 12:92125A210
"""),
    ("inch-hex-cap-screw", "ASME B18.2.1", "Grade 5", "zinc-plated", "full", """
1/4-20 1/2:92865A537
"""),
    ("inch-hex-cap-screw", "ASME B18.2.1", "Grade 8", "zinc-yellow-chromate-plated", "full", """
1/2-13 1:95362A543 1-1/4:95362A551
"""),
    ("inch-hex-cap-screw", "ASME B18.2.1", "Grade 8", "zinc-yellow-chromate-plated", "partial", """
1/2-13 1-3/4:95362A556 2:91257A720 2-1/2:95362A559 3:91257A724
"""),
    ("inch-hex-cap-screw", "ASME B18.2.1", "18-8", "plain", "full", """
1/4-20 1/2:92240A537
"""),
]

# The supplier's USS washers are the standard's wide series.
MORE_SIZED = [
    ("inch-hex-nut", "ASME B18.2.2", "Grade 5", "zinc-plated",
     "1/4-20=95462A029 5/16-18=95462A030 3/8-16=95462A031 1/2-13=95462A033"),
    ("inch-hex-nut", "ASME B18.2.2", "Grade 8", "zinc-yellow-chromate-plated",
     "1/4-20=91819A110 5/16-18=91819A120 3/8-16=91819A130 1/2-13=91819A140"),
    ("inch-plain-washer wide", "ASME B18.21.1", "Grade 5", "zinc-plated",
     "5/16=90108A172 3/8=90108A173 1/2=90108A174"),
    ("inch-plain-washer wide", "ASME B18.21.1", "Grade 8", "zinc-yellow-chromate-plated",
     "1/4=98026A029 5/16=98026A030 3/8=98026A031 1/2=98026A033"),
    ("inch-plain-washer wide", "ASME B18.21.1", "18-8", "plain",
     "5/16=93852A103 3/8=93852A104 1/2=93852A113"),
]


def screw_row(component, size, length):
    """The name of a screw's row in make-fastener-library.py."""
    if component == "inch-hex-cap-screw":
        return f"{size} UNC x {length.replace('-', ' ')} in"
    return f"{size}x{length}"


def sized_row(component, standard, size, series):
    """The name of a nut's or a washer's row."""
    if component == "inch-hex-nut":
        return f"{size} UNC"
    if component == "inch-plain-washer":
        return f"{size} {series.capitalize() or 'Narrow'}"
    if standard == "DIN 934" and size not in ("M3", "M4"):
        # Lower than ISO 4032's from M5 on.
        return f"{size} DIN 934"
    return size


def articles():
    """Every article: (component, row, standard, material, finish,
    threading, part number, the day it was read); threading None for a nut
    and a washer."""
    out = []
    for checked, screws in ((FIRST, SCREWS), (SECOND, MORE_SCREWS)):
        for component, standard, material, finish, threading, text in screws:
            for line in text.strip().splitlines():
                size, *pairs = line.split()
                for pair in pairs:
                    length, number = pair.split(":")
                    out.append((component, screw_row(component, size, length), standard, material, finish, threading,
                                number, checked))
    for checked, sized in ((FIRST, SIZED), (SECOND, MORE_SIZED)):
        for named, standard, material, finish, text in sized:
            component, _, series = named.partition(" ")
            for pair in text.split():
                size, number = pair.split("=")
                out.append((component, sized_row(component, standard, size, series), standard, material, finish, None,
                            number, checked))
    return out
