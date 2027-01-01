This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Appearances and rendering

An appearance gives a body or a face its color and its surface values.
The shaded view shows the base color of an appearance, and the image of
its texture where it has one. A clear appearance, such as glass or clear
plastic, is see-through there: refer to
[Clear appearances in the shaded view](#clear-appearances-in-the-shaded-view). The
rendered view uses all of its values and the texture with all its maps.
This chapter describes the appearance library, the texture sources, the
rendered view, its lights, Render Image and the render device.

### Appearances

The **Appearance** tool is at the end of Solid › Modify; **Edit
Appearances** is in the Materials group of the Manage tab. Assigning
is the tool's; the **Appearances**
window that Edit Appearances opens manages the library and assigns
nothing.

**Appearance** (also **Appearance › More…** in the context menu of a
body or a face) opens a panel: click the picker button, whose swatch and name show
the appearance chosen, and choose in the picker that opens: type part of
a name in its search, then click an appearance or press Enter. It lists
**Default** (no appearance of its own: its material's), then under
*Recent* the last five appearances you gave with the tool, the latest
first (MitCad remembers them for you, also after a restart), then the
appearances of the class of the body's material (for a PLA, the FDM
Plastic ones, then the General Plastic ones), then the rest of the
design's own appearances under *This design*, then the rest of the
library under the headings of their classes, in the order *Metal*,
*General Plastic*, *FDM Plastic*, *Resin*, *Wood*, *Other*. Pick the **Bodies** and the **Faces** in
the view or the Browser; what you selected before goes into them. **OK**
gives them the appearance in one Undo step. A face's appearance
overrides its body's; **Default** for a face takes its own away. STEP,
IGES and OBJ exports write each body in the color the view shows it in:
its appearance's color, else the color its import gave it, else the
light gray of a body without an appearance, so that other programs show
the bodies in these colors rather than in a default of their own. Faces
keep their own color in STEP, IGES and 3MF exports: a 3MF file gives
the color to the face's triangles, so a slicer that reads the colors of
triangles shows lettering in gold on a white body as the view does. With
several bodies selected in the Browser (Ctrl+click), **Appearance** of
one of them is for all of them; on a body that is not selected, it is
for that body only. **fx** beside the picker button makes the appearance
follow a parameter ([Values that follow
parameters](browser-timeline-and-parameters.md#values-that-follow-parameters)).

**Appearance** in the context menu of a body or a face (in the Browser or
in the view) gives an appearance without the panel, in one click. The
submenu lists the appearances the design uses, each with its swatch, and
checks the one the bodies or faces show (only when they all show the
same one); below a line come the last five appearances you gave, which
the design does not use yet; below another line the library by class,
each a submenu: **Metal**, **General Plastic**, **FDM Plastic**,
**Resin**, **Wood**, **Other**, as the picker heads them. Pick one, for
example **Appearance › Metal › Brass - Polished**: the selected bodies get
it, and a selected face gets it as its own (its body keeps its
appearance), all in one Undo step. **More…** opens the Appearance tool
with them picked. While one of them follows a parameter, **Appearance**
is marked *fx*.

A face's own appearance shows over its body's, so giving the body
another one does not change such faces. When a body has faces with
appearances of their own, **Appearance › Clear Face Appearances** (above
**More…**) takes them all away in one click: the faces show the body's
appearance again, or its material's when the body has none of its own.
On selected faces it takes only those faces' own appearances away. It
is one Undo step; the entry is not shown when there is nothing to clear.

**Faces** also takes a feature: with Faces active, click a feature on the
Timeline, for example an Emboss. Faces shows it by its name, and the view
highlights the faces its hover on the Timeline shows: the faces it makes
or changes, on every body it changes, not the edges a Fillet or a Chamfer
was given and not whole bodies. **OK** gives those faces the appearance
in one Undo step, and they keep following the feature: when you edit it
(add a profile to the Emboss, take one away, or move a Move Face to
another face), the faces it makes now show the appearance and the faces
it no longer makes show their body's again, without picking them again.
A face's own appearance still shows over the feature's; where two
features with appearances make the same face, the later one in the
Timeline shows. While the feature is suppressed, failed or after the
Timeline marker, it paints no face; once it is back, its faces show the
appearance again. **Default** with the feature in Faces takes its
appearance away; deleting the feature takes it away too. The view, the
rendered view and the exports show the same faces in the appearance. An
appearance that follows an option (**fx**) goes to bodies and single
faces only.

With an appearance whose texture runs along the wood grain (the woods,
plywoods and panels of the library) and Bodies picked, the panel shows
**Grain** below Bodies and Faces: *Along the Longer Side* (each face's
grain along its longest side) or *Along an Edge or Axis*, which shows
**Grain Direction**: pick a straight edge, an axis (an origin axis too)
or a sketch line, also of another component, and **OK** turns the
bodies' grain along it in the same Undo step. The faces along that
direction show the grain along it, the faces across it show end grain.
The direction is taken when you press OK: changing or deleting the edge
later does not turn the grain. When you turn the body itself, with
Move/Copy, Align or Reorient Design, the grain turns with it and stays
along the same edge. When a picked body already has a grain
of its own, Grain opens on *As Set*, which leaves it as it is; *Along
the Longer Side* takes it away. A Build panel's grain is set in its own
panel (its Grain row, which also drives the cut list and Nest Parts):
the tool leaves panels out and says so under Grain. The Browser's
tooltip of a body with a grain of its own says *Grain along a chosen
direction*. A design that you insert linked or as a copy brings the grain
of its bodies with it.

The milled metals follow **Grain** in the same way. For the turned and
engine turned ones it sets the axis their marks run round: *Along the
Body's Z Axis*, or *Along an Edge or Axis* with the axis of the shaft as
**Grain Direction**.

**Edit Appearances…**, the last entry of the picker below a line, opens
the Appearances window on the appearance the picker button shows while
the panel stays open: make a new appearance there or change one, close
the window, and the picker offers it, with the bodies and faces you
picked still picked. Reach it with the mouse, or with the keyboard as the
other entries (Down, or type *Edit*, then Enter).

The Appearances window lists the design's own appearances first, under
*This design*, then the library grouped by class under the headings
*Metal*, *General Plastic*, *FDM Plastic*, *Resin*, *Wood* and *Other*,
each with the number of its appearances. Click a heading (or press Space on
it) to collapse or expand its group; MitCad remembers which groups you
collapsed. Typing in the search narrows every group and hides the groups
with no match.

The library's *FDM Plastic* group holds the basic colors of generic
filaments, with the look of a printed thermoplastic (not metallic, the
slightly rough surface of a print, a little gloss, no clear coat):

| Appearance | Color (sRGB) |
|---|---|
| Filament - White | `#F4F4F1` |
| Filament - Black | `#1F2022` |
| Filament - Gray | `#8C8F92` |
| Filament - Silver | `#B4B7BA` |
| Filament - Red | `#C8102E` |
| Filament - Orange | `#F47B20` |
| Filament - Yellow | `#F5D130` |
| Filament - Green | `#2E9B48` |
| Filament - Blue | `#1F58B5` |
| Filament - Light Blue | `#6CB2E2` |
| Filament - Purple | `#6B3FA0` |
| Filament - Pink | `#F28CB6` |
| Filament - Brown | `#7A4A2A` |
| Filament - Beige (natural) | `#E5D4AE` |
| Filament - Translucent (natural, lets light through) | `#EEF0EC` |

The library shows a preview of each appearance. An appearance has these
values:

- Base color
- Metalness
- Roughness
- Specular
- Transmission
- Index of refraction
- Coat
- Emission
- Opacity

and a **Class**: what it is a look of (Metal, General Plastic, FDM
Plastic, Resin, Wood or Other). The pickers offer the appearances of a
material's class first. The library's appearances have theirs (the
metals Metal, the plastics General Plastic, the filament colors FDM
Plastic, the resins Resin, the woods, plywoods and panels Wood); an
appearance you make is Other until you choose its class, and a
filament's color is FDM Plastic. A design whose appearances have a class
does not open in MitCad versions from before the classes.

The woods, plywoods and panels of the library (Wood - Beech to Wood -
Teak, Chipboard, MDF, OSB, Plywood - Birch to Plywood - Spruce) have
textures: the grain of the wood, the strands of OSB, the speckle of
chipboard and the fine, almost plain face of MDF, with a normal map
and a roughness map, at their real size (a plywood face repeats every
meter). The grain runs along the longest side of each face, so it
follows the length of each panel of a cabinet however the panel lies.
A Build panel whose Grain you turned shows the grain that way instead
(see [Wood joints](build-tab.md#wood-joints), *Grain and edge banding of a panel*),
and so does any body whose grain you set along an edge or an axis with
the Appearance tool's **Grain** (see [Appearances](#appearances)).
Each body shows its own part of the texture, so two boards of the same
wood side by side do not look like one board; a body keeps its part
when you move it or open the design again.
The shaded view, the rendered view, Render Image and the previews of
the library show them. A design that uses one of these appearances
shows the textures when you open it; the file does not change, and its
color stays the appearance's color in exports and drawings. A copy you
made of one before keeps its plain look. The images are MitCad's own,
made for it, under MitCad's license.

Steel, aluminum, brass and copper each come in the standard finishes, for
example Brass - Turned:

| Finish | What it looks like |
|---|---|
| Polished | Smooth and bright |
| Bead Blasted | Matte, with fine dents, the same in every direction |
| Milled | Straight cutter marks along the grain: each face's longest side, or the **Grain Direction** you set |
| Turned | The marks of a lathe: round the side of a shaft, in circles on its ends |
| Engine Turned | Rows of overlapping polished spots, laid round the axis as the turned marks are |

Turned and Engine Turned run round the body's Z axis. When the part was
turned about another axis, pick that axis with the Appearance tool's
**Grain Direction** (see [Appearances](#appearances)). The axis gives only
the direction: each round face takes its own middle, so a pin that stands
beside the origin has its marks round itself. A flat side gets straight
marks across the axis. The images are MitCad's own, as the woods' are, and
a finish keeps its metal's color in exports and drawings. Steel -
Satin, Aluminum - Anodized and Copper are as they were. The built-in
materials of these metals offer the finishes: see [Materials](#materials).
A copy of a turned finish, as any texture with the projection *Around an
axis*, does not open in MitCad versions from before the finishes.

The library's appearances also have real textures on the internet:
photographed and scanned textures of high resolution for every wood,
plywood and panel, the metals (not the finishes above that have MitCad's
own images), Plastic - Black and Rubber, under the CC0 license. When you set such an appearance on a body, a face or a
component, MitCad fetches its texture and adds it to the design. Thus
Wood - Walnut shows the grain of walnut, and Steel - Satin its brushed
surface. The first time, MitCad asks you. See
[The library's textures](#the-librarys-textures).

An appearance with a texture also has a **Tint** color, beside Base
color: it multiplies the colors of the texture's image, so one grain
gives other woods. Copy Wood - Cherry with **New** and set its Tint to a
dark brown for a walnut, or to a gray for a darker stain. White (the
default) shows the image as it is. The Base color does not tint the
image: it is the color where the image is not drawn. With a tint, that
color is the base color tinted, in the shaded view without textures, in
exports and in drawings. The shaded view, the rendered view, Render
Image, the previews, and the web, glTF and USDZ exports show the tint.
A glTF file whose material multiplies its image by a color comes in with
that color as the tint. A design with a tint does not open in MitCad
versions from before the tint.

The **Texture** part of an appearance of the design, the column at the
right of the window, has one row for
each image of the set: **Base color**, **Normal**, **Roughness**,
**Metalness**, **Ambient occlusion** and **Displacement**. Each row
shows the name of its image. **Choose…** picks an image for that row
(or type its path), and **Remove** takes the image of that row away;
the other rows keep their images. Every appearance can have them, also
a metal: give a copy of Steel - Satin a brushed image, or a copy of
Wood - Walnut a veneer, its ambient occlusion and its displacement. All
the images share one **Size**, **Rotation** and **Projection**, so they
stay aligned. **Embed the image in the design** embeds all of them. A
set can have no base color image: then the rendered view draws the
other images over the base color. When you remove the last image, the
appearance has no texture.

**Ambient occlusion** is a gray image that darkens the base color in
creases and gaps. **Displacement** is a gray height image: white stands
**Displacement amount** (0.5 mm unless you change it) above black. The
rendered view and Render Image show it as relief of the surface: the
light and the shadows follow the heights, the shape of the body stays
as it is. The shaded view, the drawings and the exports do not show the
displacement; a 3D print gets it as real relief with
[Print Appearance](outputs.md#print-appearance-textures-as-relief-in-the-print).
A design with a displacement image, or with a texture
without a base color image, does not open in MitCad versions from
before them.

The library has these buttons:

- **New** copies the selected appearance into the design. Then you can
  change the values of the copy.
- **Delete** removes an appearance of the design; its bodies get the
  default look.

A face can have an appearance of its own. The face appearance overrides
the appearance of the body. It follows the face as other face
references do. The shaded view shows the base color of bodies and
faces, the image of a texture, and how clear they are. The rendered view
uses every value of the appearance and the texture with all its maps.

**View › Component Colors** gives each component one color of its own
in the shaded and wireframe views: the color of its band in the timeline
and of its section caps (the root component's bodies take the root's cap
color). The color is stable, and all
occurrences of the component share it. It is the color chosen for the
component in the Browser, else its automatic one, from the palette
chosen in Preferences (see Component color palettes under
[Browser](browser-timeline-and-parameters.md#browser)). It temporarily replaces the
colors of the bodies and faces. Component Colors is a user preference.
It does not change the appearances, the exports or the design. If you
enable it in the rendered view, MitCad leaves the rendered view. If you
enter the rendered view, MitCad sets Component Colors to off.

**View › Component Colors** is a submenu. Its first entry, Component
Colors, turns the colors on and off. The four entries after it choose
which bodies share a color:

- **For Each Component** (the default): all occurrences of a component
  have the component's color, as described above.
- **For Each Occurrence**: each occurrence has a color of its own, so
  two placements of one component have different colors.
- **For Each Top-Level Component**: each body has the color of the
  component that is placed in the root component and holds the body. All
  placements of that subassembly have the same color.
- **For Each Top-Level Occurrence**: each body has a color for the
  occurrence in the root component that holds it, so each placement of a
  subassembly has its own color.

The groupings use the palette chosen in Preferences and take the
occurrences in the order of the Browser; the palette has 8 colors, which
repeat. A color chosen for a component in the Browser applies to For
Each Component and For Each Top-Level Component. The root component's
own bodies keep the root's color in all groupings. If you choose a
grouping while Component Colors is off, MitCad turns it on. MitCad keeps
the grouping as a user preference, also after a restart; it is not
stored in the design.

#### Clear appearances in the shaded view

A body or a face with a **Transmission** above 0 or an **Opacity** below 1
is see-through in the shaded styles, so that you see the parts behind it.
You set nothing for this: a body of the material Glass or Polycarbonate
shows it at once, because its material gives it a clear appearance. Clear
glass stays faintly visible. In the Shaded style, which draws no edges, a
clear body shows its edges.

A click on a clear body selects its face, as on any other body. To click
through a body to the parts behind it, use **Transparent** in its context
menu: refer to [View and navigation](the-window.md#view-and-navigation). A body that
is clear and Transparent shows the more see-through of the two.

The wireframe styles and Component Colors do not show how clear an
appearance is. Drawings and exports do not change.

### Materials

A material tells what a body is made of: its density, which gives the
mass, its appearance, and its print settings for 3D printing (the
filament type, the temperatures, the cooling, and so on). MitCad has
built-in materials: Steel, Stainless Steel, Cast Iron, Aluminum, Copper,
Brass, Titanium, ABS Plastic, PLA Plastic, Nylon, Polycarbonate, Glass,
Water, Resin - Standard and Carbon Fiber (a laminate), and in the class
*Wood* common woods and panels: Wood - Balsa and Wood - Spruce with typical
densities, and Wood - Pine, Wood - Oak, Wood - Birch, Plywood - birch and
MDF - raw with the values and looks of the bundled material dataset
(below).

The built-in metals that look like steel, aluminum, brass or copper, and
the materials of the dataset that do, offer the standard finishes of that
metal as their appearances: Polished, Bead Blasted, Milled, Turned and
Engine Turned. The first one is the appearance the material always had, so
Brass is Brass - Polished until you choose another, for example in the
context menu: **Material › Metals › Brass › Brass - Turned**.

A material is either built-in or your own. The materials that the
design's bodies use are in bold, with a dot, and the editor says "Used
in this design". You cannot change
the built-in materials: the editor says *Built-in*, with a lock and a
**Duplicate** button beside it. Duplicate one and change the copy.

**Material** (Solid › Modify, also in the Make tabs' Materials group) gives bodies a
material. Its panel has a picker button with the material's swatch and
name: click it and choose in the picker, which lists **Default** (no
material of its own), the design's materials and those of the libraries
(built-in, My library, the project's), with a search. The search also
finds the materials of the [Material Dataset](#materials), under a heading
of their own: type *S355J2*, *1.4301* or *6082*, for example. A material of a
library or of the dataset is copied into the design when you press OK. **Appearance** is
the material's default appearance; when the material offers several,
choose one of them there, as in **Material › PLA Basic › Black** of the
context menu. Pick the **Bodies** in the view or the Browser, or
components for their default material; what you selected before goes
into them, and the line under them says what they are made of now: a
single one by its name, for example *Body1 in Bracket: PLA Basic*, and
several counted, for example *3 bodies: PLA Basic, 1 body: PETG*, with
their names in the line's tooltip. **OK** sets the material in
one Undo step. When a picked body has an appearance you set yourself
that the material does not offer, **Keep Appearances Set by Hand**
appears (and names the bodies): on, they keep it; off, they get the
material's appearance. One the material offers stays the body's. **fx** beside the
picker button makes the material follow a parameter ([Values that
follow parameters](browser-timeline-and-parameters.md#values-that-follow-parameters)).
**Material Library…** under the picker button opens the Materials
manager on My library while the panel stays open: make or change a
material there, close the manager, and the picker offers it, with the
bodies you picked still picked. **Edit Materials…**, the last entry of
the picker below a line, does the same on the material the picker button
shows: the Materials manager opens on it, and once you close the manager
the picker offers what you made or changed there.

**Edit Materials** (Manage › Materials) opens the **Materials** manager,
which manages the materials and assigns none. Its list groups the
materials by where they live: **This design**, **This project** (in a
project), **My library** and **Built-in**, each with its count (refer to
[Where print items live](#where-print-items-live)). In each group the
materials are listed by their class: *Metals*, *General Plastics*
(molded, cast, machined or sheet plastic), *FDM Plastics* (the
filaments), *Resins* (for resin printers), *Wood* (solid wood and
wood-based panels) and *Other*. Type in the
search above the list to find materials by name in all the groups. The
list is as
wide as the longest name needs; drag the divider to make it narrower,
and a long name then ends in "…" (point at it to see it in full).
Select a material to see it on the right. The **General** tab has its
**Name**, its **Class** (Metal, General Plastic, FDM Plastic, Resin,
Wood or Other: the group it is listed in; a material with print settings is an
FDM plastic, and its Class shows so and cannot change), **Density** (g/cm³) and **Appearances** (see
[A filament's color is its appearance](#a-filaments-color-is-its-appearance)).
An FDM plastic also has its print
settings in the tabs beside General (*Filament*, *Cooling*, …); a
metal, a general plastic, a resin, a wood or another material has none. Type in **Search settings** to find
a setting or a field of General, or turn on **Advanced** to see all of
the print settings. A setting that is
not set is an empty field that reads *Slicer default* in gray: type a
value in it. There is no filament color among them: the color is the
appearance's. **↺** clears a
value; in a design's copy of a library material it goes back to the
library's value instead, and what the copy changes is marked (refer to
"What a design changes from your library" in
[Print settings](#print-settings)). A value that does not fit says what
to use under its field, for example "Use a value of 0 or more". The
fields take what the slicers take for that setting, and the design's slicer decides where slicers
differ: Bambu Studio takes -1 ("automatic") in a few settings that
OrcaSlicer does not.

**Slicer presets.** On the *Filament* tab, **Slicer presets** has a row
for each slicer (Bambu Studio, OrcaSlicer, QIDI Studio, PrusaSlicer):
the name of that slicer's filament preset the material is based on, for
example "Generic PETG HF". Type the name, or open the list to choose one
of the filament presets of the slicer installed on your computer (Bambu
Studio, OrcaSlicer and QIDI Studio) or a name another material of the
design gives. In
the 3MF of Send to Slicer the filament then has that preset's name, and Bambu
Studio, OrcaSlicer and QIDI Studio start from that preset, with the
material's own values on top of it. Without a preset, the slicer gets
only the values that MitCad has, and fills in the rest with its
defaults. Bambu Studio,
OrcaSlicer and QIDI Studio share their names: a row that is empty shows
in gray the name that one of the others gives, which is then used.

Each value is saved when you press Enter or leave the field. There is no
OK button. Undo takes back the change, also in your library.

**New**, **Duplicate** and **Delete** are under the list. New asks the
class first and starts a metal at steel's density, a plastic at PLA's
and a resin at that of the built-in *Resin - Standard*; for a wood or
another material it asks for the density. A new wood looks like oak
until you choose its appearance. A design with a material of the class
FDM Plastic without print settings, or of the class Resin or Wood, does
not open in MitCad versions from before these classes. Duplicate makes
your own copy of a material, with its class, named after it (for
example "PLA Plastic (copy)", then "PLA Plastic (copy 2)"); New names
it "Material 1". New and Duplicate ask where to make the material: This
design (first when a design is open), This project or My library. It is
made there and selected; the Material tool gives it to bodies.

A material is edited where it lives: the line above its settings says
where, for example "Editing: My library — every design of yours can use
it". **Copy to ▾** beside the name copies it to another place (refer to
[Where print items live](#where-print-items-live)). **Delete** always
asks first, and says who uses the material and what they use then, for
example "Delete Shop PETG? Body1 and Body2 then use Default (Steel)."
For a material in your library, Delete removes it from there ("Delete
Shop PETG from My library? This design keeps using it."): the design
keeps its copy as its own.

**The material new designs start with** is Steel until you choose
another. Select a built-in material or one of My library and click
**Use for New Designs** beside its name (or in its row's context menu),
or choose it as **Default material** in Preferences › Design. Every new
design then starts with it as its default material: a new body is made of
it and shows its appearance until you give the body another. The list
marks it with ★ (*Used for new designs*). Designs you already have do not
change. If the material is deleted from My library, new designs start
with Steel again, and MitCad tells you so once.

When you changed a material of your library in another design, MitCad
asks once, when this design uses its copy or you edit the copy: "Shop PETG
was changed in another design. Use the changes or keep this design's
settings?" **Use the Changes** takes them into this design; **Keep
This Design's Settings** keeps them, and MitCad does not ask again
until the material changes again.

**Material** in the context menu of a body (in the Browser or in the
view) picks its material without a window. The submenu lists the
materials of the design, each with its color, and checks the one the
body is made of; below a line come the materials of your libraries (and
the built-in ones) that you assigned last, up to eight, which the design
does not have yet; below another line **My Library**, with all the
materials of My library by group, so that you reach each of them without
the Material tool, for example **Material › My Library › Metals › Shop
Brass** (not shown while My library has no materials); below another line
MitCad's own library by group
(**Metals**, **General Plastics**, **FDM Plastics**, **Resins**,
**Wood**, **Other**), each a submenu of the materials the design does
not have, so that you can pick a first material without opening the
Material tool, for example **Material › Metals › Cast Iron**. Pick one: the
body gets it, with its appearance, in one Undo step. A material with two
or more appearances opens a submenu of them: pick one, and the body gets
the material and that appearance in one Undo step. A material from a library is copied into the design as it
is assigned. With several bodies selected (in the Browser with
Ctrl+click, or in the view) the pick is for all of them, and the check
mark shows only when they are all made of the same material. If you set
the appearance of a body yourself and the new material does not offer
that appearance, MitCad asks first (when it offers it, the body keeps it
without a question):

- **Replace** gives the body the appearance of the material.
- **Keep** keeps the appearance that you set. The body gets only the
  material.
- **Cancel** changes nothing.

To open the Material or the Appearance tool with a key, give it one in
Tools › Keyboard Shortcuts: search for *Material* or *Appearance*.

**Material › More…** opens the Material tool with the body picked. When
you selected several bodies (in the Browser with Ctrl+click) and open
the menu on one of them, the tool is for all the selected bodies; on a
body that is not selected, the menu is for that body only. **Default**
in the picker removes the body's own material: the body then uses the
material of its component, as the entry says, for example **Default
(Steel)**.

**Material** in the context menu of a component (in the Browser or in the
view, on any tab, the Assembly tab too) is for the bodies of the
component. The submenu checks the material they are all made of; when
they differ, nothing is checked. Pick a material: every body that the
component owns gets it in one Undo step, the hidden ones too, and each
body once however many times the component is placed. The bodies of its
subcomponents keep theirs: open their own menu for them. When the bodies
are made of different materials, or a material binding (fx) drives one
of them, MitCad asks first and lists what they are made of now and what
the pick replaces:

- **Assign to All** gives every body the material (and replaces the
  bindings).
- **Choose Bodies…** opens the Material tool with every body picked and
  the material chosen: take out the bodies that should keep theirs and
  click OK.
- **Cancel** changes nothing.

The appearance question above (Replace, Keep) comes as for bodies, and
the Material tool's **Appearance** and **Keep Appearances Set by Hand**
work as they always do. **Material › More…** opens the Material tool with
the component's bodies picked.

**Material › Default Material…** sets the default material of the
component instead: the Material tool opens with the component picked;
choose a material, or **Default** to remove it. The default is what
bodies of the component that have no material of their own are made of,
new bodies too, and what a component with no bodies of its own passes on
to its subcomponents. A component that owns no bodies itself shows and
sets its default in Material directly, as before. The bodies of the
component that have no material of their own are made of it. A body in
a subcomponent uses the nearest component above it that has a default
material. Without any, a body has no material: the Properties window
says No material and gives it no mass, while the material picker's
**Default** entry names the built-in default it stands for (**Default
(Steel)**) and the Center of Mass marker counts it as steel. A copy of the
component made with Paste New keeps its default material and the
appearance set with it.

New bodies made from a body take its material and appearance: the copies
of a Rectangular, Circular or Path Pattern or a Mirror of bodies, the
copies Move/Copy makes with **Copy**, and the further pieces of a body
that Split Body, Combine or a cut makes. The same holds for a pattern or
a mirror of features: the new bodies that the copies of an extrude made
with **New Body** become take the material and appearance of the body
that extrude made. A copy of a wooden board is
wooden too, and it weighs as the board does. They follow the body they
were made from: change the board's material or appearance and its copies
change with it. Give a copy a material or an appearance of its own and
it keeps that one, also when you edit the pattern or open the design
again.

A copy that follows its source has no material of its own: the Material
tool starts on **Default**, and on copies the **Default** entry names the
material they take from their source, for example **Default (Wood -
Oak)**, with the line *No material of its own: Board's, which it was made
from*. Choose it on a copy with a material of its own to make it take its
source's material and look again. In the Appearance tool, **Default** on
such copies likewise says whose appearance they take.

#### Mechanical and thermal properties

Under Appearances, the **General** tab of the Materials manager has the
material's properties in these groups:

- **Mechanical:** Young's modulus, Poisson's ratio, yield strength,
  tensile strength (the ultimate one), elongation at break (how far a
  test piece stretches before it breaks, in % of its length), endurance
  limit, loss factor (how fast a swing dies out in the material: twice its
  share of critical damping), the stress–strain curve and the S-N curve.
- **Thermal:** maximum service temperature, coefficient of thermal
  expansion, thermal conductivity and specific heat capacity (the heat a
  kilogram takes to warm by one degree).
- **Printing** (FDM plastics only): the extruder temperature and the bed
  temperature. These are the same values as the *Nozzle temperature* and
  *Bed temperature* of the Filament tab: change them in either place.
- **Rubber:** the law of a rubber or a TPU (below).
- **Machining:** what the CNC tools cut it like, and cutting values of its
  own (below).

A value that is not given is an empty field that reads *Not given*; it
is never taken as 0. Type a value and press Enter or leave the field to
save it; empty the field to take the value away. Under the fields the
manager says where the values came from, when it knows, and reminds you
to check the values against the supplier's data. Some are typical values,
others the least ones a standard allows: a material made from a
[European grade](#european-grades) often has the least strengths.
[Simulation](simulation.md) calculates with the values. They are shown
on the material, in **Physical Properties** (the values of each body's
material), in a bill of materials (type a property's name, for example
*Young's modulus*, in a Bill of Materials table's **More Columns**) and
they go with the material into a design, a library and the files below.

**Machining.** **Cuts Like** is the group of materials whose cutting speeds
and feeds it takes on a mill: oak and birch both cut like *Hardwood*. The
built-in metals, plastics and woods have theirs; for a material of your own
choose the nearest one, or leave *Not Set*: it then has no cutting values,
and a CNC setup of it says so. The fields under it are for numbers of its
own: cutting speeds of end mills, drills and taps, and their chip loads and
feeds with a 10 mm tool. An empty field shows in gray the number that applies
and where it is from: your shop's (the **Cutting Data** tab of the CNC tools'
**Libraries** window) or MitCad's. A number typed here counts for this
material only, one typed in Cutting Data for every material that cuts like
that group. In a design in inches the speeds are in ft/min and the rest in
inches.

**Stress–strain curve.** The curve of a tensile test, as a table of
points: *Strain* (the total strain, without a unit: 0.02 is 2 %) and
*True stress* in the design's stress unit. The first point is the yield
point the curve starts from; the strains must grow from each point to
the next and the stress must not fall. Click **Add Point** to add a
point after the current one, type its strain, press Tab and type its
stress; the curve is saved once both values of every point are given.
**Remove Point** takes the current point away; a curve without points
is not given. A curve that is not valid is refused under the fields,
saying what is wrong.

**S-N curve and endurance limit.** The curve of a fatigue test, in the
same kind of table: *Cycles*, how many times a smooth, polished test piece
stood the stress one way and the other, and *Stress amplitude* in the
design's stress unit. The cycles must grow from each point to the next and
the stress must fall. The *Endurance limit* is the stress amplitude the
test piece stands without end; leave it empty when the material has none,
as many aluminum alloys do. A
[Fatigue study](simulation.md#fatigue-studies-how-long-a-part-lasts)
counts with both.

**Rubber.** A rubber or a TPU can also have a law, which a [nonlinear
study](simulation.md#rubber-and-tpu-seals-feet-and-grips) follows. Choose
the **Law** in the Rubber group, and in **Given by** where its constants come
from:

- **Constants:** type those the law takes (C10, C01, C20, C30), from the
  supplier. Type the **Largest stretch** too when you know how far they hold,
  so that a study can warn past it.
- **Tensile test curve:** add the measured points, the *stretch* (the length
  over the undeformed length: 2 is twice as long) and the *nominal stress*
  (the force over the section before it was pulled). MitCad fits the
  constants, says how far the law lies from the points and up to which stretch
  it holds, and draws it over them. It gives each law's distance too: take the
  law with the fewest constants that follows your points well.
- **Shore A hardness:** a rough estimate for a rubber you know nothing else
  of. It is marked as one, with the source of the relation.

The law is saved once nothing is missing; until then the material keeps what
it had, and the group says what to type. Values that cannot describe a rubber
stay in their fields with the reason under them. **Bulk modulus** may stay
empty. Choose **Not a rubber** to take the law away.

**Units.** The values are shown in the design's units: in a metric
design the density is in g/cm³, the modulus and the strength in MPa and
the expansion coefficient in µm/(m·°C), the thermal conductivity in
W/(m·K) and the specific heat in J/(kg·K); in an inch design (Change
Active Units › in) they are in lb/in³, psi, µin/(in·°F), BTU/(h·ft·°F)
and BTU/(lb·°F). The elongation is in % in both.
Temperatures are in °C or °F as you choose in **Preferences › Design ›
Temperature unit**, whatever the design's units.

**Browse Material Dataset…** (the last entry of **New ▾**) starts a
material from MitCad's bundled material dataset, which has the values of
common steels, stainless steels, cast irons, aluminum, copper and nickel
alloys, titanium and printing materials (PLA, ABS, PETG, ASA, nylon,
polycarbonate, HIPS), and in the class *Wood* eleven solid woods (beech,
birch, cedar, cherry, Douglas fir, eucalyptus, maple, oak, pine, teak, walnut)
and seven panels (chipboard, MDF, OSB/3, birch, eucalyptus, pine and
spruce plywood), each with a look of its own, and 56 European grades
([below](#european-grades)). It works offline. Type in
its search to find a material and grade, for example *6061 T6*, select
it to see its values in the design's units, and click **Create**; then
choose where to make it. To make several at once, pick them with Ctrl
and Shift, or click **Select All** to pick every material the search
shows (for example all the plywoods after typing *plywood*): Create
makes one material of each, as one Undo step. A material whose name is
there already (a built-in wood, or one you made before) is skipped, and
the line under the list says how many were made and how many were
skipped. The new material is your own: its values are filled in and you
can change them. It remembers the dataset's material and grade as its
source, and a newer MitCad with an updated dataset never changes it.
The dataset's values come from the material-properties dataset, under
the Apache License 2.0 (refer to the About box and the third-party
notices); those of the woods and panels are MitCad's own, each from the
public source it names as its source (a wood database, OEKOBAUDAT and the
manufacturers' data sheets; refer to [Materials as JSON and CSV
files](../material-files.md#the-woods-and-panels)). A wood has its density
and Young's modulus, a panel its density (and its modulus from another
source, below). The metals' and printing
materials' tensile strengths are the dataset's own; three metals have
none, and no material of the dataset has a stress–strain curve, an S-N
curve or an endurance limit (refer to
[Materials as JSON and CSV files](../material-files.md#tensile-strengths)).
The thermal conductivities
are MitCad's own too, each from a public source; a material no public
source gives one for has none (refer to [Materials as JSON and CSV
files](../material-files.md#thermal-conductivities)). So are the specific
heats, the metals' thermal expansions and service temperatures, and the
values the dataset leaves out for some materials (the panels' Young's
moduli, the plastics' Poisson's ratios, and so on): each value names its
source, and a value no public source gives is left empty (refer to
[MitCad's own values](../material-files.md#mitcads-own-values) and the list
of [values and their sources](../material-values.md)). The elongation at
break of the metals and of PLA is the dataset's own.

#### European grades

The Material Dataset has the materials European shops order, by the names they
are ordered by: structural and sheet steels (S235JR to S700MC, DC01, DX51D+Z),
boiler plate (P235GH, P265GH), engineering steels (C45, 42CrMo4, 34CrNiMo6,
16MnCr5), stainless steels (1.4301, 1.4404, 1.4571), aluminum (EN AW-5754,
6082, 7075), cast irons (EN-GJL, EN-GJS), copper alloys, plastics (POM-C, PA6,
PE-HD, PEEK, PC) and structural timber (C24, GL24h).

- **Find one** by its short name (*S355J2*), its number (*1.0577*), an older name
  (*St 52-3*) or its usual American counterpart (*A572*). The counterpart is
  only a search word: the grade has its own values. The Materials window's own
  search says below the list how many materials of the dataset it finds, for example
  **1 in the Material Dataset…**: click it to see them.
- **Grades**, beside the search, lists **All** materials, the **European** ones or
  the **American** ones only. MitCad remembers your choice.
- **What a value is** stands beside it: *355 MPa (minimum, up to 16 mm thick)* is
  the least yield strength of plate up to 16 mm, and thicker plate has less.
  *Typical* is a usual value that a delivery can miss. *Characteristic* is a
  timber's strength that 95 of 100 pieces exceed. A timber's values are along the grain:
  across it, wood is far softer and weaker.
- **Sources**: the number after a value, *[1]*, is its source in the list under the
  values; click the link to open it. A value no public source gives says *not
  given*; type it yourself on the material you made if your supplier gives it.

The grades, all their values and why some are missing are listed in
[MitCad's own values](../material-values.md#european-grades-mitcad7235).

The built-in materials have these values too: Steel is ASTM A36,
Stainless Steel AISI 304, Cast Iron gray iron G2500, Aluminum 6061-T6,
Titanium Ti-6Al-4V and the plastics the dataset's printing materials;
Copper (C11000), Brass (C26000), Glass, Water and Resin - Standard have
MitCad's own values from public sources. The Materials manager shows them
under the built-in material, with their source. Titanium's density is
Ti-6Al-4V's, 4.43 g/cm³ (4.51 before, pure titanium's).

**Import…** and **Export…** under the list read and write materials as
JSON or CSV files (refer to [Materials as JSON and CSV
files](../material-files.md) for the formats and an example). Export writes
the materials of the selected material's place (with none selected, the
design's), in the design's units and your temperature unit; the file
says its units. Import asks where to put the materials, as New does.
When the file has a material whose name is there already, MitCad asks
once for the whole file:

- **Keep Existing** keeps the material that is there and skips the
  file's.
- **Replace Values** gives the material that is there the file's
  values; the values the file does not give stay.
- **Keep Both** adds the file's material with a number, for example
  "Steel (2)".

A material of the file that is not valid (a value that is not a number
or is out of its range, a missing name, a new material without a
density) is not imported: the line under the list says which row and
why, for example "Row 4 (Broken) not imported: Yield strength must be
greater than zero, got -3". The others are imported, in one Undo step.

#### One filament, its variants per printer and nozzle

A filament is one material, also when it prints differently on your
printers. Its settings for one printer and nozzle are a **variant** of
the material: the variant holds only the values that differ from the
material's own. You give a body the filament, and the printer you print
with picks the values: the variant of that printer and its nozzle, else
a variant of that printer for any nozzle, else the material's own
values. Send to Slicer's **Materials** row says which variant is used, for
example "Shop PLA for Bench X, 0.4 mm nozzle". A filament whose colors
need different settings (a black and a white that print at different
temperatures) is a material per color, each with its appearance.

A plastic's **Variants** tab, after its print settings, lists its
variants: the printer and nozzle and the values that differ ("Nozzle
temperature 220 °C, Bed temperature 55 °C"). **Add Variant ▾** lists
your printer profiles; choose one to add the variant of its printer and
nozzle. Select a variant to change its values in the fields under the
list: an empty field shows the material's own value in gray, a value you
type is the variant's, and **↺** gives the field back to the material.
**Remove Variant** removes the selected one. The nozzle of a printer is
its **Nozzle diameter** in the Printers manager.

**Import from Slicer** brings a filament's presets in as one material:
"Shop PLA @Bench X" and "Shop PLA @Bench Y 0.6 nozzle" become Shop PLA
with a variant for each printer and nozzle. In **Import Presets** such a
filament is one row with a row per printer and nozzle under it. When the
presets are for several printers, **Printers and nozzles in use** at the
top lists them: untick the ones you do not use, and their variants are
not imported. If your library or design still has a filament's presets
as separate materials from an earlier import, **Merge the separate
materials of 1 filament** under the list makes them one material with
variants; the bodies that used them use the merged one.

#### A filament's color is its appearance

A filament gets its color from its appearance: filaments are matte,
glossy or translucent, so the appearance is the color. A material offers
one or more appearances, for example PLA Basic in Bright Green, Black,
White and Translucent Blue, one of them its default. A body has a
material and one of its appearances; a body you give the material gets
the default.

On the **General** tab, **Appearances** lists every appearance the
material offers, each with its swatch and name; the default says
**Default** in its row. **Add…** beside the list opens the appearance
library: type in **Search appearances**, then click an appearance (or
press Enter for the first match) to add it. The appearances of the
material's class come first, under its name (*FDM Plastic* for a
filament, the design's and MitCad's together); for an FDM plastic or a
resin then the *General Plastic* ones; then the design's other
appearances, under *This design*, and MitCad's, under the headings of
their classes (*Metal*, *General Plastic*, *FDM Plastic*, *Resin*,
*Wood*, *Other*); a search hides the headings with no match; **Edit
Appearances…** at the end opens the Appearances window. Select a row and
click **Make Default** to make it the default, or **Remove** to take it
out of the list (or right-click the row for the same two). When you
remove the default, the next one becomes the default.

In the context menu, a material that offers two or more appearances
opens a submenu of them: **Material › PLA Basic › Black** gives the body
PLA Basic in black, in one Undo step, and checks the appearance the body
has. On a component, it sets the component's default material and the
appearance its bodies print with. When you give a body an appearance
that its material does not offer, with **Appearance…** or this way, the
design's material offers it from then on. The built-in materials cannot
change: their list stays as it is.

A material saved to **My library** or a project's library keeps its
whole list of appearances, also those you made in this design. Another
design that uses it gets the same appearances, the default first. If
that design already has an appearance of its own that the material's
would replace, it keeps its own, and the material's comes in beside it.

Send to Slicer sends the color of the appearance each body prints with: its
own, else that of its component's default material, else the material's
default. Each material and appearance is one filament in the file: two
bodies of PLA Basic in two colors are two filaments with the same
settings and different colors, as the slicer's color map and an
automatic material system use them. A translucent filament imported from
Bambu Studio, OrcaSlicer or QIDI Studio keeps how see-through it is as
its appearance's **Opacity**: the rendered view shows the body
translucent, and the slicer gets the same color back. Change the
appearance's color or opacity, and the slicer gets the new one. Designs
from before, whose materials had a filament color of their own, open with
that color as an appearance of the material's list. The purge table names
such filaments by their colors, for example "PLA Basic (Black)", and works
out the volume between two colors of one material from the colors.

### Print settings

A design can carry its print settings: a **printer** (its bed, its
printable height, its nozzle), a **process** (layer height, walls,
infill, speeds, supports and the other settings of a slicer) and, for
each body, the print settings of its material. Send to Slicer gives them to
the slicer in the 3MF file, so that the slicer opens the bodies with the
right printer, process and filaments.

**Choose a printer and a process.** In **Send to Slicer**, set **Format** to
3MF (the first time, 3MF is chosen; with STL the rows are grayed out:
STL files carry no settings).
The **Printer** and **Process** rows show the design's printer and
process, by the model and the nozzle (for example "X1 Carbon · 0.4 mm
nozzle"; hover over the box for the whole name). Click the box to open
the picker: type in its search field to narrow the list (by any part of
the name, the vendor or the nozzle), then press Return to choose the
first match, or click a row; Down moves into the list, Escape or a click
outside closes it. The printers are grouped by vendor ("Bambu Lab",
"QIDI", …) and the processes by printer (as in the Processes manager:
refer to [Processes by printer](#print-settings)): the processes of the
chosen printer first, then the others under their printers, those for
any printer last under **Any printer** (the Process drop-downs of the
Make tabs' body card and of Property Sets list them the same way, the
body's or the level's printer first). Each row of the picker says on
the right where it comes from: **This design**, **This
project**, **My library**, **Built-in** (the groups of the Printers and
Processes managers), or the 3MF file it was imported from, so two
printers of the same name can be told apart. The current choice is
checked. A choice is set at once, as one Undo step. **None (slicer's
own)**, always at the top, takes the design's printer or process away:
the slicer then uses its own (see [Geometry only or a print
project](outputs.md#geometry-only-or-a-print-project)). **New printer…** or **New process…**, at the
bottom below a line, makes a new one in this design (named Printer 1 or Process 1, then
Printer 2, …), sets it for the design and opens it to edit (Copy to
puts it in a library). **Edit printers…** (in the Printer picker) or
**Edit processes…** (in the Process picker), the last row, opens the
Printers or the Processes manager on the current choice, without
changing it. The box is the row's only control: there is no button
beside it.

The **Process** row shows the process the bodies you send print with,
which is also what the 3MF file gets: a process set on a body (for
example on the Make tabs' body card) comes before its component's and
before the design's. When the bodies print with different processes,
the row reads **Per body**; hover over it to see each process with its
bodies. A process chosen in the row is set where the shown one comes
from: on the bodies that have a process of their own, on the design for
the others, so that every body sent prints with it (still one Undo
step). **None (slicer's own)** takes the bodies' own processes away, and the
design's when some of them print with it. With
**Send the Design's Plates** on, the bodies sent are those on the
plates, whichever bodies are selected: the row shows what they print
with, in the same way.
The **Printer** is always the whole design's.

**Choose the materials.** The **Material** row shows what the bodies you
send print with, and is where you choose it. When the bodies have
different materials, there is a row for each, one per filament of the
3MF file: **Filament 1**, **Filament 2**, …, each with how many bodies
print with it (for example "Filament 1: PETG (2 bodies)", "Filament 2:
TPU (1 body)"). A body that has its component's material shows that
material by name. Bodies without a material of their own or of their
components show **No material: choose one**; hover over it to see what
the slicer gets until you choose: PLA Plastic, the material Print
Analysis assumes too, not the design's default material (such as
Steel). Click a row to open the material picker: type in its search
field to narrow the list, then press Return to choose the first match,
or click a material. The filaments (FDM plastics) come first, then the
other materials, each with its color swatch and grouped by where it
lives: **This design**, the filaments imported from a slicer's 3MF,
**This project**, **My library**, **Built-in**; the row's material is
marked *Current*. The material you choose is given at once to the bodies
of that row only, as one Undo step, as the Material tool gives it (a
material from a library is copied into the design). **Edit materials…**,
the last entry of the picker, opens the Materials window on the row's
material, to edit it. A warning under the rows names the chosen materials that name no
filament preset of the slicer the file is for, for example "Shop PETG
HF names no Bambu Studio filament preset": give them one on the
*Filament* tab of Materials (**Slicer presets**, see
[Materials](#materials)).

**Warnings after Send.** After **Send**, the message line says what was
sent and how many warnings the file has, for example `Sent 1 plate to
Bambu Studio. 1 body on its print bed face. 2 warnings.` The warnings
themselves are behind that line: open the message history (click the
dimmed line in the band, or **View › Message History**) and click the
line's row, which ends with **Details…**. **Send Details** lists them,
one per line, and **Copy** puts them on the clipboard. A warning about
some of the slicer's settings names them as the settings forms do and
counts the ones that have no name in MitCad (`Nozzle diameter and 3
other settings: …`). The warnings say, for example:

- a filament that the design leaves without a value another filament
  has ("PLA Plastic (filament 2) sets no nozzle temperature: written as
  generic PLA's"): the slicer takes every filament's values from one
  list, so such a filament gets MitCad's generic values of its type, and
  the values you set reach their own filament;
- no printer: when the design has none (none chosen in the **Printer**
  row, none imported), the file names a stand-in printer that the slicer
  does not know, and the slicer makes no G-code until you choose a real
  printer there. Choose the printer in the **Printer** row, or bring the
  printer's settings in with **Import from Slicer…**, before you send;
- print settings imported before MitCad read a slicer preset's
  templates: the printer's start and end G-code and other template
  values may be those of its base preset. Import the printer and its
  materials again with **Import from Slicer…**, the first row of Send to
  Slicer.

**Bed surface.** A printer's **Bed surface** (in the Printers manager,
under the bed shape) says which plate is on the bed: Cool plate,
Engineering plate, High temperature plate, Textured plate or Adhesive cool
plate. A print project for Bambu Studio, OrcaSlicer or QIDI Studio names
it, and the slicer prints each filament at its temperature for that
plate. When the printer sets none, the project names the first of the
textured, high temperature, engineering, adhesive cool and cool plate that
every filament has a bed temperature for, so the slicer does not fall
back to a plate that a material does not print on. A warning says when a
filament has no bed temperature for the plate you chose.

**Nozzle type.** A print project for Bambu Studio says which nozzle the
printer has (hardened steel, for example), so that the slicer checks the
nozzle against the filaments that need a hard one. A printer brought in
from an older slicer preset may not say it: then the project takes the
nozzle type from Bambu Studio's own preset of the printer, when Bambu
Studio is installed on this computer. When neither has it and a filament
needs a hard nozzle, a warning asks you to bring the printer in again
with **Import from Slicer…**.

**Edit printers and processes.** In **Send to Slicer**, open the
Printer or Process picker and choose its last row, **Edit printers…** or
**Edit processes…**, or use **Printers…** or **Processes…** (3D Print ›
Printers). The **Printers** and the **Processes** managers are two windows,
which work as the Materials manager: the list on the left, grouped by
where the items live (**This design**, **This project** in a project,
**My library**, **Built-in**, each with its count, refer to [Where print
items live](#where-print-items-live)), with a search above it; the
settings on the right (a printer's on one page; a process's in the tabs
*Quality*, *Strength*, *Speed*, *Support* and *Others*), and **New**,
**Duplicate** and **Delete** under the list. The picker's last row opens
the design's copy, which it prints with. The design's printer and
process are in bold, with a dot; **Use in this design** makes the
selected one the design's (an item of a library is copied in); for one
the design uses, the editor says "Used in this design" instead. New and
Duplicate ask where to make the item, This design first; one made in
this design is set for the design at once, as one Undo step. Built-in
ones cannot be changed: Duplicate one. **Copy to**, **Delete** and a
change in another design work as for materials.

**What a design changes from your library.** A printer, process or
material of This design that came from a library is the design's own
copy, and the manager shows what you changed in it. This works the same
in Printers, Processes and Materials (its print settings):

- The name of a changed setting is in bold, with **↺** beside its field.
  **↺** goes back to the library's value; point at it to see the value, for
  example "Back to My library's value: 2". A setting that you added or
  cleared counts as changed too.
- Each tab says how many of its settings are changed, for example
  *Strength (3)*, and a line above the settings says how many there are in
  all, for example "3 changes from My library's 0.20mm Standard" or
  "3 changes from the built-in Generic PLA".
- **Changed only**, beside Advanced, lists only the changed settings, each
  with the library's value in gray.
- **Reset All**, beside the line, takes all of them back to the library's
  values, in one Undo step.
- In the list, and in the Printer and Process pickers of Send to Slicer,
  a copy with changes has a `*` before its name.

To clear a setting in such a copy, empty its field, or choose *Slicer
default* in a drop-down, in the color picker or in the **Edit…** window of
an outline. The copy is always compared with the item as it is in the
library now. An item that is in no library, and an item of a library
itself, have no marks: there **↺** clears the setting.

**Processes by printer.** In the Processes manager, the processes of
each place are grouped by printer: a group per printer ("Bench X",
"Bench Y", …) by name, then **Any printer**, each one level
below its place and folded or opened as the places are. A process is
for the printers its slicer says it is compatible with (when it was
imported from a slicer, also those of the preset it inherits from),
else for the printer its name names after an `@` ("0.20mm Standard
@Bench X" is for Bench X), else for any printer. A process for several
printers is listed under each of them; the place's count counts it
once. The search finds processes in every group, and the group of the
selected process is open. Deleting the design's
own printer or process asks first, and the design then has none: the
slicer uses its own. **Import from Slicer…** at the top works as Import
from slicer… in Send to Slicer (below), into the place **Import into**
beside it shows (This design, the default with a design open, This
project or My library): into the design, the printer and the process
read come in and the design uses them; the list shows the item of the
manager's kind selected; **Details…** beside the line shows the whole
report, and one Undo takes an import into the design back.

**Import from a slicer.** **Import from Slicer…**, the first print row
of Send to Slicer, above Printer and Process, reads a
slicer's settings: a 3MF project of Bambu Studio, OrcaSlicer, QIDI
Studio, PrusaSlicer or UltiMaker Cura, a preset or an exported bundle of
Bambu Studio, OrcaSlicer or QIDI Studio, or a configuration or config
bundle of PrusaSlicer. MitCad reads the settings only, never the
geometry. The printer and the process come into the design, and the
design uses them. A material for each filament is added to Materials,
with an appearance in the filament's color (a neutral light gray when
the file names no color). A preset that builds on one of the slicer's own
presets comes in with the values it takes from them, when that slicer is
installed or the preset is in its folder. A
short line under the button says so, for example "plate.3mf imported",
or "plate.3mf imported. 1 setting not read"; until
you close Send to Slicer, click it for the whole report. The new
materials are in the material rows' pickers; under the rows,
**Assign…** also offers them: it closes Send to Slicer (what it imported stays) and opens the
Material tool with the bodies you print, to give the new materials to
them.

**Nozzles of an imported project.** When the filaments of a Bambu Studio
project's plates are assigned to nozzles by hand, an import into the
design brings in each filament's nozzle and the nozzle's flow too. They
belong to the materials the import adds, so give those materials to the
bodies. When all those plates assign the nozzles alike and the design has
no plates or one, MitCad sets them by itself, and the import's report
says so. When the project's plates differ, or the design has several
plates, the **Nozzle Assignments** window asks where they go. It has a
row for each such plate of the project, with its nozzles, for example
"Plate 1 (nozzles 1, 2)". Choose one of the design's plates in the row,
**This design's print** when the design has no plates, or **Do not use**.
A plate of the design takes the nozzles of one row only. **OK** sets them
in one Undo step; **Cancel** leaves the nozzles out and keeps the rest of
the import. An import into My library or This project leaves the nozzles
out, and its report says so. To see or change them afterwards, use **Plate
Settings…** in **Plates…** ([Print plates](outputs.md#print-plates)).

With **Open in** set to Folder only, a 3MF still carries the printer, the
process and the materials, in the form of the slicer of the design's
printer (Bambu Studio's when it has none).

**Settings of components and bodies.** A body, an occurrence or a
component can have process settings of its own, as an object has in a
slicer. **Property Sets…** sums up under **Print settings** what the
selected one prints with: the printer, the process and the material,
and where a value comes from (for a value of its own, its name, such as
"Body1"). The pencil beside Process opens the process, the one beside
Printer the printer and the one beside Material (or a click on the
material) the Materials window on that material, to edit it; to give the
body another material, use the Material tool; a
long name is shortened so its pencil stays in sight, and the whole name
shows as a tooltip. Click the name of the printer or the process itself
to choose another from a drop-down; Escape or a click elsewhere closes
it without a change. Below the root
component, the process shows its own values only, and **Own settings**
names the values of its own, for example "Walls", with them listed
under it and who sets each; its pencil opens them in the same tabs as a process, in a
window such as "Body1 · Own settings": set a value there, or clear it with
**↺**. The root has no own settings: its values are the process. A
design prints on one printer: below the root component it shows as one
line. Values that are not set show *Slicer default* in gray italics.
A setting that chooses a pattern (infill, surfaces, ironing, supports)
shows a small picture of each pattern beside its name.
Send to Slicer shows the own settings of bodies and components in its **Own
settings** row, for example "Body1: Walls", or "None"; its pencil opens the own settings of the body you print, or, with
several, of the one you choose from their names. The
process editor shows them beside each setting, for example "4 on Body1".
Where the occurrences of a component print a body otherwise (one of them
has walls or a material of its own, for example), the 3MF has a part for
each group of occurrences that print alike, named after the body and
the occurrences, such as "Body1 (Box:2)", each with its own settings
and filament; a body that prints alike everywhere stays one part.

**Purge volumes.** When the printer changes from one filament to
another, it purges some of the new filament to clear the old one out of
the nozzle. The **Purge volumes** row of Send to Slicer, under the material rows, says
"Computed", or how many volumes you set ("1 set by hand"); its pencil
opens the table of the filaments you print: a row for each filament it
changes from, a column for each filament it changes to, the volumes in
mm³. A volume is computed from the two materials: from a dark color to
a light one takes more than from a light one to a dark one, and the
**Purge multiplier** of the process (*Others*) multiplies it. Type a
volume in a cell to set it yourself: the cell is then in bold, and the
design keeps it for those two materials. **Reset** gives the selected
cells the computed volume again. Each change is one Undo step.

A material's own values are on its *Filament* tab, under **Purge
volumes**: **Purge into this filament** and **Purge out of this
filament**. Unset, they show the values of the material's color in
gray.

The 3MF gives the table to Bambu Studio, OrcaSlicer, QIDI Studio and
PrusaSlicer; UltiMaker Cura has no such table. Importing a slicer's
project brings its table in as volumes set by hand.

**Filament changes.** On a single extruder you can change to another
filament, or pause (for magnets, nuts or inserts), at a height of the
print. The **Filament changes** section of Send to Slicer, under Purge
volumes, has a row for each change: where it is, what it changes to,
and its **Edit** and **Remove** buttons. **Add change** and **Add
pause** open the **Filament Change** window, where **At** places the
change or pause in one of two ways, as Extrude chooses its extent:
**Distance from Bed**, then type the height above the print bed in
**Height above bed** (12, or 12 mm); or **To Object**, then click a
construction plane or a flat face in the view: **Plane or face** shows
its name and the height it gives (*Plane1: 15 mm above the bed*). While
To Object is chosen, a click in the view goes to that field; click a
field of the panel to pick there instead, and the field again to pick
for the change. Choose the filament in **Change to**, or Pause with its
**Message**, and press OK. **Edit** opens a change in the way it was
placed; removing another row meanwhile leaves the window on that change,
and removing its own row closes it. You can also right-click a plane or a flat face and choose
**Filament Change Here…**: the window opens with that plane or face
already picked (on a face of a body that is on a print plate, it opens
**Plates…** on that plate, where the plate's own changes are). **Plates…** has the same section for the plate you choose:
until you edit it there, a plate prints with the design's changes. Point
at a row to see its plane or face in the view. Such a change follows the model: a
change at the top face of a base stays there when the base gets
thicker, and one at a construction plane moves with the plane. Its row
shows the plane's or face's name and the height it gives. A plane or
face that is not level on the print bed (after the bodies were turned
onto another face, for example) gives no height: the row says so, and
the change is left out of the file rather than moved. While the panel
is open the view shows the bodies in the colors they will print in, with
a thin ring at each change; closing it restores their normal look. Each
edit is one Undo step, and the design keeps the changes. The 3MF carries
them for PrusaSlicer, Bambu Studio, OrcaSlicer and QIDI Studio; for
UltiMaker Cura the warning names each layer to add them there.

**Show Build Volume** (the View menu) draws the bed of the design's
printer, with its middle at the origin and its surface at Z = 0, and its
printable height. Bodies that do not fit are marked with a dashed box.

STL files carry no settings.

### Where print items live

Materials, printers and processes live in four places, and the
Materials, Printers and Processes managers list them under these
groups:

| Group | Where it is kept | Who sees it |
|---|---|---|
| **This design** | the design's file | this design |
| **This project** | the project's folder (`print-library`) | every design of the project and everyone who works on it |
| **My library** | your library on this computer | every design of yours |
| **Built-in** | MitCad | everyone; read only |

Each group is a heading with its count, for example *My library (3)*. The
search above the list finds items by name in all the groups. The pickers
of Send to Slicer and of the Material tool name the same places.

**Edited where it lives.** Select an item to edit it in its own place;
the line above its settings says where and whom a change reaches, for
example "Editing: this project's library — every design of the project
uses it". A design keeps a copy of each library item it uses: the copy
is listed under **This design**, and its library item under its own
group. A change to the library item reaches this design's copy too; a
change to the copy changes only this design ("Editing: this design only
— My library's Shop PETG stays as it is"). Another design with a copy is
asked once, as for a change in another design: **Use the Changes** or
**Keep This Design's Settings**. Built-in items are read only: select
one and click **Duplicate**.

**Hiding built-ins you do not use.** The built-in printers, processes
and library materials (the filaments) cannot be deleted, but they can be
hidden: select one and click **Hide** beside Delete, or right-click it
and choose **Hide**. A hidden item is no longer listed in the managers
or offered in any picker (the printer and process of Send to Slicer,
the Make tabs and Property Sets, the Material tool and the Material
menus). It
is hidden on this computer only, for all your designs; designs and
projects do not change. A design that already uses a hidden item keeps
it, and lists it as its own, under **This design**. To bring one back,
tick **Show hidden** under the list (it shows while something is
hidden): the hidden items come back grayed; select one and click
**Unhide** (or right-click it and choose **Unhide**). MitCad's own
materials such as Steel cannot be hidden, and your own and the project's
items keep **Delete** instead.

**Your own first.** Once My library or This project has a printer of
yours, the Printers manager opens with the **Built-in** group folded
(click its arrow to open it; a search finds in it too), and the printer
pickers list your printers first and the built-in ones last, under a
**Built-in** heading. The Processes manager and the process pickers do
the same once you have a process of your own.

**New, Duplicate and Copy to.** New and Duplicate ask where to make the
item, the default first: **This design** when a design is open, else
**My library**. **Copy to ▾** beside the name copies the selected item
to another place. A copy keeps a link to where it came from only as
before: an item of a library copied into the design is the design's copy
of it, and an item of the design copied into a library becomes that
library's item, with the design's item as its copy. An item copied from
one library into the other keeps its name and no link.

**Your own library.** **Tools › Libraries › Material Library…**,
**Printer Library…** and **Process Library…** open the same managers on
**My library**: its group at the top of the list with its first item
selected, and My library the place New, Duplicate and Import offer
first. They work with or without a design open. With no design open
(the empty *Untitled* window MitCad starts with), the managers list **My
library** (and **This project**, when a project is open) and
**Built-in**, and work on them alone: the window's design does not
change. The Manage tab's Edit Materials… and the 3D Print tab's Printers…
and Processes… open
the same managers with This design first. Type "My library" in the
command search to find them all.

**Import from Slicer…** at the top of each manager reads a slicer's 3MF
project or preset, as Import from Slicer… in Send to Slicer does, into the
place **Import into** beside it shows (This design with a design open,
else My library; also This project in a project): its printer, its
process and a material for each filament. A short line beside the
button says what came in; **Details…** shows the whole report.

**Presets of an installed slicer.** When Bambu Studio, OrcaSlicer or
QIDI Studio is installed, the button is **Import from Slicer ▾**: choose
**From a file…**, or **Presets of Bambu Studio…** to take the printers,
processes and filaments you made in that slicer, without exporting them
first. The **Import Presets** window lists them under **My printers**,
**My processes** and **My filaments**; tick the ones to import (a
group's box ticks all of it or none). Below them come the slicer's own
presets that you enabled in it, the printers chosen in its setup with
their processes and the filaments chosen there, under **Bambu Studio
printers**, **Bambu Studio processes** and **Bambu Studio filaments**;
these groups are closed at first (open one with its arrow or the Right
key) and their presets are not ticked, since your own presets usually
build on them already. A slicer you have set up but made no presets in
yet is offered too, with its own presets only. If several slicers are
installed, choose one at the top. Type in **Filter presets** above the
list to show only the presets whose name contains the text, for example
"X1" for the processes of that printer; presets you ticked stay ticked
while they are hidden and are still imported, and clearing the field
shows the groups as they were. A preset whose name the library already
has is shown in another color with **Same name:** beside it; point at
it to see what it meets, for example "My library has a process of this
name". These are not ticked at first, and a closed group with one of
them opens. Beside each one, choose **Copy** to import it as a new item
("Fine 2"), or **Override** to update the existing item; choosing one
also ticks the preset. **All same names** above the list sets the
choice of them all; it is empty while they differ. With the keyboard,
the arrow keys move between the presets, Space ticks or unticks one,
Tab reaches its Copy or Override, and Shift+Tab from the list reaches
the filter. The button says how many presets are ticked, for example
**Import 3 Presets**; it brings them in with the
values they take from the slicer's own presets filled in (the
temperatures and the color as much as the rest), and from the templates
a preset includes, such as a two-extruder printer's start and end
G-code. If a preset it builds on or a template is missing, the import
says which values were left out instead of reporting a complete import.
A printer of several extruders keeps a value per extruder and per
nozzle where the slicer has one, and the 3MF sent to the slicer keeps
them so. Each filament comes in
with an appearance in its color: the slicer keeps a filament's color in
its projects rather than its presets, so a filament preset that sets
only its default color gets that one, and one with no color anywhere
gets a neutral light gray plastic named after it, which you can change
in the Materials window; the slicer then gets the appearance's color.
The line
names a single preset ("Fine imported into My library as Fine 2"), and
the manager shows the first imported item of its kind, selected. MitCad
only reads the slicer's files; it never changes them. Into the design,
the import is one Undo step.

When a filament preset matches a material in **My library**, choose
**Update print settings only** to keep the material's name, density,
physical properties and appearances. **Select Changed Presets** ticks
matching presets with different settings, including the values they
inherit. Use the preset checkboxes and **Printers and nozzles in use** to
limit the update to the variants you want. Before importing, review the
current and incoming values for each selected variant in My library and
the active design. A difference may be a local edit or a slicer change.
MitCad has no previous import snapshot to distinguish them. Confirm to
apply the reviewed values. Local settings absent from the source and
other variants keep their values. **Undo** restores the library and the
active design in one step. **Copy** and **Override** still import the
slicer's appearance along with its settings.

### Where CNC items live

Tools, machines, holders, fixtures, templates and cutting data for CNC
live in the same places as print items, and the **CNC Libraries** window
lists them under the same groups:

| Group | Where it is kept | What is there |
|---|---|---|
| **This design** | the design's file | the design's machines with their tools, and the holders its tools use |
| **This project** | the project's folder (`cam-library`) | anything of the kinds above, for every design of the project and everyone who works on it |
| **My library** | your library on this computer | the same, for every design of yours |
| **Built-in** | MitCad | example machines, common holders and MitCad's cutting data; read only |

**Open the window** with **Libraries** or **Machines and Tools…** (CNC tab,
Setup group), or with **Tools › Libraries › Tool Library…** and **Machine
Library…**, also with no design open. It has six tabs:

- **Tools**: the tool libraries, the machines' tool cribs and the tools of
  the design's machines.
- **Machines**: the machines, their settings and their tools.
- **Holders**: the holders you saved with **Save as Holder…**, and the
  common ones.
- **Fixtures**: the fixtures you saved with **Save as Fixture…**. **Insert
  in Design** puts one under a setup's stock.
- **Templates**: the operations and setups you saved as templates, with
  what each one contains.
- **Cutting Data**: the shop's numbers for *Milling* and *Router*.

Each tab has one list, with a search above it that finds items in all the
groups. The line above an item's page says where it is edited and whom a
change reaches. **Copy to ▾** copies it to another place, **Duplicate**
makes another beside it, and **Delete** asks first and says who uses it.
A built-in machine or holder that you do not use can be hidden with
**Hide**, as a built-in print item.

**Share them with a project.** Copy what your project needs to *This
project*. A machine brings its post and its tools' holders along. Everyone
who opens the project then has them: the simulation draws the same holder,
and the fixtures and templates are in the same menus. When you save a
holder, a fixture or a template in a design of a project, **Save In** asks
whether it goes to My library or to This project.

**The same name in both places.** A design of the project uses the
project's one. The window lists both, and says so on yours. A design keeps
its own copy of the machine, the holders and the post it uses, so a change
in a library changes no design by itself.

**When someone else saved first.** If another person changed the item
after you opened it, MitCad does not overwrite it: it says that the item
was changed elsewhere. Open it again and repeat your change.

**What a tool has changed.** A machine's tool that came from a tool
library, and a design's tool that came from a machine, can have values of
their own. The tool's name is then bold with a `*`, and under the table the
names of the changed values are bold. **↺** beside a value gives the
library's back, **Reset All** gives all of them back, and **Changed only**
shows only what differs.

**Cutting data, number by number.** Calculate… uses the project's number
when it has one, then yours, then MitCad's. In the tab the numbers of the
place shown are bold, those from My library are in italics and MitCad's
are gray. Select a number to read from where it is.

**The tool in Router Edge, Kerf Cuts, Dogbone and Mortise and Tenon.**
These commands have a **Tool** choice above the sizes. It starts at *Sizes
Typed Here*. The list has the tools that suit the command, from the
design's machines and from your libraries, under the same groups; choose
one and its sizes are filled in. The feature keeps the sizes and the tool's
name. If the tool gets other sizes in the library later, the feature does
not change: its panel says so, and **Take the New Sizes** takes them. A tool
whose flutes are shorter than the cut is listed as *Shorter than the cut*.

### Textures

A texture gives an appearance a set of images, one for each of its
maps. The selector above the list in the appearance library switches
between the appearances and the texture sources. The sources are
*Local Folders* and *Poly Haven*.

*Local Folders* are the folders that you add in Preferences › Textures.
**Add…** chooses a folder, and **Remove** takes the selected folders off
the list. MitCad also searches the subfolders.

A material in a local folder is a set of PNG or JPEG images. A suffix
in the name of each image says which map the image holds:

| Map | Suffix |
|---|---|
| Base color | `_diff`, `_albedo`, `_basecolor`, `_color` |
| Normal map in the OpenGL convention | `_nor_gl`, `_normal` |
| Roughness | `_rough` |
| Metalness | `_metal` |
| Ambient occlusion | `_ao` |

The base color is necessary. The other maps are optional. MitCad
leaves out normal maps in the DirectX convention (`_nor_dx`). The
images of one material have the same name before the suffix, for
example `oak_diff_2k.jpg` and `oak_nor_gl_2k.png`. A material can also
have a folder of its own. Then the name of each file is the suffix
alone, for example `color.jpg` and `roughness.png`. A resolution in the
name (`_1k`, `_2K`, `_2048`) makes that material available in several
resolutions.

The search field and the category narrow the list. Each texture folder
is one category. The appearances have the categories Library and This
design. The materials show as thumbnails.

To use a material from a local folder:

1. Select the material.
2. Select a resolution. MitCad offers the resolution that you selected
   last, at first 2k. The line next to the resolution says how much
   space the images take.
3. Click **Use**.

The material becomes a new appearance of the design. MitCad embeds all
its images in the design file. Thus the design opens on any computer
without the folder. An image that the design embeds already is kept
once. The texture is 100 mm wide, and its height follows the
proportions of the image. If the source knows the real size of the
material, the texture has that size.

The base color of the new appearance is the average color of the
image. The shaded view shows that color. The new appearance is
selected; the Appearance tool gives it to bodies and faces.

*Poly Haven* is an online source. It gives the textures of
[Poly Haven](https://polyhaven.com). All of them are under the CC0
license (`CC0-1.0`). The license permits any use and asks for no
attribution. Thus you can embed the textures in designs and share the
designs. MitCad searches the textures through the public API of
Poly Haven. MitCad is not made or endorsed by Poly Haven.

MitCad uses the internet only when you permit it. The first time that
you select an online source, MitCad asks. If you click **No**, MitCad
asks for nothing. The setting *Allow texture sources on the internet*
in Preferences › Textures changes the choice later.

When you select a texture of Poly Haven, MitCad shows its resolutions
with their download size. **Use** downloads only the maps of that
resolution. These are the base color, normal, roughness, metalness and
ambient occlusion maps, where the texture has them. The texture has its
real size. Poly Haven gives the size in meters. The source records the
page of the texture and its license.

MitCad keeps the list of textures, the thumbnails and the downloads in
the texture cache. Thus MitCad asks Poly Haven again only now and then.
If Poly Haven cannot be reached, the texture list says why. The other
sources continue to work.

The dialog lists the maps of a texture and where the texture came from.

### The library's textures

Most appearances of the library have a real texture on the internet: a
photographed or scanned texture of high resolution (2k), under the CC0
license, from [Poly Haven](https://polyhaven.com) or, where Poly Haven
has none, from [ambientCG](https://ambientcg.com). The woods, plywoods
and panels, the metals, Plastic - Black and Rubber have one. The
metals' polished, bead blasted, milled, turned and engine turned finishes
have none of these, except Steel - Polished and Brass - Polished. The gloss
paints, the glass, the smooth plastics, the filament and resin colors
and Emissive - White have a plain surface and none.

MitCad fetches the texture when you set the appearance: on a body or a
face with **Appearance**, through the **Material** of a body or a
component, or with **Fetch Texture** in the Appearances window. MitCad
does not fetch when it draws, and it does not change a design that you
open.

1. The first time on a computer, MitCad asks whether it may fetch the
   texture. The question names the appearance and the download size.
2. If you click **Yes**, MitCad allows texture sources on the internet
   and fetches the texture in the background. When the texture arrives,
   the shaded view and the rendered view show it.
3. If you click **No**, the appearance keeps its color (and a built-in
   texture where it has one), and MitCad asks nothing more. The setting
   *Allow texture sources on the internet* in Preferences › Textures
   changes the choice later.

MitCad keeps the fetched texture in the texture cache on the computer.
Thus every later design on that computer uses it without a question or
a download. The design also embeds the texture. Thus the design opens
with its texture on any computer, also without a network, and MitCad
never fetches the texture again for it. A texture that is added to the
design is not a step of Undo, and Undo does not remove it. The design
has unsaved changes until you save it. MitCad versions from before
these textures open the design with a warning and show the color of the
appearance.

The design keeps a fetched texture only while it uses the appearance: on
a body or a face, as the appearance of a component, or in an expression
that a body or a face follows. The appearance of a material is used while
a body made of that material shows it on at least one face. The same
applies to the default material (Steel), which a body without a material
is made of. The other appearances that a material offers are used only
where you set them. When nothing uses the appearance any more (for
example, you set a body back to **Default**, or give the only body made of
Brass another appearance), MitCad does not save the texture in the design
file, and the file is small again. Until you close the design, the
texture stays available: **Undo** back to the appearance shows the
texture, and the next save keeps it. If you set the appearance again after you open the design again,
MitCad takes the texture from the texture cache, or fetches it as the
first time.

To color a body without a texture, and without a large file, use an
appearance with a plain surface (a gloss paint, a smooth plastic, a
filament color or glass), or make an appearance of your own with **New**
in Edit Appearances from such an appearance and set its color.

Because the save already leaves such a texture out, **Optimize
Design…** does not list it ([Optimize Design](files-and-projects.md#optimize-design)). It
lists a texture only while the design file holds it because an
appearance or a material that nothing uses names its appearance; it
removes them together. The save and **Optimize Design…** agree on what
uses an appearance.

The Appearances window says when the design does not have the texture of
the selected appearance, left of the buttons: *Texture from Poly Haven not
fetched (8 MB)*. Click **Fetch Texture** to fetch it. If the fetch failed, the
window says why.

The appearance keeps its color: drawings, exports and the shaded view
without textures show that color. A copy that you make with **New**
has the texture too, if the design has it.

<!-- library-textures -->

| Appearance | Texture | One repeat | Download | Relief | License | Note |
|---|---|---|---|---|---|---|
| Steel - Satin | [ambientCG Metal009](https://ambientcg.com/view?id=Metal009) | 500 mm (chosen) | 16.7 MB | 0.1 mm | CC0-1.0 |  |
| Aluminum - Anodized | [ambientCG Metal050C](https://ambientcg.com/view?id=Metal050C) | 500 mm (chosen) | 10.7 MB | 0.1 mm | CC0-1.0 |  |
| Brass - Polished | [ambientCG Metal048A](https://ambientcg.com/view?id=Metal048A) | 500 mm (chosen) | 6.4 MB | flat | CC0-1.0 | No brass set: a clean gold of brass's hue |
| Copper | [ambientCG Metal047A](https://ambientcg.com/view?id=Metal047A) | 500 mm (chosen) | 13.4 MB | 0.1 mm | CC0-1.0 |  |
| Iron - Cast | [ambientCG Metal052B](https://ambientcg.com/view?id=Metal052B) | 500 mm (chosen) | 10.3 MB | 0.3 mm | CC0-1.0 |  |
| Plastic - Black | [ambientCG Plastic012A](https://ambientcg.com/view?id=Plastic012A) | 500 mm (chosen) | 26.7 MB | 0.1 mm | CC0-1.0 |  |
| Rubber | [ambientCG Rubber004](https://ambientcg.com/view?id=Rubber004) | 750 mm | 30.5 MB | 0.2 mm | CC0-1.0 |  |
| Wood - Oak | [Poly Haven oak_veneer_01](https://polyhaven.com/a/oak_veneer_01) | 1830 mm | 12.6 MB | 0.2 mm | CC0-1.0 |  |
| Chrome | [ambientCG Metal049A](https://ambientcg.com/view?id=Metal049A) | 500 mm (chosen) | 7.2 MB | flat | CC0-1.0 |  |
| Gold - Polished | [ambientCG Metal034](https://ambientcg.com/view?id=Metal034) | 500 mm (chosen) | 8.8 MB | 0.05 mm | CC0-1.0 |  |
| Steel - Polished | [ambientCG Metal044A](https://ambientcg.com/view?id=Metal044A) | 500 mm (chosen) | 9.1 MB | 0.05 mm | CC0-1.0 |  |
| Wood - Walnut | [Poly Haven walnut_veneer](https://polyhaven.com/a/walnut_veneer) | 1800 mm | 14.5 MB | 0.3 mm | CC0-1.0 |  |
| Wood - Maple | [Poly Haven white_maple_veneer](https://polyhaven.com/a/white_maple_veneer) | 1000 mm | 12.0 MB | 0.15 mm | CC0-1.0 |  |
| Wood - Beech | [Poly Haven romantic_veneer](https://polyhaven.com/a/romantic_veneer) | 1000 mm | 13.5 MB | 0.15 mm | CC0-1.0 | No beech set: the closest pale, straight-grained veneer |
| Wood - Birch | [ambientCG Wood090A](https://ambientcg.com/view?id=Wood090A) | 1400 mm | 16.9 MB | 0.2 mm | CC0-1.0 | Poly Haven has no birch |
| Wood - Cedar | [Poly Haven rosewood_veneer_02](https://polyhaven.com/a/rosewood_veneer_02) | 1000 mm | 13.2 MB | 0.2 mm | CC0-1.0 | No cedar set: the closest reddish veneer |
| Wood - Cherry | [Poly Haven cherry_veneer](https://polyhaven.com/a/cherry_veneer) | 1000 mm | 12.0 MB | 0.2 mm | CC0-1.0 |  |
| Wood - Douglas Fir | [ambientCG Wood048](https://ambientcg.com/view?id=Wood048) | 800 mm | 24.4 MB | 0.5 mm | CC0-1.0 | No Douglas fir set: a flat-sawn softwood |
| Wood - Eucalyptus | [Poly Haven okoume_veneer](https://polyhaven.com/a/okoume_veneer) | 1000 mm | 14.7 MB | 0.2 mm | CC0-1.0 | No eucalyptus set: the closest pale reddish veneer |
| Wood - Pine | [ambientCG Wood096](https://ambientcg.com/view?id=Wood096) | 500 mm | 19.6 MB | 0.4 mm | CC0-1.0 | Poly Haven's pines are stained or coated |
| Wood - Teak | [Poly Haven teak_veneer](https://polyhaven.com/a/teak_veneer) | 1000 mm | 15.4 MB | 0.2 mm | CC0-1.0 |  |
| Chipboard | [ambientCG Chipboard005](https://ambientcg.com/view?id=Chipboard005) | 500 mm (chosen) | 28.1 MB | 0.5 mm | CC0-1.0 |  |
| MDF | [ambientCG Chipboard002](https://ambientcg.com/view?id=Chipboard002) | 500 mm (chosen) | 33.4 MB | 0.3 mm | CC0-1.0 | No MDF set: the finest chipboard |
| OSB | [Poly Haven oriented_strand_board](https://polyhaven.com/a/oriented_strand_board) | 2510 mm | 21.3 MB | 1 mm | CC0-1.0 |  |
| Plywood - Birch | [Poly Haven plywood](https://polyhaven.com/a/plywood) | 500 mm | 20.5 MB | 0.2 mm | CC0-1.0 |  |
| Plywood - Eucalyptus | [Poly Haven okoume_veneer](https://polyhaven.com/a/okoume_veneer) | 1000 mm | 14.7 MB | 0.2 mm | CC0-1.0 | No eucalyptus set: okoume, a plywood veneer |
| Plywood - Pine | [ambientCG Wood096](https://ambientcg.com/view?id=Wood096) | 500 mm | 19.6 MB | 0.4 mm | CC0-1.0 | Poly Haven's pines are stained or coated |
| Plywood - Spruce | [ambientCG Wood032](https://ambientcg.com/view?id=Wood032) | 800 mm (chosen) | 23.6 MB | 0.4 mm | CC0-1.0 | No spruce set: a light softwood |

*One repeat* is the size of the texture on the body. *(chosen)* means
that the source gives no size, so MitCad chose one for the material.
*Relief* is the height that the texture's displacement image stands for;
[Print Appearance](outputs.md#print-appearance-textures-as-relief-in-the-print)
offers it as its Depth. *Flat* means that the image has no relief. The
rendered view does not show the displacement image of these textures,
because their normal image already gives the same relief. A download from
ambientCG is a zip with more maps than MitCad uses; the design embeds only
the base color, normal, roughness, metalness, ambient occlusion and
displacement maps. A design with a texture from before MitCad fetched
displacement images gets the image when Print Appearance first needs it.
MitCad is not made or endorsed by Poly Haven or
ambientCG.

### The rendered view

**View › Visual Style › Rendered** shows the bodies path traced. The
rendered view uses every value of each appearance and the textures with
all their maps. It shows every body normally, also the bodies of
inactive components that the shaded view shows as ghosts. Render Image
does the same. Screenshots show the view as it is. The ghost display
and its preference are described in
[Components](components-and-assemblies.md#components).

If you enter the rendered view, MitCad sets View › Component Colors to
off. If you enable Component Colors, MitCad leaves the rendered view.

To leave the rendered view, choose Rendered again (the view returns to
the style it had before) or choose any other style in View › Visual Style
or the navigation bar: one choice shows that style, also when it is the
style the view had before.

The rendered view is not available while View › Anaglyph 3D is on (its
tooltip says so), and turning Anaglyph 3D on leaves it. Render Image
renders the normal picture also then.

**View › Render Environment** sets how the rendered view lights and
shows the design. The command is also in Visual Style and Environment.
It has these settings:

| Setting | Choices |
|---|---|
| The light | Studio, White Studio, Dark Studio, Outdoor with the height and direction of the sun, or an HDR image (`.hdr` or `.exr`) with its rotation and strength |
| Behind the bodies | The background of the view, a color or the environment itself |
| The ground | Shadows, reflections and the height of the ground |
| The film | The exposure, and Standard, Filmic or Neutral |

MitCad keeps these settings in the design and saves them with it. Each
change is a step of Undo.

### Lights

The Lights page of Render Environment adds lights of your own. A light
is a point, spot, area or sun light. MitCad keeps the lights in the
design and saves them with it. Each change is a step of Undo.

The Power of a point, spot or area light is in watts. A light of 5 W
at a distance of 300 mm gives about as much light as the key light of
the studio. The Power of a sun is in W/m².

The Size of a light makes its shadows softer as it grows. For a point
or spot light, Size is the diameter of its ball. For an area light,
Size is its width or the diameter of its disc.

Position and Direction each have three fields under their name, X, Y
and Z. The fields have no arrow buttons. Click a field or reach it with
Tab, then type a value, turn the mouse wheel over the field, or press Up
or Down to step it.

A light that *Follows the camera* has its place and direction relative
to the camera. The x axis points to the right, the y axis up and the z
axis toward you. Thus the light moves with the view.

**Aim at Face** points a light at a face:

1. Click **Aim at Face**.
2. Click a face in the view.

The light goes the Aim distance out along the normal of the face.
Then it shines at the point that you clicked. Press Esc to cancel.
**At Camera**, beside it, puts the light at the camera, shining where
the camera looks.

### Render Image

**Render Image** is in the Render workspace (the Render button at the
right of its stages, and its Output stage; see
[The Render workspace](#the-render-workspace)) and also in View › Visual
Style.
It renders the current view, or a named view, to an image file. It uses
the settings of the rendered view: the render environment, the lights
and the render device.

| Option | Choices |
|---|---|
| Size | A preset such as 1920 × 1080, or a width and a height |
| Aspect | From the view, or fixed |
| Samples | A number of samples, or a time limit |
| Denoising | Denoise the image |
| Background | A transparent background |
| Format | PNG with 8 or 16 bits per channel, JPEG, or OpenEXR |

When the aspect is fixed, the view shows the frame of the image.
PNG and JPEG images look as the rendered view does. OpenEXR keeps the
linear light of the render, without the exposure and the view
transform.

Render Image works in the background. You can continue to work. The
dialog shows the image as it refines, the samples and the time left.
**Render** is the default button. **Cancel** stops the render; Escape or
**Close** also stops a pending or running render and closes the dialog.
**Save…** writes the finished image. MitCad saves these choices with the design too.
While the image renders, the rendered view rests: it stops refining and
keeps its last picture, so that the render has the computer's render
device to itself. When the render is done or canceled, the rendered view
starts again with the view and the design as they are then. The same
holds for the Render workspace's Output stage and for the rendered frames
of Export Turntable.
Render Image and the Output stage of the Render workspace share the
newest render of the design: **Save…** in either one writes the image
that was rendered last, in whichever of the two you made it. While a
render runs, or after you cancel it, **Save…** is unavailable until the
next image is finished.

### Turntable animation

**Export Turntable…** (the type *Turntable of the view* of File ›
Export…) saves a video or a sequence of images of the camera turning
about the model, as on a turntable. To turn the view itself while you
show the design or record your screen, use View › **Turntable** instead
(its button is on the navigation bar; refer to [View and
navigation](the-window.md#view-and-navigation)). For a rendered video of the turn,
choose Style **Rendered** here: the view's own Turntable does not render
while it turns.

| Option | Choices |
|---|---|
| Save as | MP4 video, WebM video, either with its frames as PNG images too, or PNG frames only |
| File | The video file; for PNG frames only, the folder of the frames |
| Axis | The Z, Y or X axis of the design or the view's up, through the middle of the shown bodies; with a round face, a circle, an arc or an axis selected, the axis of the selection |
| Angle | 360° by default; a negative angle turns the other way |
| Frames, Frame rate, Duration | The number of frames and how many a second; a duration sets the frames for the frame rate |
| Size | The view's size, 1280 × 720, 1920 × 1080, 3840 × 2160, or a width and a height |
| Style | The view's visual style, or Rendered with the settings of Render Image; while the view is in the Rendered visual style or the Render workspace, the view's visual style renders the frames too |
| Quality | For a video: Standard (a smaller file), High (the default) or Maximum (more detail in a larger file) |
| Preview | Plays the frames once in the 3D view before you export; Esc or Stop Preview stops it |

**Preview** plays the turntable in the 3D view behind the dialog with
everything you chose: the axis, the angle, the frames at the frame rate,
what Animate plays, Turn the camera too and Framing. It shows the view's
visual style, also with Style Rendered (rendering every frame would take
as long as the export). Afterwards the view is back where it started and
the design shows as it was; nothing is saved. Press **Esc** or **Stop
Preview** to stop it early; Export and Cancel stop it too.

Components placed so far away that Fit leaves them out count neither for
the middle that the camera turns about nor for Framing **Follow the
parts**.

The turn starts from the current view. A full turn (or several) is cut
into equal steps so that the video loops smoothly: 36 frames of 360°
turn the camera 10° a frame. Any other angle ends on its last frame.
The frames of a video go into a folder named after the video, beside it
(`frame-0001.png`, `frame-0002.png`, …); for PNG frames only, the next
export proposes its folder beside the last one. In a rendered view (the
Rendered visual style or the Render workspace) the view's visual style
renders each frame through the turned camera, as Style Rendered does:
the frames never repeat the view's picture, and every frame keeps the
proportions of the size you chose. Rendered frames take as long as
Render Image takes for each of them; lower the samples in Render Image
for a quicker turntable. **Cancel** in the progress window stops the
export.

MitCad makes the video with **FFmpeg**, a free program that it does not
include: install it (from your package manager, Homebrew on a Mac, or
the FFmpeg website on Windows), or show MitCad where it is with
**Locate FFmpeg…** in the dialog. Without FFmpeg you can still save the
PNG frames. MP4 videos are H.264 where your FFmpeg has an H.264
encoder, which plays everywhere; WebM videos are VP9 or VP8. After
writing a video MitCad checks its frame count and size and says so when
they differ.

**Exploded views and motion studies.** **Animate** chooses what moves in
the frames: **Camera Turn** (the turn above), **Exploded View** or
**Motion Study**. With an exploded view or a motion study, choose which
one, and **From** and **to**: an exploded view plays from the design
assembled (0 s) to exploded (its seconds) by default, and its seconds set
the frames for the frame rate (3 seconds at 24 fps are 72 frames); a
motion study plays from its first step to its last, one frame a step, and
you can set the frames yourself. The first frame shows the start and the
last frame the end, and every frame between poses the components as the
Explode panel's or the Motion Study panel's playback shows them at that
moment. Check **Turn the camera too** to turn the camera about the axis
at the same time. **Framing** keeps **the view's camera**, or **Follow the
parts**: the camera keeps the moving parts in the frame. Before the first
frame MitCad fits the view to the parts at the start, at the end and where
each step of the exploded view ends (for a motion study every tenth
frame), and moves and zooms evenly from one of these views to the next;
where the parts in a frame between still need more room, as in an
exploded view whose steps go out and back, it zooms out smoothly around
that frame. Both styles work: Rendered frames render each pose
as Render Image does. After the export the design is shown as it was;
nothing in it changes.

### The Render workspace

The **Render** workspace is where the images of the design are made.
Choose **Render** in the workspace selector: the toolbar panel's on
Windows and Linux, in both layouts, and on a Mac the one at the toolbar's
left in the Docked layout ([Layouts](the-window.md#layouts)). There is no Render tab
among Design's tabs. Its four stages, **1 Look › 2 Light › 3 Frame ›
4 Output**, are the tabs of the toolbar while it is chosen, in the order
of the work, and
**Render** and **Cancel** are at the right of that row (beside the search
field in the toolbar panel). Choose another workspace in the selector,
Design for example, to leave it. Under the stages the actions are groups of buttons as on the
other tabs of the toolbar, each button with its name under it: the
**Live** group first, then the groups of the stage shown. Click the name
of a group (with ˅) to see all its commands in a menu; when the pointer
rests on a command's row, its tooltip shows, the same as its button's.
While the workspace is open, the Browser, the timeline and the command
panel give way to the workspace's own panels: the stage's list at the
left, the settings of what you choose in it at the right, both as tall as
there is room, and the **Shots** bar at the bottom (click a shot to look
through it). Each stage is one task with its own list and its own
settings, and choosing something in a list never takes you to another
stage. Each panel has one title: at the left the list's (**Appearances**,
**Lights**, **Shots**, **Shots to Render**), at the right what you chose
(the picked body's look, the environment or a light, a shot, the output).
Its parts are headings that you click to fold them. In the Docked layout
these panels are docks (the list at the left, the settings at the right,
the Shots bar at the bottom) that you can move as the others; they show
only while the workspace is open. The panels come back
when you choose another workspace.

The view shows the rendered view while the workspace is open. It refines
as you work, and the name of the **Live** group says how far it got, for
example *Live · 512 × 384 · 16/16*. **Pause** stops the refining; the
same button then reads **Resume** and goes on. The next button chooses
the render method from its menu: **GPU where available** or **CPU** (as
in Preferences, see [Render device](#render-device)). Once the view renders, **GPU where
available** names the device in use, for example *GPU where available
(CPU: …)* on a machine without a GPU for rendering. When you leave the workspace, the
view shows again as it did before.

**1 Look** gives the bodies their appearances. Choose what you pick in
the view with **Body**, **Face** or **Component** in the **Pick** group
and pick it: the settings at the right name it and show its
appearance. Then click an appearance in the **Appearances** library at
the left to give it that one. The library has a search field, a choice
of which appearances it lists (**In Design**: the appearances the design
uses or keeps; **Library**; **Recent**; **Favorites**), and filters such as Metal, Plastic, Paint and Glass. A right-click on an appearance adds it to
the favorites or removes it. **Paint** (in the **Look** group) gives the
chosen appearance to each body, face or component that you click;
**Pick Up** takes the appearance
of the next one that you click, and then paints with it. **Edit
Appearances…** opens the appearances themselves ([Appearances](#appearances)).

**2 Light** holds the settings of Render Environment
([The rendered view](#the-rendered-view), [Lights](#lights)) in the
workspace. The list at the left holds the **Environment** (with its kind,
for example *Studio*) and the **Lights**, each with an eye that turns it
on or off; **Add Light** in the **Light** group adds one (choose its
kind in its menu). Click the Environment or a light to show its settings
at the right, titled with its name. **Reset Environment** in the same
group gives the environment its default settings. Render Environment's own window stays for the
other tabs.

**3 Frame** chooses the camera of the image. The list at the left holds
the shots, the cameras kept for the images: **Save Shot** in the
**Frame** group saves the camera of the view as a shot, **Rename…**
under the list renames the chosen shot, **Delete** removes it, and a
click on a shot looks through it. Under the shots are the saved views;
click one to look through it. The settings at the right are the chosen
shot's camera. **Look Through** in the Frame group looks through the
chosen shot, and **Update Shot to View** gives it the camera of the view
as it is now. MitCad saves the shots with the design.

**4 Output** lists at the left what **Render** renders: *The View* or a
shot; click one to choose it. The settings at the right hold every
setting of Render Image ([Render Image](#render-image)):
the camera (the view, a shot or a saved view), the size, the aspect, the
samples, the time limit, denoising, the format, the JPEG quality, a
transparent background and the annotations. **Render** renders the image
of the chosen shot, or of the view when no shot is chosen. The image
refines in the view itself, and **Save…** writes it when it is done. For
an image of *The View*, Save… proposes the next free numbered name, such
as `Bracket-001.png` and then `Bracket-002.png`, so that you do not have
to type a name and no file is replaced.

Under the shots the list has the standard views **Front**, **Back**,
**Left**, **Right**, **Top**, **Bottom** and **Home**. Each shot and each
standard view has a check box. **Render All Shots** in the **Output**
group renders the checked rows one after the other and saves the images
into the folder that you choose (the folder of the design when you choose
none), named after the design and the shot or the view, such as
`Bracket-Front.png`. All shots are checked at first and no standard view
is, so without changes it renders every shot. A standard view is fitted
to the shown bodies; Home is the Home view of the design (or the default
view, fitted, when the design has none). Components placed so far away
that Fit leaves them out are left out here too. A file of the same name is
replaced without a question. It says how many render and wait, and lists
the results. With exactly four rows checked, **Also a 2 × 2 image**
under the list saves one more image,
`Bracket-4 views.png`: the four images in the order of the list, left to
right and top to bottom, each at the size of the image, without labels.
OpenEXR images are not combined.

Render All Shots runs in the background. Each image is rendered with its
own camera and the bodies as they were when it started, so you can turn
the view, edit the design or go to another workspace while it runs, and
the images do not change. While the Render workspace is not shown, the
status line says how far it is, for example *Render All Shots: 2 of 3
done*. **Cancel** stops it; the images that wait are not rendered. One
design renders one list at a time; there is no queue across designs.

**Ready to render** (the first part of the settings) checks the design
before an image is made: bodies that are hidden and are not in the image,
bodies without an appearance of their own, an HDR image that cannot be
found, and for Render All Shots that a row is checked and the folder. **Check Now**
in the Output group shows its findings. Render and Render
All Shots check first, and do not start when the image cannot be made.

Each change in the workspace is a step of Undo. The workspace never
changes the geometry of the design.

### Render device

The renderer runs on the CPU or on one GPU. The GPU devices are:

- CUDA on NVIDIA cards, Maxwell and newer
- HIP on AMD cards, Radeon RX 5000 series and newer
- oneAPI on Intel Arc graphics
- Metal on Apple Silicon

The Linux and Windows releases include CUDA, HIP and oneAPI. Apple
Silicon builds include Metal. Every build also renders on the CPU. MitCad
starts on a computer without such a GPU or without its driver too. Then it
lists the CPU only.

Each GPU needs the driver of its maker:

| GPU | Windows | Linux |
|---|---|---|
| NVIDIA | NVIDIA's driver | NVIDIA's own driver, which provides the library `libcuda.so.1` |
| AMD | AMD Software: Adrenalin Edition 24.9.1 or newer | AMD's ROCm HIP runtime 6.3 or newer, beside the graphics driver |
| Intel Arc | Intel's graphics driver 32.0.101.8306 or newer | Intel's compute runtime (Level Zero) 26.09 or newer |

Older AMD GPUs, such as the Radeon RX 400, RX 500 and Vega series, and
Intel's HD, UHD and Iris graphics render on the CPU. The 3D view still
draws on them through OpenGL.

Rendering on AMD and Intel GPUs is new and was not tested on such a GPU
before the release. If a GPU fails, the CPU takes over. The first render
on an Intel GPU takes longer to start, because the driver then
compiles the renderer's programs for the GPU. It keeps the result for the
next time.

**Preferences › Graphics › Render device** selects the device for the
Rendered view (**View › Visual Style › Rendered**) and for **Render
Image**. The shaded 3D view, Section Analysis and sketches do not use it,
nor the **Render worker** under it. They draw on your computer's own GPU
through OpenGL. A note under the two settings says so.

Render device is a setting of the machine, not of the design. A design moves between
machines, a GPU does not. The setting offers Automatic, the CPU and
each GPU of this machine. Automatic takes the first GPU. If there is no
GPU, Automatic takes the CPU. The Automatic item names the device it
takes, for example *Automatic (CPU: …)* or *Automatic (NVIDIA GeForce
RTX 3080 (CUDA))*. The first time Preferences opens in a session the
devices are listed while Preferences already shows; until then a GPU
chosen before reads *Looking…*.

If the list has no GPU, a note under the setting says why. The
setting's tooltip says the same. The note names the GPUs that this
MitCad renders on, and says what is missing: no such GPU was found,
their driver was not found, or the installation lacks the programs that
render on them. For example: "No GPU for rendering: this MitCad renders
on NVIDIA CUDA GPUs, but their driver was not found. Rendering uses the
CPU."

If your computer's GPU is one that this MitCad does not render on, such
as an older AMD GPU, the note names it. For example: "The Rendered view
and Render Image use the CPU: this MitCad renders on AMD HIP GPUs, but has
no programs for this computer's GPU (Radeon RX Vega M GH Graphics). The 3D
view still draws on it." You
need no other driver then. **Help › Send Feedback** adds the same to its diagnostics, in the
line that starts with "Rendered view:".

If the driver of a GPU crashes or does not answer while MitCad looks for
render devices, MitCad skips the GPUs of that kind. The other GPUs and the
CPU still render. The note under the setting then says so, for example:
"Intel oneAPI GPUs were skipped: their driver stopped while MitCad looked
for devices." An update of that driver from the maker of the GPU can help.

If you selected a device earlier and it is not there now, the setting
shows "Not found: <id>". A change of the setting restarts the worker of
the rendered view on the new device. Render Image uses the same
setting.

`mitcad-cli render` takes `--device auto|cpu|cuda|hip|oneapi|<id>`. The default is
`auto`. The command does not read the settings of the application.
`mitcad-cli render --list-devices` lists the devices.

**Preferences › Graphics › Render worker** selects the renderer program.
**Shipped** is the default. **Choose a Worker…** picks a worker that you
built yourself, for example an OptiX worker that uses the ray tracing
cores of NVIDIA RTX cards. MitCad keeps the choice, and the device list
shows the devices of that worker. If the picked worker is not there,
does not start or does not match this MitCad, the shipped worker renders
instead, and the status bar says why. MitCad does not ship OptiX. You
build an OptiX worker with the OptiX SDK that you download from NVIDIA
yourself, for your own use
([Building an OptiX worker yourself](../rendering.md#building-an-optix-worker-yourself)).

If the selected device cannot start, the CPU renders instead. This
occurs when the driver or the kernels of the device are missing, or
when the device is not there. If the device fails while it renders,
the CPU also replaces it. For example, the memory of a GPU can run
out. The CPU gets the bodies, the environment, the view and the samples
of the failed device, and renders the same view again. MitCad shows the
reason over the view: "Rendering on the CPU: NVIDIA GeForce GTX 1060
3GB (CUDA) failed (…)". Render Image and `mitcad-cli render` show the
reason as a warning.

A GPU can also denoise on the GPU. If such a GPU fails, MitCad first
tries the same GPU with denoising on the CPU. The message is then
"Denoising on the CPU: Open Image Denoise on NVIDIA GeForce RTX 3080
(CUDA) failed (…)". Only if that fails too, the CPU replaces the GPU.
The message then gives both reasons: "… failed (…), and again with
denoising on the CPU (…)". A GPU that already denoises on the CPU goes to
the CPU at once. Each of these steps occurs at most once.

Open Image Denoise denoises on the GPU when it has a module for that
GPU. On NVIDIA cards, these are the Turing cards and newer. Otherwise,
it denoises on the CPU.

MitCad does not offer several GPUs together, the CPU together with a
GPU, or OptiX.

The renderer can reach the ray tracing cores of NVIDIA RTX cards only
through NVIDIA OptiX. The license of OptiX does not fit open source
software. It permits distribution only in binary form, only for NVIDIA
hardware and only under an agreement that binds every recipient to its
terms. Open source software that anyone can download, build, change
and pass on cannot obey that. Thus MitCad does not build or ship OptiX.
NVIDIA cards render with the CUDA device, which does not use the ray
tracing cores. As a result, RTX cards render slower than they could.
