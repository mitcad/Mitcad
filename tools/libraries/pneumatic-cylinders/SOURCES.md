<!-- SPDX-License-Identifier: MIT -->
# Sources of the pneumatic cylinder designs

MitCad's ISO 15552 Cylinder, ISO 6432 Cylinder, ISO 21287 Compact
Cylinder and the ISO 15552 Foot Mounting, Flange Mounting, Rear Clevis,
Rod Clevis and Rod Eye are MitCad's own designs, built from box and
cylinder primitives (one hexagon sketch for the ISO 6432 nose nut), and
licensed MIT as the rest of the library (`LICENSE`). No third-party CAD
data is copied: the vendors' downloadable models are not in this
repository or in the library.

## The standards

- ISO 15552:2018: pneumatic cylinders with detachable mountings, 10 bar
  series, bores 32 to 320 mm (here bores 32 to 125 mm; larger bores
  later).
- ISO 6432:2015: round single rod cylinders, 10 bar series, bores 8 to
  25 mm.
- ISO 21287:2004: compact cylinders, 10 bar series, bores 20 to 100 mm.
- ISO 8140 (rod clevis) and ISO 8139 (spherical rod eye), the rod-end
  accessories ISO 15552 refers to.

The interface dimensions (what a mounting or a mating part depends on)
are facts of these standards, published widely in the catalogue tables of
every maker of standard cylinders. Each design keeps them as a table, one
row per bore, read with `XLOOKUP` of the option Bore:

| Table | Values of the standard | Letter in the standard |
|---|---|---|
| `ISO_15552` | rod diameter, rod thread and its length, end cover square, mounting hole pattern, thread and depth, base length, rod end from the front face, pilot diameter and length, port thread and position | MM, KK, A, E, TG, RT, BG, L8, WH, B, VA, EE, PL |
| `ISO_6432` | rod diameter, rod thread and its length, nose thread, nut's width across flats and height, rear pin diameter, rear pin to the rod end's shoulder, rod end from the head's face, rear eye width, rear pin to the cap's face, port thread | MM, KK, AM, BE, KV, KW, CD, XC, WF, EW, L, EE |
| `ISO_21287` | rod thread and its length, body square, mounting hole pattern, thread and depth, body length, rod end from the front face, port thread and position | KK, A, E, TG, RT, BG, ZA, WH, EE, PL |
| `ISO_15552_Mountings` | foot: axis height, thickness, hole spacing, hole offset and diameter; flange: width, hole spacings, hole diameter, thickness; rear clevis: pin, gap, pin from the cover's face, width over the lugs; rod clevis (ISO 8140): pin, gap, pin from the face on the shoulder, width, slot depth; rod eye (ISO 8139): bore, width, eye from the face on the shoulder | AH, AT, TR, AU, AB; UF, TF, R, FB, MF; CD, CB, FL, UB; CK, CM, CE, CL, LE; CN, EN, CH |

Where the standards give a range, a largest or a least value, the tables
hold one value within it: E (an end cover's or a body's square) a value
commonly made, at most the standard's largest; BG (the mounting threads'
depth), PL (a port's centre from its end face), ISO 6432's L (the rear
pin's centre to the cap's face) and ISO 8140's LE (the fork's slot from
the pin's centre) the standard's least; ISO 6432's KW (the nose nut's
height) the standard's largest.

## What was checked, and against what (mitcad#5108)

Every value of the four tables was checked against the dimension tables
of the standards as their publicly available preview pages print them
(the basic dimensions of ISO 15552:2018 and of ISO 21287:2004; the
tables of ISO 6432's first edition of 1985, whose values current
catalogues of ISO 6432 cylinders print unchanged; the tables of ISO 8140
and ISO 8139), and the mounting dimensions of ISO 15552, which no
preview prints, against the accessory tables of several makers'
catalogues of ISO 15552 cylinders, where the makers agree:

- ISO 15552: all values as the standard's Table 2. Changed: the
  mounting threads' depth (BG, 16 mm at bores 32 and 40, was 12 mm, less
  than the standard's least; 17 mm at 80 and 100 and 20 mm at 125, were
  20 and 24 mm), the pilot's length (VA,
  6 mm at bore 125, was 4 mm for all), the ports at PL from the end faces
  (were in the middle of the covers).
