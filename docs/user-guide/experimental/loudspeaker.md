This is a chapter of the [MitCad user guide](../../user-guide.md#contents).

## Loudspeaker: how a box with drivers sounds

This part of MitCad is not finished. It is there only when MitCad is started with
`--experimental`, and it can still change. The title of the window then says
*Experimental*. Started without the option, MitCad keeps a design's loudspeaker studies
and driver data as they are; the browser lists such a study as one that cannot be opened
here.

A **loudspeaker** study tells how a box you have modeled plays with its
drivers: how deep the bass goes, how the air and the panels inside
swing, how the sound spreads around the box, and what the crossover makes of the
drivers together. MitCad measures the air from your bodies. The magnets,
the braces and the ports take their part of it away by themselves, so there
is no volume to type.

The words used here:

- A **driver** is one loudspeaker unit: a woofer for the bass, a tweeter for the
  highest tones. Its data sheet gives values such as **Fs** (the frequency it
  swings at by itself), **Vas** (how soft it is, as a volume of air) and **Qts**
  (how well it is braked).
- A **port** is a tube or a slot out of the box. The air in it swings on the
  air of the box like a weight on a spring and carries the deepest bass. The
  frequency at which it does so is the box's **tuning**.
- A **passive radiator** is a cone without a motor. It does what a port does.
- The **crossover** shares the tones among the drivers by filters. A **driver
  group** is one part of it: the drivers that hang on the same filters.
- The **level** is in decibels (dB). 3 dB more is just heard, 10 dB more
  sounds twice as loud. Above about 85 dB hearing suffers in long listening.

### An example from an empty design

1. **The parameter.** In **Parameters** add `PortLength` with the value 100 mm.
2. **The box.** Draw a box of 236 × 336 × 236 mm and hollow it with
   **Shell** to walls of 18 mm: 200 × 300 × 200 mm of air, 12 L. On the front
   cut a hole of 120 mm for the woofer, one of 74 mm for the tweeter and one of
   50 mm for the port.
3. **The port.** Extrude a ring of 50 mm inside and 56 mm outside from the front
   inward by `PortLength` and join it to the box.
4. **The material.** Give the box a material, such as raw MDF. The study
   takes the walls' weight, stiffness and damping from it.
5. **The drivers.** Make a component for each driver and draw it simply: a flange
   on the front, a body behind it that ends in the box, and a face for
   the cone. What it takes from the air counts. A driver downloaded as a
   STEP file does as well.
6. **Driver Data.** Right-click the woofer's component in the browser and choose
   **Properties › Driver Data…**. Type what the data sheet gives. These typical values do to try:
   Re 5.8 Ω, Fs 52 Hz, Qms 4, Qes 0.4, Vas 10.1 L, Sd 85 cm², Xmax 4 mm, rated
   impedance 8 Ω. MitCad works out the rest and shows it in the empty
   fields. Under **Cone's Faces** pick the faces in front that move. For the
   tweeter: Re 5.6 Ω, Fs 900 Hz, Qms 2.5, Qes 1.2, Vas 0.0062 L, Sd 7 cm²,
   Xmax 0.4 mm, 8 Ω, and turn on **Closed at the Back**.
7. **The study.** In the Simulate workspace open the **Loudspeaker** tab and choose
   **New Study**. All visible bodies belong to it. A body you draw later, such as a
   brace or a tweeter, does not: add it with **Edit Study**.
8. **Box.** Add a port, pick the round edge of its opening on the front
   and choose `PortLength` as its **Length Parameter**. The panel says what it
   has found: one chamber of a little less than 12 L.
9. **Loudspeaker Results** shows **Box Response** at once; it needs no solve.
   Type 50 under **Tune To** and choose **Tune**: MitCad works out the
   port's length, about 160 mm, and puts it into the parameter. One undo takes
   it back.
10. **Loudspeaker Settings.** Choose the way that is up in your design.
    For a first look leave **To (Hz)** at 5000. **Check** says about how long
    the solve will take.
11. **Driver groups.** Open **Crossover** and choose OK: it starts with a group
    for each driver. Solve then works out the sound of each group by itself.
12. **Solve.** You can go on working meanwhile. **Cancel Solve** keeps
    what is solved, and the next Solve goes on from there.
13. **Crossover.** Give the woofer a Low-Pass and the tweeter a High-Pass,
    both Linkwitz–Riley of order 2 at 2500 Hz, and turn the tweeter's polarity
    with **Inverted Polarity**. The chart follows as you type: filters need no
    new solve. Drivers moved to other groups do.
14. **Fit to Target** changes the filters' values until the level is as even
    as it can be, and rounds them to values that are sold. **Put Parts in Bill of
    Materials** in Crossover lists the parts.

### Driver Data

Open it from the study's tab, from **Drivers**, or from the menu of any
component. The data belong to the component: each copy of it and each design that
links it has them.

- **Load File…** reads a `.wdr` file with values, a `.frd` file with a
  measured level or a `.zma` file with a measured impedance. MitCad shows the
  values beside your own, and takes nothing until you choose **Take It**. A
  sensitivity in a file is taken as given for 2.83 V, also where the file means
  1 W: check it on the data sheet.
- **Contradictions** are told, not repaired. Data sheets often
  have one value that does not fit the others.
- **Used Above**: a cone is not stiff at high frequencies; it breaks up
  into parts that swing for themselves. MitCad counts it as rigid up
  to the frequency at which its circumference is two wavelengths, about 1300 Hz
  for a cone of 170 mm. Load a measured curve and type a frequency here: from there
  on the curve takes the calculated level's place.
- **Closed at the Back** is for a dome tweeter or a midrange driver with its
  own chamber. The air of the box does not reach it, so it may also stand on top of
  the box.

### The box

A loudspeaker needs a box without leaks. If yours has one, **Box** and the
results say how wide the gap is, and the view shows where. A slit of
up to 1 mm around a driver's frame counts as closed, and the results tell you to seal
it with a gasket.

- **Ports**: pick the edges around the outer opening. MitCad follows the port
  straight in. For a port that bends pick its **Inner End** too, or type its
  length. Two equal ports tune the box together: give both the same **Length
  Parameter**, and **Tune To** sets it for both.
- **Damping Material**: draw the wool, foam or felt as a body and pick it. It
  makes the box seem somewhat larger and quiets the standing waves.
- **Losses**: small leaks, the friction in the port and what the walls take up. The
  values are usual starting values for a well-built box, not yours. When your box is
  built, compare its measured impedance with the calculated one and change them.
- **Usual boxes for the driver**: the volumes that suit it, beside your own.

The type of the box follows from what is found: closed, vented, with a passive
radiator, or band-pass, where a driver plays between two chambers.

### The results

**Box Response** (at once) shows the level in the bass, the impedance, how far
the cones move, the speed of the air in the ports, the loudest level the drivers stand,
and the delay. Watch the cone's movement below the tuning: a port
does not hold it there. Air faster than 17 m/s in a port is heard.
**Box Response in a Large Wall** in the settings is how data sheets give the level.
A box in the open has up to 6 dB less bass, which Radiation shows.

**Air and Walls** (solved) shows the standing waves in the box and how the panels
swing. Each standing wave says how strongly the cone and the port meet it, from 0
to 100 %. One that the port meets strongly is heard through the port: move the
port to where the wave is still, or put damping material in the box. The true
**tuning** of each port is listed above them, that of a port between two chambers too.

A panel's own frequency is not a fault by itself. It matters when the panel sounds nearly as loud as the drivers: the results tell which panel moves
the most, where, and how loud it is beside the drivers. A brace between two large
panels raises their frequency and quiets them. In the view choose
**Sound in a Section** or **Walls' Movement**, a frequency, and **Animate**. The
movement is drawn much larger than it is.

**Radiation** (solved) shows the level in front, to the sides and up and down, what
the box's edges do to it, and how much the walls add. A loudspeaker
whose level falls evenly to the sides sounds alike in more places of a room. The chart can be
a map over frequency and angle. Up to 20 kHz a large box takes hours. **Check** tells it
before; a graphics card shortens it if MitCad may use yours. **Method** is
best left on **By the Free Memory**: small boxes are solved **Direct**, which is
exact and needs memory, and large ones **Iterative**, which needs little memory.

**Crossover** shows each driver group, their sum and the impedance the amplifier sees.

**Save Response** in the Results group writes the curves as `.frd` and `.zma` files,
with which other programs go on. Every level in them is at the **Distance** of the
settings and through the crossover's filters; the files' first line says so. Add
angles to write them to the sides too. Each
driver group's file has its name; two names that would give the same file get a
number. Before it replaces files that are there already, MitCad asks.

You can keep results, compare them, and let MitCad try a range of a
parameter as in the other flow studies
([Change the design from a flow study, and compare results](../simulation.md#change-the-design-from-a-flow-study-and-compare-results)).
A range works out Box Response only. **Save Report** writes the drivers' data, the
materials, the settings, the levels and the impedance at every octave, the crossover's
filters and parts, how far the sum is from the target, and the pictures you added.
Solve first: the report says so when Air and Walls or Radiation is not solved for
the design as it is now.

### The crossover

A filter's row has its kind, its frequency and its order: the higher the order, the
steeper it is and the more parts it takes.

- **Low-Pass, High-Pass, Band-Pass, Notch** and **Level Reduction** are made of
  coils, capacitors and resistors between the amplifier and the driver. The
  panel shows their values. **Coil Wire** gives the coils' own resistance.
- **Impedance Correction** and **Resonance Correction** make the driver easier for the
  filter before it. The coil's own resistance is part of the Resonance Correction:
  the resistor is that much smaller. A very thin **Coil Wire** has too much of it,
  and MitCad says so.
- The **Active** ones are settings of a processor or an active amplifier, not parts.
- **Inverted Polarity** swaps the driver's two wires. If two drivers cancel each
  other at the crossover's frequency, a dip shows there: try it on one of them.
- **Held** keeps a filter as it is in Fit to Target.

Choose **Drawn By** Radiation when it is solved: only then do the edges of the box and
the places of the drivers on it count. A fit by Radiation needs a target within the
range that is solved: at first the target goes to 15000 Hz and the radiation to
5000 Hz, so lower the one or raise the other.

To compare the finished loudspeaker with the calculation, measure its level and
impedance and lay them beside the files of **Save Response** in the program you
measure with. A curve loaded in Driver Data is taken as the driver's alone.

### What the results do not know

- **The walls' vibration has not been compared with measurements.** Take
  the panels' frequencies and levels as a guide to which panel to brace, not as numbers
  to promise.
- Wood counts alike in every direction, and glued joints as solid.
- The walls carry the mass of each driver as you have drawn it, with its
  materials. A driver drawn as a light shell lets its panel swing too fast; give its
  bodies a material that brings them to the weight on the data sheet.
- With several driver groups a panel's speed is the sum of what each group gives
  it. The panel moves at most that much, often less.
- The box's losses are starting values, as said above.
- A cone is rigid in the calculation. Above the frequency told, use a measured
  curve.
- Left out: the room, distortion, a voice coil that gets warm, the noise of the air
  in a port, horns, and grilles.

### Parameters, kept results and ranges

A loudspeaker study lists parameters of your design, keeps results and tries a range as
the flow studies do. A change of a parameter works out **Box Response** again at once. Air
and Walls and Radiation wait for **Solve**.

### On the command line

`mitcad-cli --experimental simulate <design> <study>` solves the study without the window.
`--stop-after <seconds>` ends the solve after that time with what is solved so far; the
same command with the same `--cache` goes on from there. `--range` works out Box Response
for several values of a parameter the study lists. `--experimental` is always the first word
after `mitcad-cli`.
