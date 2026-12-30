<!-- SPDX-License-Identifier: MIT -->
# Sources of the typical loudspeaker drivers

The woofers, the dome tweeter and the passive radiators of this folder are
MitCad's own designs, licensed MIT as the rest of the library. **They are no
maker's drivers.** Nothing of a maker is in them: no name, no drawing, no
picture and no value of a data sheet. They are there to begin a loudspeaker
with, to learn the loudspeaker study by, and to compare boxes. For a box that is
built, put the values of the driver that is bought into Driver Data.

## The values

For each driver MitCad chose, as round numbers that are usual for its size: the
voice coil's resistance and inductance, the resonance frequency, the mechanical
and the electrical Q, the cone's area, the moving mass, the largest excursion, and
the rated impedance and power. The other values follow from these, so that all of
them agree. `generate.py` (`driver_values`) works them out by their definitions
(R. H. Small, "Direct-Radiator Loudspeaker System Analysis", J. Audio Eng. Soc. 20,
1972) and rounds them to three digits:

| Value | From |
|---|---|
| Compliance Cms | 1 / ((2π Fs)² Mms) |
| Equivalent volume Vas | ρ c² Sd² Cms, in air of 20 °C |
| Mechanical resistance Rms | 2π Fs Mms / Qms |
| Force factor Bl | √(2π Fs Mms Re / Qes) |
| Total Q Qts | Qms Qes / (Qms + Qes) |
| Sensitivity | the level at 1 m for 2.83 V in a large wall, over the resonance: ρ Bl Sd · 2.83 / (2π Re Mms) |

The rated power is a cautious round number for a coil of the diameter given. The
tweeter's is that of the coil alone: behind a crossover it stands more.

## The dimensions

The frame, the cut-out, the circle of the screw holes, the depth and the magnet are
round numbers too, of a size with the drivers of their class. The cut-out is 2 mm
wider than the basket. The area of the cone is that of the circle through the middle
of the surround, as it is measured on a real driver. The basket has four openings,
so that the air behind the cone is the air of the box. The tweeter is closed at its
back. The sheet of the cone and of the basket is drawn 1.5 and 2 mm thick.