- ISO 6432: all values as the standard's tables. Changed: the nose nut's
  height (KW, 7, 8 and 11 mm, were 6, 8 and 10 mm), the rear pin's
  centre to the cap's face a value of the table (L, the same 6, 9 and
  12 mm as before), the letters of the rod thread's length (AM), the nose
  thread (BE) and the rod end's shoulder (WF, measured from the head's
  face where the nose starts).
- ISO 21287: all values as the standard's Table 2. Changed: the body's
  square at bores 63, 80 and 100 (78, 95 and 114 mm, were 81, 101 and
  119 mm, over the standard's largest E of 80, 96 and 116 mm), the
  mounting threads' depth (BG, 15 to 17 mm, were 8 to 15 mm), the ports
  at PL from the end faces with end walls long enough for them.
- Mountings: the foot's holes (AB, 9 mm at bores 40 to 63, were 10 mm),
  the flange's hole spacing across its height (R, 32 to 90 mm; the
  flange used the cylinder's TG), the rod clevis's slot depth (LE, 20 to
  54 mm from the pin's centre, was 1.2 pin diameters), the letters of the
  rear clevis's pin (FL), the rod clevis's pin (CE) and the rod eye's
  centre (CH). The flange's width (UF) differs between makers; the table
  holds a common value.

## MitCad's own choices

Beyond the interface dimensions the geometry is MitCad's own simplified
design: the profile tube as a square 2 mm smaller than the end covers;
the end covers' lengths (`Cover_L`), the compact body's end walls
(`Wall_L`) and rod diameter (`Rod_D`, which ISO 21287 does not fix; a
common value larger than the thread), the round cylinder's nose thread
length (`Nose_L`, which ISO 6432 does not give; shorter than WF), tube,
head and cap (`Tube_D`, `Head_D`, `Head_L`, within the standard's
largest diameters); the pilot on the front cover only; the piston as one
cylinder 0.4 mm smaller than the bore, its length leaving the stroke and
1 mm (0.5 mm at each end); a 0.4 mm clearance round the rod; the mounting
threads as their core holes (`Mount_Drill`) and the ports as theirs, on
the +x side; the rear clevis eye of the round cylinder 2 pin diameters
wide; the mountings' clearance holes for the cylinder's screws, plates
and lugs; the threaded holes of the rod clevis and the rod eye 0.2 mm
over the thread's nominal diameter and deeper than the standards' least
thread depth (the rod's thread is a plain cylinder of that diameter); the
rod clevis and the rod eye on the rod's shoulder (no lock nut); and the
rod eye's outside diameter (2.2 times its bore) and shank (1.6 times the
thread). No cushioning screws, wrench flats, sensor slots or tie rods are
modelled, and ISO 21287's variant with a female rod thread is not made.

## The motion

Each cylinder's root holds the components Barrel (grounded) and Rod and
the slider `Rod stroke` between them along z, from 0 (retracted, its rest
value) to the option Stroke: as the value grows, the rod moves out of the
front cover along +z. Its frames: `front` (and `rear` where the standard
has a mounting pattern there) on the covers' faces, z out of each face;
`rod` at the rod end's shoulder on the Rod, z towards the tip; and on an
ISO 6432 cylinder `clevis` at the rear pin, z along the pin. The
mountings' frames meet them face to face; their turning frames (`pin`,
`eye`) are at the pin's centre, z along the pin. A frame on a sketch point
has the component's axes, so `generate.py` turns each turning frame with
a frame override to its sketch plane's normal (the pin hole's axis).
`cli.pneumatic_cylinders_library` checks the frames' places and
directions (the cylinders' and the rod clevis's) and the rod's place
before and after it is driven.

## The scripts

The JSON scripts of this folder are written by `generate.py` (`python3
tools/libraries/pneumatic-cylinders/generate.py
tools/libraries/pneumatic-cylinders`); edit the generator, not the
scripts.
