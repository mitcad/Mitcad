This is a chapter of the [MitCad user guide](../user-guide.md#contents).

## Simulation

**MitCad Simulate is experimental: its results can be wrong.** Do not size
a real part, wing or machine by them alone: check them by hand or with
another program. **New Study** and **Test Flight** say this each time, the
results' legend and the panels of numbers have a short line, and a report
and the files written for other programs start with it.

You can help to make it better:

- **Is anything hard to find or to understand?** Say where you looked for
  it, or which words you did not understand.
- **Does a study with a known answer come out right?** Solve a beam, a wing
  or a propeller whose answer you know from a handbook, a measurement or
  another program, and send both numbers.

Write either in **Help › Send Feedback** ([Feedback and error
reports](preferences-and-diagnostics.md#feedback-and-error-reports)); the
design attached to it helps the most.

The **Simulate** workspace (in the workspace selector, right after
Design) has a tab for each study type: **Static**, **Modal**,
**Buckling**, **Thermal**, **Thermal Stress**, **Nonlinear**,
**Fatigue**, **Drop Test**, **Vibration**, **Topology** and **Print Strength**, and for the flow
studies **Aircraft**, **Propeller**, **Wind Turbine**, **Fan**, **Pump** and **External Flow**. Each tab holds
everything its type
needs from start to end: **New Study** (a study of the tab's type), the
bodies' materials, the
mesh, the conditions that type takes (on Thermal the temperatures, heat
flows and convection; on the others the supports and loads), contacts,
**Solve**, the results and the report. Commands shared by the types
appear on each tab that needs them. Selecting a study in the Browser
shows its type's tab, and the study's supports, loads and contacts are
drawn in the view while the Simulate workspace is shown.

A tab's buttons are its type's own commands: next to New Study the type's
settings (**Study Settings** on Modal and Buckling, **Thermal Settings**,
**Nonlinear Settings**, **Print Settings** on Print Strength, and on
Topology **Topology Settings** in the Mesh group) or **Copy Study**
(Static, Thermal Stress); on Thermal also **Temperature**, **Convection**,
**Heat Flux** and **Temperature over Time**; on Nonlinear **Plasticity**;
on Topology **Make Body**. The rest are in the groups' menus, which open
from the group's name: on Thermal **Heat Generation** and **Radiation**,
on Static and Thermal Stress **Find Bolts** (Contacts), on Nonlinear
**Convergence** and **Load–Displacement** (Results), on Topology **Show
Shape** (Results), on Print Strength **Optimize Infill** (Study). To have
one of them as a button, right-click it in the menu and choose **Pin to
Toolbar**. In a narrow window the groups close to one button each when
they do not fit; **Check** and **Solve** always stay in sight. **Edit
Study** is in the Study group's menu; a study is usually edited from the
Browser (a double-click on its row, which first shows its type's tab). A
group of
one command has its name without the ˅: there is no menu to open. A
button is available only when its command can work: before a study most
are unavailable, and the results' buttons until the study is solved
(Convergence already while it is being solved). The
tooltip of an unavailable button says what is missing, "Results: solve
the study first". With a selection, the card offers the tab's commands that
take it, in its **Add to study** row: for a face on the Thermal tab
Temperature, Convection, Radiation and Heat Flux, on the Static tab
Fixed, Force, Pressure and Frictionless; for a body Material (and on the
Thermal tab Heat Generation and Radiation).

The Fatigue tab has only **Study** (with **Load Cycles** and **Fatigue
Settings**), **Solve** and **Results**: the rest is the static study's
([Fatigue studies](#fatigue-studies-how-long-a-part-lasts)).

The Drop Test tab has **Drop Test** beside New Study, which sets the fall or the
knock, and no loads ([Drop Test](#drop-test-what-a-fall-or-a-knock-does)).

The Vibration tab has **Shaking** and **Damping** beside New Study, and the loads
that can swing ([Vibration
studies](#vibration-studies-how-strongly-a-part-shakes)).

A flow study's tab has fewer groups: it needs no materials, supports,
loads, contacts or mesh. Its settings are beside New Study (**Propeller
Operating Point**, **Wind Turbine Operating Point**, **Fan Operating Point**, **Pump Operating Point**, **Incoming Flow** on External Flow), and it
has commands to change the design and compare the results: see [Propeller
studies](#propeller-studies-thrust-torque-and-power), [Wind turbine
studies](#wind-turbine-studies-power-from-the-wind), [Fan
studies](#fan-studies-pressure-flow-and-thrust), [Pump
studies](#pump-studies-flow-head-and-power-of-an-impeller),
[External Flow](#external-flow-the-drag-and-the-flow-around-a-part) and [Change the
design from a flow
study](#change-the-design-from-a-flow-study-and-compare-results).

A study sets up an analysis of
your bodies: where they are held, what loads them and what they are made
of. MitCad's own solver then computes how far the bodies move and how
much they are stressed. A setup is a **study**. A design can hold several
studies, each in the Browser's **Simulation Studies** folder with its
supports and loads under it.

A study is a **linear static analysis**: the loads are applied slowly
and stay, the bodies move little, and the material stays elastic. The
results are reliable while the stresses stay well below the material's
yield strength and the displacements stay small compared with the
bodies. Natural frequencies and buckling are studies of their own (see
[Natural frequencies and buckling](#natural-frequencies-and-buckling)). A
study can also find the bodies' temperatures, or the stresses of their
expansion when heated: see [Thermal and thermal stress
studies](#thermal-and-thermal-stress-studies). Bodies that touch can
separate and slide on each other, and bolts can be tightened before the
loads: see [Contacts that open and slide, and bolts](#contacts-that-open-and-slide-and-bolts).
Large motion and plastic flow are a nonlinear study's: see [Nonlinear
studies: large displacements and
yielding](#nonlinear-studies-large-displacements-and-yielding).

### Set up a study

1. In the Simulate workspace, on the Static tab, click **New Study**
   (Study group). Pick the
   bodies to analyze, in the view or by their rows in the Browser, or none
   for every shown body, and click OK. When the tab has a study already, the
   new one starts with the same bodies. The study is of the tab's type; its name is offered as the type and the next free
   number (Static1, Static2; Thermal1 on the Thermal tab), which you can
   change.
2. Hold the bodies with supports (Supports group): pick faces, edges or
   vertices first, or in the panel, and click OK. The view shows the support
   as you pick, before OK, and so it does a load with its arrows. Leave
   **Name** empty to take the name shown in it.
   - **Fixed** holds them in place. If you give it a key in Tools › Keyboard
     Shortcuts, the key works in the Design workspace too: MitCad shows the
     tab of the current study (the one you chose last, or else the design's
     last study) and starts Fixed for it. Where Fixed is unavailable, with no
     study or with one that takes no supports, the key does nothing.
   - **Frictionless** holds faces along their normal and lets them slide
     along the face. Use it on a symmetry plane when you model half a
     part; not for its natural frequencies and buckling, whose lowest mode
     is often one that sways across the plane. The faces cannot lift off:
     the support pulls as well as it pushes.
   - **Displacement** moves them by a distance along X, Y or Z; tick the
     directions it sets.
   - **Pin** holds a hole's or a shaft's cylindrical faces about their
     axis: radially, around the axis and along it, each as you tick. It
     holds the whole hole, so it also pulls where a real pin would come
     loose. The stresses beside the hole are then too low, often by half:
     to see them, model the pin as a body with a **Separating** contact, or
     load the hole with a **Bearing Load** and hold the part elsewhere.
   - **Elastic Support** rests faces on something that gives, such as
     rubber feet or soil
     ([below](#elastic-supports-point-masses-liquids-and-loads-on-an-area)).
3. Load them (Loads group):
   - **Force**: a total force in newtons along X, Y and Z, spread over
     the faces by their area, over edges by their length, or equally over
     vertices.
   - **Pressure**: megapascals (N/mm²) on faces, positive pushing into
     the body.
   - **Gravity**: the bodies' weight from their materials' densities, in
     a direction; 9806.65 mm/s² is the standard gravity. One that a command
     gave along no axis shows the direction **Custom**, which keeps it.
   - **Moment**: a moment in N·mm about an axis, spread over faces.
   - **Remote Load**: a force and a moment acting at a point you type,
     for example a lever's end, carried onto the faces.
   - **Bearing Load**: a shaft's force on a hole's cylindrical face,
     pressing on the half it faces. Pick the whole hole: a part of it that
     cannot carry the force without a push to the side is refused.
   - **Rotation**: the bodies turning about an axis you pick, at a speed in
     revolutions per minute: their centrifugal force. The materials need a
     density. An arrow in the view turns the way the bodies do.
   - **Aircraft Load**: what the air does to a wing, a tailplane or a fin in a
     flight of an aircraft study
     ([The wing's strength](#aircraft-how-a-model-aircraft-flies)).
   - **Point Mass**: the mass of a part you did not model
     ([below](#elastic-supports-point-masses-liquids-and-loads-on-an-area)).

   A force's **Direction** says how it points:
   - **Along X, Y, Z**: you type its three parts.
   - **Normal to Face**: straight into the flat faces you picked, with one
     size. Flat faces that look different ways, and curved faces, have no
     one direction: use a pressure on them.
   - **Along Axis or Edge**: along a straight edge, an axis, a cylindrical
     face's axis or a flat face's normal, with one size.

   **Flip** turns the last two the other way. They follow the design: when
   you change the slope of the face, the force turns with it, and the
   results are out of date. When the edge or face is gone, Check says so. A
   remote load and a bearing load have the same choice, without Normal to
   Face; a bearing load's direction must run straight across its axis.

   A force along X, Y, Z, a remote load, a bearing load, gravity and a
   Displacement support take a **Coordinate System**: their X, Y and Z are then along
   the axes of a Coordinate System of the design, or of a component where
   it is placed, instead of the design's (a remote load's point too). The
   load follows the coordinate system when you move or turn it; the results
   are then out of date. A pressure, a moment about an axis and the other
   supports take none: their directions come from the faces and axes you
   pick.

   Pin, Moment and Bearing Load turn about an **Axis**: pick a
   cylindrical face, a construction axis or a circular edge, or leave it
   empty to take the first face's axis. A Rotation has an axis too. The axis
   follows what you picked when the design changes. In a study made before
   MitCad kept the pick, the axis stays where it was: Check says so of a
   Rotation, and of a Pin or Bearing Load that has left its faces' axis; edit
   it and pick the axis again.
4. Give the bodies a material with elastic values (Materials group,
   **Study Material**). The analysis needs a material's Young's modulus
   and Poisson's ratio; its yield strength gives the safety factor. The
   bodies' own materials are used unless the study sets another. MitCad's
   built-in materials have the values of their entry in the bundled
   material dataset; a material you create yourself needs them added in
   Manage › Materials.

   A body's own material is the one the **Material** tool gives it in
   Design; a study uses it unless you give the body another one for
   that study. Study Material's first choice is **Body's own** with the
   material's name, and it is the default for bodies that have no
   override; any other material is the study's override, used by this
   study only: the panel says so, the body's own material stays as it
   is, and under the study in the Browser each body's row shows the
   material the study uses, an override marked "(study's own)". Choosing
   Body's own again removes the override (also **Use Body's Own
   Material** on that row). When the body's own material lacks a value
   the study needs, the panel says which one, and Check reports it; a
   body without a material of its own is offered the first material that
   has the values.
5. Click **Check** (Solve group). It says what keeps the study from being
   solved, in words, for example *body Body1: Young's modulus not given
   for Steel* or *support Wall: face F9:top is on none of the study's
   bodies*, or that the study is ready. A study that is not ready has a
   warning badge on its Browser row; its tooltip lists the problems.

The numbers are only as good as the material's values, and two kinds of
material need care:

- **Wood** is calculated as equally stiff in every direction, with its
  stiffness along the grain. Across the grain wood is 6 to 20 times softer,
  so a shelf or bracket loaded across its grain bends that much more than
  the study shows. It also expands 10 to 18 times more across the grain when
  it warms. **Check**, the Results panel and the report say so when a body
  is of wood or a wood panel; a member calculated as a beam bends along its
  grain and needs no such note. The Poisson's ratio of MitCad's woods, 0.33,
  is an assumption that suits this calculation, not a measured value.
- **Nylon** softens as it takes up moisture from the air. MitCad's values are
  those of nylon in room air (about 50 % humidity). A part fresh from the
  printer or a dryer is about three times stiffer and twice as strong, and a
  wet one is softer still.

A study takes each body where the assembly places it: a body of a
component is meshed, loaded, searched for contacts and bolts, and shown
with its results where its occurrence is, however far the component was
moved from its own origin. Moving an occurrence makes the study's results
out of date.

When a component is placed more than once, for example the same screw in
several holes, pick its body in each placement you want to study: **New
Study** and **Edit Study** keep the placement you picked it in, and each
placement is a body of the study of its own, named with its placement
(`Body1 in Screw:2`). **Find Bolts** then finds a bolt in each placement,
each with its own section. A body you did not pick (with no body picked,
New Study takes every shown body) is taken in its component's first
placement.

A few settings belong to the body itself, and so apply to it in every
placement the study has it in: its study material, a plastic body of a
nonlinear study, a beam or shell idealization, and a heat generation. A
face, edge or vertex has the same name in every placement, so a support,
a load or a thermal condition that names one of them applies to it in each
placement, and a force or moment is shared among them; **Check** says so in
a note, and the study still solves. A bolt connector is one bolt, so Check
refuses one on such a body: model its bolts as bodies instead. Contacts are
found and tied for each placement where its faces touch the others.

A study keeps its faces, edges and vertices by their names, so it follows
your design when you change it. When a face it names is gone, Check says
so; edit the support or load and pick the face again.

To change a support or load, double-click its row in the Browser, or use
**Edit** in its menu. **Delete** in its menu removes it; Undo brings it
back. **Edit Study** (Study group's menu, or a double-click on the
study's row) changes the study's name and bodies; its type stays (another
type is a new study, made on that type's tab). A body you take off the
study takes its own settings with it, such as its study material, its mesh
size, its plasticity or its bolt: the panel lists them under Bodies before you
press OK, and Undo brings the body and its settings back. **Copy Study** (a button
on Static and Thermal Stress, else in the Study group's menu) adds a
study with the current one's type, settings, materials, supports, loads, contacts and probes, named "… Copy", without
its mesh and results: change what you want to compare and solve it.

### Load cases

Without load cases every load of a study acts at the same time. A **load
case** is a set of the loads, each with a factor, that has results of its
own: the working load, and 1.5 times it without the wind, are two load cases
of one study and one mesh.

**Load Cases** (Loads group's menu, once the study has a load) shows one load
case at a time. **New Load Case** adds one with every load at the factor 1;
give it a **Name**, clear the box of a load that is not in it, and type the
others' **Factor**. **Load Case** at the top changes between them, and
**Remove Load Case** takes the shown one away. OK keeps them all at once.

- In the Browser the load cases are under the study's loads, each with its
  loads and factors (*Limit: Force1 × 1.5*). Double-click one to change it.
- A load you add when the study has load cases asks for its **Load Case**: all
  of them, or one. Check names a load that is in none, since nothing uses it.
- When you rename or delete a load, the load cases follow.
- The factor multiplies the load's force. A **Rotation**'s force grows with
  the square of its speed: for 20 % more speed type 1.44, not 1.2.
- Solve solves every load case; choose the one to look at in Results.

### Elastic supports, point masses, liquids and loads on an area

**Elastic Support** (the Supports group's menu) rests faces on something
that gives: rubber feet, soil, a soft mount. Pick the faces and type the
**Stiffness**:

- **Stiffness Of**: with **All Faces Together** it is the force that
  presses them all in by one unit of length (N/mm; in an inch design
  lbf/in). With **Per Area** it is that force on each unit of area (N/mm³,
  lbf/in³), as a soil's bedding is given.
- **Gives**: **Along the Normal** lets the faces slide sideways, so other
  supports must hold the body there. **In Every Direction** holds it
  sideways as stiffly too, and is then enough alone.

The stiffness is that of pressing every point in along its own normal. In a
hole with **Along the Normal** it is only half as much against moving the
part sideways, and so it is in a half cradle and a 45° V block: type twice
the stiffness your bushing has sideways.

The results list its reaction as another support's. An elastic support both
pushes and pulls: it does not let the body lift off.

**Point Mass** (the Loads group's menu) stands for a part you did not
model, such as a motor or a battery. Pick the faces it is fastened to, type
its **Mass**, and give its center of mass: pick a vertex or a point for
**Center**, or type the point. It does three things and adds no stiffness:

- it weighs under **Gravity**;
- it pulls outward under a **Rotation** load;
- it vibrates with the body in a modal study, which lowers the frequencies.

Turn on **Own Inertia** when the part is large, and type its moments of
inertia about its own center. The mass is there in every load case, so it
is not chosen in the load cases. Without gravity and rotation it pulls
nothing in a static study, and Check says so.

**A liquid** (the **Pressure** panel): choose **Liquid** as the
**Distribution**, and the pressure grows with the depth below the liquid's
surface. The liquid presses nothing above its surface.

- **Density**: empty is water's.
- **Surface At**: pick a flat face or a plane the liquid's surface lies in,
  or choose **Height** and type how high it is above the design's origin.
  The surface must be square to gravity: to the study's Gravity load, or
  straight down along Z without one. The liquid presses by the first Gravity
  load at its full size. A second one, such as braking, and a load case's
  factor do not change it; Check says so.
- **Pressure on the Surface**: the gas pressure in a closed tank. It presses
  on all the faces you pick, above the liquid too, so pick the lid and the
  whole walls. 0 is an open tank.

**A load on a part of a face**: to load only a part of a face, such as the
spot a foot stands on, draw its outline as a sketch on that face. In the
**Force** or **Pressure** panel, click **Area** and pick the sketch's
profile. You need not pick the face too. The whole force acts inside the
profile, whatever the mesh, and the mesh is made finer there. The area is
hatched in the view. It follows the sketch when you change it; the results
are then out of date. Profiles of one load must be in one sketch, and Check
tells you when the sketch does not lie on a flat face of the study's bodies.
When the sketch goes because you replace its component with a link or discard
the component's history, the load keeps the outline the sketch had and acts
on the same part of the face. The panel says so under **Area**: pick other
profiles to replace the outline, or select **Clear Area** to load the whole
faces.

Where they can be used:

| | Solid bodies | Beams and shells | Topology Optimization and Optimize Infill |
|---|---|---|---|
| Elastic Support | yes | no | no |
| Point Mass | yes | yes | no |
| Liquid | yes | no | yes |
| Area | yes | no | yes |

Where one cannot be used, the study says which support or load it is and
why; it is never left out of the solve silently.

### Contacts between bodies

A study of several bodies, an assembly, needs its bodies joined where they
touch. When you make such a study, MitCad finds the faces of different
bodies that touch, or lie within the study's contact tolerance (0.1 mm by
default) of each other, and lists them as **contacts** under the study in
the Browser, one per pair of bodies. A contact is **bonded**: the two
bodies move together there, as if glued. Bodies that only meet along an
edge or at a point are not in contact.

- **Find Contacts** in the study's menu finds them again after you changed
  the design. Contacts you suppressed stay suppressed.
- **Suppress** (or **Unsuppress**) in a contact's menu leaves it out of the
  solve (its row turns gray), and back in; **Delete** removes it until
  contacts are found again.
- A body that is held only by its contact with a held body needs no
  support of its own. When bodies joined by contacts can still move
  together, Check names them together ("body Bracket (bonded to Plate) can
  move along Y").
- The two bodies' meshes need not match where they touch: a bonded
  contact joins them over the whole touching area, so a uniform stress
  passes from one body into the other unchanged.
- In a thermal study the contacts carry the heat between the bodies
  ([Thermal and thermal stress studies](#thermal-and-thermal-stress-studies)).

### Contacts that open and slide, and bolts

A bonded contact never lets go. Real parts resting on each other can lift
off, and slide when pushed hard enough. Give a contact another **Type** in
the **Contact** panel (Contacts group; double-click a contact's row in the
Browser to open it):

- **Separating**: the faces press on each other or come apart, but they do
  not slide while they touch (a rough joint).
- **Frictionless**: the faces press, come apart and slide freely. A body
  held only by frictionless contacts needs a support that keeps it from
  sliding away.
- **Friction**: the faces stick until the sideways force reaches the
  **Coefficient of Friction** times the pressing force, then slide (0.2 by
  default; about 0.15 for dry steel on steel, 0.1 for oiled faces).

The Contact panel also adds a contact by hand: pick the faces of one body
as **First Side** and the faces of the other as **Second Side**. Faces that
are apart by less than the contact's **Tolerance** at the start can come
into contact; small overlaps are pushed apart.

**A body that touches itself.** In a nonlinear study a body can bend, fold or
be squeezed until its own faces meet, as a lattice, a spring or a bellows
does. Open **Contact** and choose **Body touching itself** under **Sides**,
then pick the **Body**; you need no second body and no faces. In a study of
one body this is chosen already, with the body picked. All its outer faces
count, also those that a later change of the design adds. If only a part of
the body can meet itself, pick those faces instead of the body: the solve is
quicker then. Its **Type** is Frictionless unless you choose Friction or
Separating; a body cannot be bonded to itself.

MitCad looks for the touching places anew as the body moves, and leaves out
parts of the surface that are neighbors anyway. In a crease that folds shut,
such as the corner between two struts of a lattice, the surface can therefore
pass a little into itself, by a part of an element's size, and the pressure in
the crease itself is missing. Smaller elements there make that strip narrower.
Such a contact needs **Large
Displacements** in **Nonlinear Settings**, and Check says so when they are off.
In **Results**, **Contact pressure** shows where and how hard the body presses
on itself, and **Contact status** where it touches, at every load step of the
**Load (%)** slider, also while the study is still solving. Find Contacts does
not look for these contacts.

**Bolt Preload** (Contacts group) tightens a bolt before the loads act:

- **Bolt body**: a bolt modeled as a body of the study. MitCad cuts it
  across the middle of its shank (its longest round face) and pulls the two
  halves together. A BUILD library fastener or another modeled bolt is
  found by its round shank; one without a plain round part (threaded all
  along, for example) needs its section given through the model's
  commands, and Check says so.
- **Connector**: a bolt that is not modeled. Pick the hole's wall in the part
  under the head as **Head Faces** and in the part at the nut as **Nut
  Faces**, and give the bolt's **Diameter**; it acts as a bar between them.
  The head and the nut then press on a ring around the hole's outer ends, one
  and a half diameters across, and the bolt is as long as the parts are thick
  there. In a countersink the head presses on the countersink. A blind hole
  takes the force on its wall, as a thread does. The mesh is made finer round
  the hole's open ends, unless you give the wall a local size. You can
  pick faces instead, such as a ring split off under a washer: they are
  pressed evenly all over. A plate's whole side is far too large: the bolt
  then acts in the side's middle and hardly feels the loads, so Check says so
  and refuses two bolts on one face. The head, the nut and the thread count as
  rigid, so a preload given as a shortening comes out somewhat high. Its
  **Material** is bolt steel (210 000 MPa) unless you choose another one of
  the design: a bolt softer than its parts takes less of the load, a stiffer
  one more, so choose it when the bolt is not steel. In a thermal stress study
  the bolt grows with the heat of its two ends (bolt steel 12 µm per meter and
  °C), so a joint of steel warmed evenly keeps its preload, and one of
  aluminum parts tightens.
- **Preload**: the bolt's **Force** (its tension after tightening), or its
  **Shortening** (how much it is turned shorter).

**Find Bolts** (in the Contacts group's menu, or a study's menu in the
Browser) finds the bolts for you. A body of the study is proposed as a bolt
when it passes through holes in two other bodies of the study (the parts it
clamps; a nut or a threaded part counts as one of them) and it is either

- a fastener inserted from a library whose size gives its diameter and
  length (an ISO 4762 M5x20 screw: M5x20), or
- a body with a modeled thread (a cosmetic thread is not enough). The
  thread may have been made before its body was joined to another, as a
  threaded shank to its head, or before the body was copied.

Each found bolt becomes a **Bolt body** named Bolt1, Bolt2 and so on, cut
across its shank in the middle of the part under its head, with a proposed
**Force**: what a bolt of property class 8.8 carries when tightened to 70 %
of its yield strength (6354 N for M5, 16401 N for M8). That is a starting
value; give your bolt's own class and tightening. Hovering over the row in
the Browser shows the size it was found with. A library fastener has a
plain shank instead of a thread, so in its thread the real stress is higher
than the colors show, by 28 to 43 % for M3 to M24; Check gives the figure
for each bolt. Keep a found bolt, change its preload in the Bolt Preload
panel, suppress it, or delete it, as with a contact.
Find Bolts again after changing the design: the found bolts follow it,
keeping the names and preloads you gave them; bolts you added yourself
stay as they are, and their bodies are not proposed again.

Contacts between the bolted parts are found bonded; make them
**Separating** or **Friction** so that the preload can press the parts
together and the joint can open under load. A screw from a library is
taken where it is inserted in the assembly, as the study does with every
body.

A study with bolts is solved in two steps: first the **Preload** (the bolts
tightened, nothing else), then each load case with the bolts locked, so a
bolt's force grows only by its share of the load until the joint opens. A
study with contacts that open or with friction is solved in **Load Steps**
(in the Contact panel; Automatic: 1, or 4 with friction): more steps help
when the solve says the contacts did not settle.

Results then offer **Contact pressure**, **Contact gap** (negative: the
faces overlap a little), **Sliding distance** and **Contact status** (0
open, 1 sticking, 2 sliding). The study's results on the command line
(`simulation_results`) also give each contact's normal and friction force
and each bolt's force.

These contacts assume that the faces slide much less than an element's
size along each other, and that the bodies move little, as in the rest of
the analysis; a [nonlinear
study](#rubber-and-tpu-seals-feet-and-grips)'s may slide as far as they
need. The contact pressure is accurate within a few percent where
the mesh is fine near the contact: refine the mesh there to see it settle.

### Mesh settings

The analysis cuts the bodies into small tetrahedra, the **mesh**. Smaller
elements give more accurate results and take longer. **Mesh Settings**
(Mesh group) sets:

- **Element Size**: the largest element. Empty: a twentieth of each
  body's size.
- **Elements per 90°**: how finely curved faces are followed (4 by
  default). No element is smaller than a fiftieth of the element size, so
  a very small fillet or hole on a large body can get fewer: Results warns
  then. Give such a face a local size when its stress matters.
- **Growth Rate**: how fast elements may grow from small to large (1.3).
- **Refine Until Settled** (static and thermal stress studies): Solve solves, makes a finer
  mesh and solves again until the result you watch changes less than
  **Settled Within** (2 % by default) between two solves, or **Most
  Solves** (5) have run. **Refine** makes every element smaller
  (**Everywhere**) or only those where the estimated error is large
  (**Where the error is large**, fewer elements for the same accuracy).
  **Watch** is the largest von Mises stress or the largest displacement.
  The Results panel then lists each mesh with its value and says whether
  it settled.
  - Every load case must settle. The list is of the one that changed the
    most, which it names.
  - **Everywhere** counts a stress as settled only when the elements round
    its place did become smaller.
  - Settled says that the value hardly changed from one mesh to the next,
    not that it is exact: the panel also gives about how much still finer
    meshes would change it.
  - When a finer mesh cannot be solved, for example for lack of memory, the
    results are those of the last one that was, and the panel says why.

Solve makes the mesh: each body on its own, curved faces followed by the
elements' curved edges. Elements are also made smaller along curved faces
and short edges, and next to them; a flat thin wall gets no smaller ones, often a
single element through its thickness. That is enough for its bending where
the elements are at most about 8 times as long as the wall is thick; longer
ones bend too stiffly, so use a smaller Element Size for thin sheet. It is not
enough for a [temperature that curves](#thermal-and-thermal-stress-studies)
through the wall. A body whose surface cannot be meshed (it is not
closed, or crosses itself) is named with the reason, and the study cannot
be solved until the body is repaired or left out of the study; the other
bodies are meshed all the same. The results' brief (in
`simulation_results`) tells how good each body's mesh is: its volume
against the body's, how far its nodes on the faces are from the faces,
and the shape of its elements. Results warns when a mesh's volume is more
than 1 % off the body's, when it left out a face or when it ran out of
elements before it was as fine as its sizes ask. It also warns when a body's
largest stress is read at an element that is nearly flat: the stress may
then read too high and the safety factor too low. Give the faces there a
local size.

**Local sizes.** Pick faces, edges or vertices in **Local Size On** and
type a **Local Size**: the mesh is that fine there, and grows to the
element size away from them (a fillet that carries a load, a hole's
edge). The panel lists the local sizes the study keeps; **Clear Local
Sizes** takes them off. Each OK adds the picked ones to those kept.
Pick a whole body instead to give it an element size of its own: the
body is meshed with the Local Size in place of the Element Size, finer or
coarser (a small part beside a large frame), and local sizes on its
faces, edges and vertices still apply.

Under the sizes the panel says about **how many elements** they give, before
anything is meshed; it counts again when you change a size. When solving so
many would need more memory than the solver may use, it says so: use a larger
element size, with a local size where the stress is high.

**Generate Mesh** (Mesh group's menu) makes the mesh without solving, and
opens Show Mesh on it. The study needs no supports or loads yet. **Solve**
then uses this mesh as it is, unless you changed a body, a mesh size or the
area of a load. A fine mesh takes minutes. The status line shows which body is
being meshed and what is done to it, and for a mesh of more than 500,000
elements about how many it will have. **Cancel Solve** stops it; a larger
element size makes a smaller mesh.

**Show Mesh** (Mesh group's menu) shows the study's mesh, generated or
solved, on the bodies, the element edges drawn over it. **Color by Quality** colors
each element by its shape, from blue (a flat, poor element) to violet (a
regular tetrahedron); the quality is the *radius ratio*, three times the
inscribed sphere's radius over the circumscribed one's, 1 for a regular
tetrahedron. The **Worst Elements** (10 by default) are marked in the view
with their quality and listed in the panel with their angles, after each
body's numbers: its elements, the angles between their faces, its volume
against the body's, how long it took to mesh and any face the mesh left out. A few poor elements in
a corner are harmless; many, or poor elements where the stress is high,
call for a smaller element size there (a local size). OK keeps the mesh in
the view. While it is shown, the command is **Hide Mesh** and takes it off
again.

### Solve and read the results

**Solve** (Solve group) meshes the bodies and solves the study. You can
go on modeling while it runs: the status line shows how far it is
(the body being meshed, then the solver's stages; the step and the
iteration where a study is solved in steps), and **Cancel Solve** stops it.
While a nonlinear study solves you can also open **Convergence** (Results
group): it lists what the solve has done so far
([Nonlinear studies](#nonlinear-studies-large-displacements-and-yielding)).
When you change the design meanwhile, the
results that arrive are marked out of date. The results are kept in the project's cache (`.mitcad/cache/simulation`), or
in your user cache folder for a design outside a project, not in the
design file. A study solved before with the same design, materials and
setup is shown again from the cache when you open the design again. A new
study, or a copy of one, has no results until you choose Solve, also when it has
the name of a study you deleted; Solve then takes them from the cache if the
same setup was solved before. Undo brings a deleted study back with its results. When you change the
design, the study or a material, the results are marked out of date.

A new name does not change what is solved: a renamed study keeps its
results, and Solve on a copy that you have not changed takes them from the
cache. After an update of MitCad, the results of a study can be out of date
once; choose Solve to calculate them again.

**Stopping a solve.** While a study is solved or meshed, its **Solve**
button is **Cancel**, in the same place: it stops the solve (while a
parameter range is solved, the range); on another study's tab Solve is off, and its
tooltip names the study being solved. You can also stop it from any
workspace with **Cancel** beside the progress, or with **Cancel Solve** in
the study's menu in the Browser, whose row marks the study while it is
solved. The status line then says *Canceling …* at once, and the solve
stops within about two seconds; a direct solver's factorisation first
runs to its end, which the text says. When it has stopped, it says what is
kept: an external flow, a topology optimization, a thermal study over time and an
infill optimization keep what they have solved so far; any other study
keeps nothing of the stopped solve, and its earlier results stay. Closing
the design or MitCad while a study is solved stops the solve too.

The solver picks its method by the memory it has: the direct solver (a
sparse factorisation that solves every load case at once) when its
factor fits and takes at most 2 GiB, which it knows before it starts, and otherwise the
iterative solver, which needs far less memory and may take longer. A
model too large for both is refused, with the memory it would need:
a larger **Element Size** in Mesh Settings needs less. The solver may
use half of the memory your computer has free, so closing other programs
helps too.
Modal and buckling studies always use the direct solver. It calculates a
large model on up to eight processor cores. Cancel Solve stops it within its
factorisation, which on a very large model may take a moment.

On a computer with a GPU, the iterative solver runs a large model (from
about 200 000 unknowns) on the GPU, with the same accuracy as on the CPU:
the GPU iterates in single precision and the CPU checks and corrects the
result in double precision until it meets the same tolerance. Smaller
models, the direct solver and the meshing run on the CPU. So does a model
too large for the GPU's memory; a GPU without memory of its own uses the
computer's, which must then hold the model twice. To keep
simulation off the GPU, turn off **Use the GPU for large simulations**
in Preferences › Graphics. If the GPU stops while solving, the
solve stops with that message; turning the preference off solves the
model on the CPU. A model that does not fit in the GPU's free memory is
solved on the CPU instead, which takes longer: the message after the
solve, **Results** and **Show Mesh** say so.
Which one solved a study is in **Show Mesh**'s note
(*Solved on CPU by the direct solver, 52 317 unknowns*, or the GPU's
name with its graphics interface, such as *… (Vulkan)*, *… (Metal)* or
*… (DX12)*) and in the report's mesh paragraph.

**Results** (Results group) shows a result in color on the bodies: the
von Mises stress, the displacement or one of its components, the largest
or smallest principal stress, or the Tresca stress, for a load case. The
colors run from blue (the lowest value) through teal to violet (the
highest), the same colors on the bodies as in the legend, with the bodies'
sharp edges drawn; a legend card in the view's lower left corner (right of
the Browser's rows when they reach that far down) and the panel say which
values those are. **Palette** chooses other colors: **Traffic Palette**
(green, yellow, orange, red), **Rainbow Palette** (blue, cyan, green, yellow,
red), **Purple to Yellow Palette** (the colors known as Viridis, lighter at
every step, so that they read in gray and with a color vision deficiency too),
or **Thermal**, dark to bright as a thermal camera shows heat. With the Traffic
Palette, red marks where to look: the highest
stress, but the lowest safety factor. A displacement along an axis (X, Y or
Z), a stress component or a principal stress has a sign, which tells only the
direction, or tension from compression. For these, the Traffic Palette goes by the
magnitude, the value without its sign: green is zero and red the
largest value either way, so that a face pressed down by 0.75 mm is red and one
that hardly moves is green. The legend's title then says *(magnitude)*;
**Min and Max**, the probes and the report's value table keep the signs, and so
do the values you type in **Iso-Surfaces**. The other palettes always run from
the lowest value to the highest. Red is only the end of the values shown,
not a warning that the part fails. The legend and the report's pictures
use the same palette. **Orientation** lays the legend's color bar
**Horizontal**, or stands it up (**Vertical**) with the highest value at the
top and round values beside it, each where it is on the bar. The card of a
vertical bar names the result, the load case and the study on lines of their own.
Drag it with the left mouse button to where you want it: it stays there while the
design is open, clear of the panels. A study without load cases of its own shows
*Load case 1*, all its loads together; this is not the study's name. **Deformation** shows the
bodies moved by the displacement: exaggerated so that the shape is easy
to see (the panel says by how much), at its actual size, **Times N** (N
times the actual displacements, the number you type in **Times**), or not
moved; **Undeformed Outline** draws the bodies' edges dashed where they
are at rest. OK keeps the colors in the view.

Three commands in the Results group change what the view shows without opening
the panel. A right-click in the view offers them too, and Tools › Keyboard
Shortcuts gives each a key of your own:

- **Hide Results** takes the results off the view, and the study's supports and
  loads with them. It is then **Show Results**, which brings the same picture back.
- **Mesh Edges** draws the edges of the mesh's elements over the results. A check
  mark shows that they are on.
- **Supports and Loads** draws the study's supports and loads over the results or
  over the mesh of Show Mesh. With no results shown, it shows them on the
  bodies, or hides them. While you add or change a support or a load, they are
  always shown. A thermal study has no supports and loads to show.

The view shows one study's results at a time, and the Browser says
which: every study under Simulation Studies has an eye, and the eye of
the study whose results are shown is on. Click a study's eye to show its
results: the study becomes the current one, its type's tab opens in the
Simulate workspace (outside the workspace you stay where you are), and
any other study's results leave the view. Click it again, or **Hide
Results**, to take them off. Once results are on they stay on as you
move between the Simulate tabs: each tab shows its study's results, a
study that has not been solved shows none, and going back shows the
first study's results again, with the result, load case, deformation and
legend you chose for that study last. An open Results or Show Mesh panel
closes as Cancel when you change the tab. The eye of a study without
results shows its mesh when you have generated one, also while the study
is being solved; with no mesh either, it says that there are no results
yet. After you open a design again, a study whose
results are still in the results cache shows them from its eye without a
new solve.

Besides the von Mises stress and the displacement, **Result** offers each
stress component (XX, YY, ZZ and the shear stresses XY, YZ, ZX), the
principal stresses (largest, middle, smallest), the strains (the
equivalent strain and each component, the shear ones as engineering
shear strains) and the **Safety factor** (each body's yield strength over
its von Mises stress, shown up to 100) where the study has them. **Range**
is Automatic (the shown values' lowest to highest) or Fixed (the
**Lowest** and **Highest** you type, in the legend's unit: values beyond
them take the end colors), so that two results can be compared on the
same colors. Where the Traffic Palette goes by the magnitude, a Fixed range is
the magnitudes between the two: -50 to 20 MPa colors 0 to 50 MPa, and -50 to
-10 MPa colors 10 to 50 MPa; **Bands** turns the smooth colors into that many flat bands
(up to 64; 0: smooth). **Iso-Surfaces** draws surfaces inside the bodies where the
shown result has the values you type, separated by semicolons (at most
eight), each in its value's color. **Beside** shows another load case of
the study, or another study, next to this one on the same colors and
deformation scale.

**Reactions** in the panel are what the supports hold back with in the shown
load case: each support's force and moment along X, Y and Z, their sum, and
the sum of the loads. The two sums are equal and opposite when the study is in
balance. The moments are about the design's origin. Point at a support's line
to see its faces marked in the view.

**Min and Max** (on by default) marks where the lowest and the highest
value are, each with its value. The colors are those of the surface, and
some values are larger inside the bodies: the stress under a small loaded
spot or a ball, the temperature of a body heated from within. When the
highest value (for a safety factor the lowest) is not on what is shown,
the legend and the panel say how much it is, and a mark shows where: use
**Section** to see it. **Animate** moves the bodies from their
rest to the deformed shape and back, to show how they bend (a mode shape
swings to both sides). The marks are away while it moves.

Three more can be drawn over the colors, and all move with the deformed
bodies:

- **Supports and Loads**: the study's supports and the shown load case's loads.
- **Mesh Edges**: the edges of the mesh's elements, as Show Mesh draws them.
- **Grid**: lines spaced evenly on the bodies before they deform, **Grid Size**
  apart. Where the lines bend or their distances change, the bodies do.

MitCad keeps these choices and the palette for each study while the design
is open.

**Probes** read the value at a point: while the Results panel is open,
click the bodies where you want a value; each click adds a probe (P1, P2,
…), labeled in the view with the shown result's value there and listed in
the panel. OK keeps the probes with the study: they are labeled whenever
the results are shown, follow the result and load case you choose, and
are listed by name in the report. Changing the probes keeps the results
current. **Clear Probes** takes the kept ones off.

**Reading under the pointer.** Move the pointer over a structural study's results,
without a click: the nearest node of the element in front is marked, and a card
beside it has its von Mises stress, equivalent strain and displacement, and the
shown result when that is another one, such as a stress component. The values are
those of the shown load case, in the legend's units, and do not depend on
**Deformation**. The reading goes when the pointer leaves the bodies, when you
turn the view and when you show something else. It keeps nothing: use **Probes**
for a value that stays. Beams and shells have no strain in the card, and there is no
reading while **Animate** moves the bodies.

**Averaged and unaveraged.** The solver works out stress and strain in each element by
itself, so the elements that meet at a node give it different values.
**Averaging**, under Result, chooses what is shown:

- **Averaged** (the default): the mean at each node, in smooth colors.
- **Unaveraged**: each element's own values, so that the colors may jump
  from one element to the next. The legend's title says *(unaveraged)*.

The colors, the legend, **Min and Max**, the probes, **Section**,
**Iso-Surfaces**, **Path** and the reading under the pointer all follow it.
Nothing is solved again, and the load case, the view, the deformation and a Fixed
**Range** stay, so you can switch between the two and compare. A
displacement has one value at a node, and the row is away for it. The safety
factor and the panel's summary are always the averaged ones.

A large jump between neighboring elements shows where the mesh is coarse for the
stress there: give that place smaller elements. A small jump does not prove that
the result is right: one mesh cannot show that finer ones would give the same.
Use **Refine Until Settled** for that ([Mesh settings](#mesh-settings)).

**Path** shows the result along a line: click its row, then pick edges of the
bodies or curves of a sketch that meet end to end. The chart **Along the path**
in the panel has the shown result over the distance from the path's start,
which the view marks, and follows the result, the load case and the time you
choose. The values are those a probe reads there, with their signs. The distance
is the one before the bodies deform; the path in the view goes with the deformed
shape. Where two bodies touch, an edge reads the body you picked it on. The curve
has a gap where the path leaves the bodies. A contact's pressure, gap and
sliding and a member's diagram have no values along a path, and the row is off
for them. While Path is on, the report has the chart too.

**Section** cuts the results with a plane to show their inside: choose
the axis the plane stands square to (**Across** X, Y or Z), move
**Position (%)** to place it across the bodies, and **Flip Side** to take
the other side away. The cut face is colored by the same result, and the
legend's lowest and highest values are those of the section.

In the Simulate workspace the study's supports, loads and contacts are drawn on
the bodies: a support as small cones standing on its faces (a fixed
support's with a bar across), a load as arrows scaled to its value (a
moment with two heads), a pressure's faces hatched, and a contact's two
sides tinted in two colors. They are spread evenly over the faces, a larger
face with more of them, and a held face has them at its corners and its
middle. They are hidden while results or the mesh are shown, unless Supports
and Loads is on in Results. To draw them as shaded cones and arrows instead of
lines, choose **Shaded** in Preferences › Graphics › **Simulation Glyphs**.

What the values mean and where they are not reliable:

- **Von Mises stress** compares a combined stress with the material's
  yield strength: below it, a ductile metal does not yield. The **safety
  factor** is the yield strength divided by the largest von Mises stress.
  A body whose material gives no yield strength (many plastics, cast iron,
  glass, wood) has no safety factor: it is drawn gray, the lowest factor
  does not cover it, and Check and the Results panel name it. Compare its
  stress with its tensile strength.
- **Sharp inside corners, point loads and the edges of a fixed face** give
  stresses that keep rising as the mesh gets finer: they are not real
  values. Read the stress a little away from such places, or round the
  corner in the design.
- To check that the mesh is fine enough, turn on **Refine Until Settled**
  in Mesh Settings, or solve again with a smaller Element Size: when the
  result you read changes only a little, the mesh is fine enough. A peak
  that keeps rising each time is one of the places above; the Results
  panel says so when the watched peak keeps rising.

**Export VTK…** writes a load case's results as a `.vtu` file, which
ParaView and other scientific viewers open.

**Save Report…** (Results group's menu) writes the study's report as a
web page (`.html`) or a PDF: the analysis and its units; the set-up (each
body's material with its values and where they came from, the supports
and loads with what they are applied to and their values, the load
cases, the contacts with their friction, bolts, beams and shells,
temperatures, plastic bodies, print settings, the mesh and solver
settings); the mesh (its nodes
and elements, and per body its element size, its volume against the
body's and its elements' shapes); the results (per load case the largest
displacement and von Mises stress with where they are, the lowest safety
factor, each support's reaction force and moment, the probes with their
values per load case; the modes, temperatures
or load steps of the other kinds of study); the mesh convergence history
when the study refined its mesh; and pictures of the views you chose for
it, or, when you chose none, a picture of the view as it is, when it shows
the study's results or mesh. A report of a study not solved holds its
set-up only, and one whose results are out of date says so. **Print
Report…** prints the same page.

On paper and in the PDF each picture is made as large as the page's width and
height allow, whole and in its own proportions, and stands with its caption. A
table too wide for the page breaks its cells' text over more lines; one that
goes on over a page has its headings again on the next. A value stays on one
line with its unit.

To choose the report's pictures, show a result the way you want it (its
quantity, the deformation's scale, the camera, a section) and click **Add
View to Report** (Results group's menu). The panel's **Include** checks say
what the picture has besides the shaded shape: the **Mesh Edges**, the
**Color Bar** with values between its ends, in the **Corner**, at the
**Size** and in the **Orientation** you choose, the **Min and Max** marks, and a **Value Table** under
the picture with the lowest and highest values and those of your probes. The
choices are remembered, and a report without chosen views follows them too. OK
adds the picture, in the shape of the view and with all that the view shows;
do it again for each further
view. Each view becomes a numbered picture with its caption and its
legend: the range shown with its unit, the bands, the deformation's
scale and the palette, when it is not the usual one. **Clear Report Views** takes the chosen views off again. The views
are kept while the design is open; solving the study again drops them,
since they showed the old results.

To use the pictures in a document of your own, choose **Web page, and each
view as PDF and SVG** (or the PDF one) as the file type in Save Report…: each
view is then also saved beside the report as a PDF and an SVG, cropped to the
picture: `Bracket-view-1.pdf` and `Bracket-view-1.svg` for the first view of
`Bracket.html`. With **Separate Color Bar** on in Add View to Report, these files
show the model without its color bar, and the bar alone is in files of its own,
`Bracket-view-1-color-bar.pdf` and `.svg`, so that you can place the two as you
like. The report's own picture keeps its bar. When files of these names are
there already, MitCad asks once before it replaces them, and **No** keeps them all.

What stays sharp at any size, and what is an image:

| | Drawn as lines, areas and text | An image |
|---|---|---|
| PDF report, Print Report, a view as PDF or SVG | the bodies' colors, the mesh edges, the grid and the bodies' edges, the Min and Max marks, the probes, every label and the color bar | the view's background with what is behind the bodies; supports and loads, iso-surfaces, the undeformed outline and a flow's arrows and lines |
| The color bar's own PDF and SVG | all of it | nothing |
| Web page | the text and the tables | each picture as a whole |

Two kinds of picture have their bodies as an image in every file, because the
bodies are shaded by light in them and not colored by value: a topology study's
shape, and an external flow colored by the flow's speed. Their edges, labels and
color bar are still drawings. The colors in a drawing go in steps too small to
see, and what the bodies hide in the view is left out of it.

When you change the design after solving, the results stay on screen but
are marked out of date (in the legend and the report). Solve the same
study again: supports and loads on faces that are still there stay on
them, Check names any whose faces are gone, and the new results are the
changed design's.

The values follow your design's units: millimeters, newtons and
megapascals in a metric design (moments in N·mm, gravity in mm/s²), inches,
pounds-force and psi in an inch design (moments in lbf·in, gravity in
in/s²). The panels' labels name the unit. Gravity left empty is the
standard gravity. The command line and the model's commands always use
millimeters, newtons and megapascals.

### Natural frequencies and buckling

The tab chooses the analysis: New Study on the Modal tab makes a modal
study, on the Buckling tab a buckling study (likewise **Thermal** and
**Thermal Stress**, see [Thermal and thermal stress
studies](#thermal-and-thermal-stress-studies)). A study keeps its type.

A **modal** study computes the bodies' **natural frequencies** and how
they vibrate at each (the **mode shapes**). A part excited near one of
its natural frequencies (by a motor, a fan, a road) vibrates strongly, so
keep those frequencies away from the excitation's.

- It needs a material with a density besides Young's modulus and
  Poisson's ratio. Supports are optional: held as they will be in use,
  the bodies vibrate about their supports; with none they are **free**,
  and their first six modes are rigid motions at about 0 Hz, marked
  *rigid*: moving and turning without bending. A stiff part on an elastic
  support bounces and rocks without bending too, but at real frequencies,
  which are not marked. Loads are not needed.
- **Study Settings** (Study group) sets how many of the lowest modes it
  computes (8 by default), or a **frequency range** (Highest and Lowest
  Frequency, in Hz) to compute every mode in it instead. A **Load Case**
  there **prestresses** the bodies: their frequencies are computed about
  the stressed state of that load case. A pulled string or a stretched
  plate vibrates faster, a pushed column slower. A prestressed study needs
  supports and loads; one pushed as hard as it buckles is refused.
  With a **Rotation** in the load case the frequencies are those of the
  turning part, as felt on it: a blade gets stiffer as it is pulled outward,
  less in the plane of rotation than out of it. The Coriolis force is left
  out, so do not read a shaft's whirling from them: they only show that it
  turns below its critical speed, as a faster one is refused.

A **buckling** study computes the **load multipliers** at which the loads
of a load case make the bodies buckle: a multiplier of 2.5 means that the
bodies buckle when the loads are 2.5 times as large. It needs supports
and loads like a static study; Study Settings sets how many multipliers
(4 by default) and which load case (its first by default). A **negative**
multiplier means the bodies buckle under the loads **reversed**: the
Results panel marks it *reversed*. When all the multipliers you asked for
are reversed, the study also looks for the first one in the direction of
the loads, up to 100 times the loads, and lists it after them; when there
is none, the Results panel and the report say so.

A pressure stays square to the wall while the wall buckles, as gas and
liquid do; forces keep their directions, and so does a pressure on a flat
face alone, such as the end of a column. Push a column with a rounded end by
a **Force**, not by a pressure on the round.

Solve both as a static study. In **Results**, the **Mode** row lists the
modes with their frequencies (*Mode 7: 52.2 Hz*) or multipliers (*Mode 1:
×2.7*). A mode's shape is shown with its largest displacement 1 mm: the
size of a vibration or a buckling shape is not known from the analysis,
only its form, so its displacements and stresses are relative and compare
places of the same mode only. **Animate** moves the shape back and forth.

What the values mean and their limits:

- The frequencies are those of small vibrations without damping, in Hz.
  The model's stiffness matters as much as its mass: supports that hold
  more firmly than the real ones give higher frequencies.
- Frequencies and load multipliers of a coarse mesh read **too high**, which
  for buckling is the unsafe side: solve again with a smaller Element Size and
  see how much they fall. A 1 mm steel sheet on 14 mm elements read 5 to 6 %
  too high, a 0.5 mm one 11 to 13 %. Results warns when the elements are more
  than 8 times as long as a wall is thick.
- The **effective mass** of each mode (in `simulation_results`, along and
  about each axis) says how much of the bodies' mass moves with that mode
  when the supports shake. Modes with a large effective mass matter most
  for a shaken part.
- How far the part moves and how large its stress gets while something shakes
  it is the answer of a [vibration
  study](#vibration-studies-how-strongly-a-part-shakes).
- Modes that move across a **Frictionless** support are not found. Half a
  frame on its symmetry plane does not sway to the side, and its lowest
  frequency and multiplier can then be several times too high: model the
  whole part. Check says so in a note.
- A buckling multiplier is the ideal, linear one: real parts with
  imperfections and plastic flow buckle earlier, often much earlier: a
  thin cylinder pushed along its axis often at a third of it, a short
  column when it yields. Treat it as an upper bound and keep a margin. The
  Results panel says when a body yields first, and at how many times the
  loads, if its material gives a yield strength.
- Bodies bonded by contacts vibrate and buckle as one, on their joints'
  full stiffness: glue, screws and welds that give a little lower the real
  values. Contacts that open and slide are refused in these studies.
- Both use the direct solver, which needs more memory than a static
  study's: a very fine mesh may be refused with the memory it would need.

### Thermal and thermal stress studies

New Study on the Thermal tab makes a thermal study, on the Thermal Stress
tab a thermal stress study; a study keeps its type. The Thermal tab has
the **Thermal** group (temperatures, convection and heat flux as
buttons, heat generation and radiation in its menu) in place of Supports
and Loads.

A **thermal study** finds the bodies' temperatures when the heat flowing
into them has settled (a steady state), or how they warm up and cool down
[over time](#thermal-studies-over-time). It takes no supports or loads. Set its conditions in the
**Thermal** group, picking faces first or in the panel:

- **Temperature** holds faces, edges or vertices at a temperature in °C,
  for example a face on a heater. Pick a face as large as the real
  contact: when all the heat flows through an edge or a vertex, the
  temperatures depend on the element size and have no right value.
- **Convection** cools or warms faces by a surrounding fluid: the
  coefficient in W/(m²·K) (still air is about 3 to 10 on most parts,
  moving air 25 to 250, water much more) and the fluid's temperature. The
  panel starts at 5, for still air; type a higher value only where a fan or
  a liquid cools the faces: one too high shows a heated body cooler than it
  gets. Its Faces field also takes a whole body: all its outer faces, which
  follow the body when you change it. Where a contact covers a face no air
  passes it: that area is left out, on both bodies. A suppressed contact
  covers nothing.
- **Heat Flux** brings heat into faces, in W/m²; a negative value takes
  it out.
- **Heat Generation** makes heat inside bodies, in W/m³ (an electric
  coil, a chip); pick the bodies, or none for every body of the study.
- **Radiation** radiates heat from faces, or from whole bodies as
  Convection takes them, to their surroundings: the
  emissivity (above 0 and at most 1; 1 radiates the most) and the
  surroundings' temperature. Radiation grows with the fourth power of the
  absolute temperature, so the solver repeats its solve until the
  temperatures settle. Each face radiates as if it saw only the
  surroundings. Faces that see each other (fins, channels, the walls of a
  cavity) really send most of it to one another, so a finned cooler gets
  warmer than shown, its rise up to about twice as large between deep fins.
  Pick only the faces of the outline around them, and do not pick a whole
  body that has a closed cavity.

A face without a condition is insulated: no heat crosses it. A thermal
study needs at least one Temperature, Convection or Radiation, else
nothing sets the bodies' temperature level, and each body's material
needs its **thermal conductivity** (W/(m·K); Manage › Materials, Thermal
group). Check says what is missing.

In a thermal study of several bodies the heat crosses their
[contacts](#contacts-between-bodies): bonded bodies conduct as if they
were one, so a body bonded to a heated or cooled one needs no condition
of its own. A real joint passes heat less well than solid metal (a thin
gap, a gasket, a rough surface). A contact can have a **contact
conductance**, the heat it passes per area and degree of difference
between its two sides, in W/(m²·K): then the two sides of the contact
differ in temperature by the heat flux through it divided by the
conductance. Type it in the contact's panel (**Conductance**; double-click
the contact's row in the Browser); a contact without one is perfect.

In an inch design the thermal values are in °F, BTU/(h·ft²) for a heat
flux, BTU/(h·ft³) for heat generation, BTU/(h·ft²·°F) for convection and
BTU/(h·ft·°F) for the conductivity; the panels' labels name the unit and
Results shows the temperatures in °F. Radiation can go to surroundings at
absolute zero (−273.15 °C, −459.67 °F), as in space.

**Results** then shows the **Temperature** in °C, or the **Heat flux**
(W/m²) or one of its components, on the bodies. The results also list the
heat in watts that flows into the bodies through each condition (negative:
out of them); the heats add up to zero, so a Convection that takes out
what a Heat Generation makes shows the same value with the opposite sign.

A **thermal stress study** is a static study whose bodies also expand
with their temperature: the strain α (T − T_ref) of the material's
coefficient of thermal expansion α, together with its loads. Its
**Temperatures** come from a thermal study of the design (its conditions
are solved again on this study's mesh) or are **One temperature** for
every body, and its **Reference** is the temperature at which the bodies
are free of thermal strain (20 °C unless you type another). It needs
supports like any static study, but no loads: the heat alone stresses a
body that its supports keep from expanding. Each body's material needs
its elastic values and its coefficient of thermal expansion. The
stresses shown are those of the restrained expansion and the loads; a
body at one temperature, held only so that it cannot float away (for
example by Frictionless supports on three planes), moves without stress.
A temperature that varies across a body bends it a little as well, so
supports that keep its faces flat stress it. A temperature that curves
through a thickness (a plate that makes heat, a wall that has just been
heated) needs about four elements through it: with one the stress reads
about a third too low and the safety factor too high, with two about a
tenth. Results warns when the elements are too large for it; use a smaller
element size or **Refine Until Settled** in Mesh Settings. When the thermal study goes
over time, **At Time** says which time's temperatures it takes; empty, the
end.

What to keep in mind:

- The materials' values are taken as constant: a conductivity or an
  expansion that changes much with temperature makes the results less
  exact.
- **Strength and stiffness are those at room temperature**, however hot the
  body. Hot materials are weaker, so the **safety factor** of a hot body is
  lower than the one shown: a 6061-T6 aluminum keeps 95 % of its yield
  strength at 100 °C, 79 % at 200 °C and 55 % at 250 °C (EN 1999-1-2, up to
  two hours), and a PLA print gives way below 60 °C. The Results panel and
  the report name a body that is hotter than its material's **maximum
  service temperature**, and one above 100 °C.
- A plastic under a load for a long time keeps stretching (creep), the more
  the warmer it is. That is not part of the results.
- A heat flux or temperature is applied over whole faces; small heat
  sources need faces of their own (split the face in the design).
- Supports that hold a heated body rigidly (Fixed on large faces) give
  high stresses at their edges, as in a static study: read the stress a
  little away from them.

### Thermal studies over time

A thermal study can follow the temperatures from a start to an end: how
long a part takes to warm up, how hot it gets while a heater is on, how
fast it cools. Choose **Thermal Settings** (Study group) and set
**Temperatures** to **Over Time**:

- **End Time** is how long the study goes on, in the **Time Unit** you
  choose (seconds, minutes or hours).
- **Time Step**: leave it empty. MitCad then takes short steps while the
  temperatures change quickly and longer ones later, so that the error of
  each step stays small. Type a time to use steps of one length. A typed
  step longer than the body's own time to follow a change makes the
  temperatures wrong; Results warns from about one and a half times it on.
- **Starts From**: **One temperature** for every body, typed in
  **Starting Temperature**, or the result of a steady thermal study.

Each body's material then also needs its **density** and its **specific
heat** (J/(kg·K)), which say how much heat the body holds; Check names a
material without them. A study over time does not need a condition that sets
the temperature level.

**Conditions that change.** In a study over time each thermal condition's
panel has **Over Time**: **Constant**, **On for a Time** (from **On From** to
**Off At**; empty, it stays on) or **Table**. A table is pairs of a time and a
factor, separated by semicolons: `0 0; 10 1; 60 1; 60 0` rises to the typed
value in ten minutes, holds it for fifty and then stops at once. Between two
pairs the factor changes evenly; before the first and after the last it stays
the same. **Import CSV…** reads the pairs from a file with a column of times,
in the unit the panel shows, and a column of factors. The factor multiplies a
heat flux, a heat generation, a convection's coefficient and an emissivity. A
**Temperature** goes from the place's starting temperature (factor 0) to the
typed one (factor 1); while the factor stays 0 the place is let go and takes
the temperature the heat gives it.

**Solve** shows the time it has reached. **Cancel Solve** keeps the part that
is solved, and Results shows it.

**Results** has these besides what a steady study has:

- **Time**: drag the slider, or type a time, to see the temperatures or the
  heat flux then.
- **Animate over Time** plays the temperatures from the start to the end.
  The colors stand for the same temperatures all the time.
- **Time to reach a temperature** (in **Result**) colors each place by when it
  first has the temperature you type in **Reaches**, warming up or cooling
  down. Places that never reach it have the highest color, and the legend
  says so.
- The highest and the lowest temperature of the whole time, and when they are.

**Temperature over Time** (Results group) draws the temperatures of the study's
probes as curves and lists them in a table. Add the probes in Results by
clicking the bodies.

At most 200 times are kept, fewer on a very fine mesh; Results says how many
steps were solved and how many times are kept. Between two kept times the
temperatures are taken to change evenly. Melting and boiling, and values that
change with the temperature, are not part of it.

### Nonlinear studies: large displacements and yielding

A static study assumes small displacements and a material that springs
back however hard it is loaded. A **nonlinear** study (New Study on the
Nonlinear tab) drops both where you ask it to:

- **Large displacements:** a slender part that bends or turns far (a long
  spring arm, a clip, a thin strip) carries its load in its deformed shape.
  The study follows the bodies as they move and turn, and a **pressure**
  turns with its faces; forces, moments and gravity keep their direction
  and size. The point of a Remote Load and of a Point Mass moves with the
  faces that carry it, so a post buckles earlier when its load sits on an
  arm above it. A part turns freely on a **Pin** that does not hold it
  around the axis. A **Frictionless** support keeps the directions its faces
  had at first: use a Pin for a hole or a shaft that turns.
- **Plasticity:** a metal loaded past its **yield strength** flows and
  keeps a permanent set. **Plasticity** (Materials group) picks the bodies
  that yield and how they **harden** past yield: **From material** (the
  first choice: along the **Stress–strain curve** of the body's material,
  as the Materials manager's General tab gives it), **Bilinear** (the
  yield strength, the material's unless you type one, then a straight line
  of slope **Tangent Modulus**; 0 means the stress cannot rise past yield,
  perfectly plastic) or a **Stress–strain curve** of the study's own from
  a tensile test (strain and stress pairs from the yield point on, such as
  `0.0012 250; 0.01 280; 0.05 320` in MPa), which takes the place of the
  material's. The stress is the true one, the force over the section as it
  has become, and the strain the logarithm of the stretch, not percent. The
  other bodies stay elastic. When a curve's strains look like percent (its
  first strain is far beyond what its stress gives), the study's check notes
  it. It can still be solved, but the material then hardens a hundred times
  less than it does: type `0.0044` for 0.44 %.

  Each plastic body is a row under its study in the Browser, its tooltip
  saying how it hardens (`Body1: plastic, hardening along the material's
  stress–strain curve`). A body set to From material whose material has no
  curve has no law: its row and the study carry the warning's badge, and
  the study is not ready to solve until you give the material a curve or
  choose Bilinear or Stress–strain curve for the body. Double-click the
  row to open Plasticity on that body; **Make Elastic** in its menu takes
  it out of the plastic bodies (the body itself stays).

It takes supports, loads and load cases like a static study (a prescribed
displacement on its own is a load too). **Nonlinear Settings** (Study
group) sets whether displacements are large (on by default; off keeps
them small, for plasticity alone), into how many **Load Steps** the load
is divided (10 by default), and which load case it applies. The load rises
step by step from nothing to its full value; each step is solved by
iterations until the forces balance. A step that does not converge is
halved and tried again, up to **Halvings** times (8 by default). When even
the smallest step fails, the study stops: the steps solved so far are
kept, and the message band and the report say how far the load was
carried (the report gives each step's share of it too). That
usually means the part cannot carry the load at all: it collapses, or a
section yields through. A perfectly plastic material reaches this at its
limit load, and a bar that hardens at its largest force, where it would begin
to neck.

Solve it as a static study. While it runs, the status line says where it
is: `step 2 of 100, 1.5% of the load, iteration 7 of 50`, and `halved 3
times` when the step is being tried in smaller parts. The share of the load
grows each time a part converges; a solve that is halved often and gains
little load is slow, not stuck. The parts grow back to whole load steps once
they converge easily. You need not wait for the end to look: each
load step can be seen as soon as it is done. Turn on the study's eye, or
open **Results**, and the view shows the last step so far, with its share of
the load under the legend (`load 30 % of the full load, still solving`). The
**Load (%)** slider reaches the steps done so far. The final results take
their place at the end; when you cancel the solve, its steps go. In
**Results**, drag the **Load (%)** slider
to see the bodies at a share of the load: the step nearest it is shown
(the full load at first), and **Equivalent plastic strain** shows where and how much the
material has flowed (0 where it is still elastic). **Animate Steps** plays
the steps one after another, all on one range of colors: from the lowest to
the highest value over every step, or the **Fixed** range you set, with your
**Bands**. **Load–Displacement** (Results group) draws
how far a point moved at each step as a chart, the displacement along and
the share of the load up, from the unloaded start, and lists the values
under it: a curve that bends over shows the part softening as it yields
or turns. **Convergence** lists, for every step tried, how the
out-of-balance force fell with each iteration; a step whose values stop
falling is one that was halved.

You can open **Convergence** while the study solves. Its first line is the
step being solved, as in the status line, and the list below grows as steps
end: the part of the load each one went through, its iterations and how the
out-of-balance force fell. A step that did not converge also says why, and
whether it was halved and tried again or the solve stopped there. The panel
can stay open until the solve ends; it then shows the results' list. After
**Cancel Solve**, or when the solve fails, it keeps the steps that ended until
you close it.

When the bodies' materials give a **tensile strength**, Results says under
its legend how the largest von Mises stress of the step or load case
shown compares with the tensile strength of the body it is in (`Largest
von Mises stress 264.7 MPa: 66.2 % of the tensile strength there (400
MPa)`) and gives the lowest tensile strength over the stress anywhere. A
static study's results show it too. The tensile strength is the largest pull
of a tensile test over the bar's section as it was at the start; the yield
strength stays the measure of when it starts to flow. With **Large
Displacements** the stress shown is over the section as it has become, so it
passes 100 % before the material reaches its largest pull: at about 105 % for
a hard aluminum, 120 % for a mild steel and 155 % for an annealed stainless
steel. The comparison is then on the careful side.

What the values mean and their limits:

- The **safety factor** of a plastic body is the stress its law starts to
  yield at (the study's own yield strength or its curve's first point) over
  the von Mises stress. At 1 or below the body yields. It does not say how
  much more load the part carries: a perfectly plastic body stays near 1 up to
  its collapse. For that, raise the load until the study stops, and compare
  the load it stopped at with yours.
- The stress on the surface of a part that has yielded is carried there from
  inside the elements, and can read up to 18 % above what the material can
  have, as in a bar bent far past yield. The safety factor then shows as little
  as 0.85 instead of 1. The error is on the careful side, and a finer mesh does
  not take it away. The forces and the shape are not touched by it.
- The stresses shown are true (Cauchy) stresses in the deformed part; the
  strains are Green–Lagrange strains with large displacements. Plasticity
  is that of metals (von Mises, hardening the same in tension and
  compression).
- With large displacements a stretched part gets thinner, as it does in a
  tensile test. With small ones its section stays, so a part in tension
  carries too much: 5 % at a strain of 5 %. Leave large displacements on
  when a part yields by more than a percent or two.
- Rubber and TPU stretch far and need a law of their own: give the
  material one (below). Without it the study calculates them as elastic,
  and past about 10 % of strain the results of such a part are rough.
- A body does not break in the calculation, however far it stretches. When
  one stretches more than its material's **elongation at break**, or past
  the last point of its stress–strain curve (the stress stays at that
  point's value from there on), the Results panel and the report say so.
  Without an elongation and a curve they say from a stretch of 2 % on that
  nobody can tell: compare the equivalent plastic strain with what the
  material stands.
- The material springs back by its Young's modulus on unloading, but a
  study only loads: its steps rise from nothing to the full load.
- A sharp corner or a point load concentrates plastic strain in a few
  elements, as it concentrates stress in a static study; the values there
  depend on the mesh. Read them a little away, or round the corner.
- A buckling shape is not followed past its bifurcation unless something
  starts it: a perfectly straight column under an exact axial load stays
  straight. Give it a small side load to see it buckle.
- The verification cases (a bar pulled past yield, a cantilever turned
  about 45° at its tip) agree with the bilinear law and the elastica
  within 1 %.

#### Rubber and TPU: seals, feet and grips

A body whose material has a **rubber law** follows it in a nonlinear
study: an O-ring squeezed into its groove, a rubber foot, a TPU grip or
bumper. The law says how the material resists when it is stretched to
many times what a metal stands, and that it keeps its volume.

- **The law** is one of three. *Neo-Hookean* has one constant (C10) and
  holds to a stretch of about 1.5 (half as long again), *Mooney–Rivlin*
  two (C10, C01), to about 2, and *Yeoh* three (C10, C20, C30), which also
  follow the stiffening of a rubber stretched far.
- **Its constants** come from your supplier; or from the curve of a tensile
  test (the stretch, and the force over the section before it was pulled),
  to which MitCad fits them, saying how far they lie from the points and up
  to which stretch they hold; or from the **Shore A** hardness, which gives
  only a rough neo-Hookean estimate and is marked as one.
- MitCad brings **no rubber values of its own**: no public source of them
  with a license that lets them be passed on was found, neither for a TPU
  95A nor for a sealing rubber. Ask the supplier.
- Give the law in the **Rubber** group of the [Materials
  window](appearances-and-rendering.md#mechanical-and-thermal-properties),
  which draws it over the measured points; or bring it in with a [materials
  file](../material-files.md) (**Import…**), or have an AI assistant or a
  script set it (the material's `rubber`).

In the study, give each contact of the rubber part its **Type** in the
Contact panel: *Friction*, with a low coefficient (0.1 or 0.2) for a greased
seal. A round seal between *Frictionless* contacts is free to roll in its
groove, and the study may stop on its way for it; they suit a part that is
held against rolling, as half a section on its symmetry plane is.
In a nonlinear study these contacts may slide and roll as far as they need,
and a part may be held by its contacts alone, as an O-ring is by its groove
and its lid. Move the lid with a **Displacement** support. Draw the seal
round and touching, or as it is without the lid; drawn into the lid a
little, it is pressed out over the load steps.

**Results** open on the contact pressure when the study has contacts that
open and slide, else on the stretch. Besides the stresses they have:

- **Contact pressure:** a seal holds a pressure as long as it presses on
  its groove harder than that pressure all the way around. Compare the
  largest contact pressure on each side of the seal with the pressure to
  hold.
- **The stretch** (**Stretch** in the panel's **Result**): how many times its
  length the rubber is, 1 where it is undeformed. The panel says the largest
  one of the shown step, and warns when it passes what the material's data
  reaches: past that the law is a guess.
- **The force over the movement** of each Displacement support, step by
  step: how hard the lid has to be pressed. The Results panel has it as a
  table and as a chart, in the design's units; solve again after changing the
  study to see it. The report has the chart too, and a measured curve with
  the law fitted to it.

Its limits, in plain words:

- **A linear study** (Static and the others) of a rubber part takes the
  stiffness at a small stretch. It holds only where the rubber stretches by
  a few percent; Check says so. Read its von Mises stress and its
  displacements: the principal stresses come out many times too high, as
  rubber hardly changes its volume. A nonlinear study does not have this
  fault.
- **Printed TPU** is calculated as solid: the infill, the walls and the
  layers are not in this study. A part with 20 % infill is much softer than
  its result.
- Not in the study: rubber that goes on giving way under a steady load
  (creep), that loses its squeeze over months, that is softer after its first
  stretches than before them, heat, aging and swelling, and the pressure
  behind a seal pushing it into its gap.
- Rubber needs **large displacements** on and the solver on Automatic or
  Direct, and it cannot be plastic too. Bolts stay a static study's.
- A coarse mesh in the contact shows too low or an uneven pressure: give
  the rubber at least eight elements across its thickness.
- The verification cases (a bar pulled to twice its length, a sheet
  stretched both ways, a tube under pressure, a strip glued between plates,
  an O-ring at a small squeeze) agree with their closed solutions within 2 %.

### Fatigue studies: how long a part lasts

Metal can crack under a load far smaller than the one that would break it, when
the load comes and goes many times. A **fatigue** study tells how many times
the loads of a static study may repeat before a crack starts, and where.

It repeats a static study's loads, so it has no bodies, supports, loads or mesh
of its own. Make the static study first.

1. On the **Fatigue** tab of the Simulate workspace, choose **New Study** and
   the **Static Study** whose loads repeat. A [vibration
   study](#vibration-studies-how-strongly-a-part-shakes) can be chosen too: its
   stress is then the one that repeats.
2. **Load Cycles**: what the part has to stand. Each row is one kind of load and
   the number of times it comes; **Add Load Cycles** adds another. The damage of
   all of them adds up, counted as if the rows took turns (see below).
3. **Fatigue Settings**: how the part is made, and how its stress is counted.
4. **Solve**. The static study is solved first when that is needed.

**How a load repeats** (**Load** in Load Cycles):

- **Fully Reversed**: one way and then as much the other way, as in a turning
  shaft that a belt bends.
- **From Zero to Full**: on and off, as a hook that lifts.
- **By a Ratio**: between the load and a part of it. **Load Ratio** is the
  lowest over the highest: 0.5 goes from half to full.
- **Between Two Load Cases** of the static study, as cornering left and right.
- **History from a File**: a measured or made-up load over time. **Choose File…**
  reads a CSV file; the numbers in its column are times the load case, so 1 is
  the load as the static study has it. MitCad counts the cycles in it (rainflow
  counting). **Times** is how often the whole history comes. The numbers are
  kept in the design, and the file is not needed again.

**A load that stays on.** Everything in the load case comes and goes together: From
Zero to Full takes the weight, a tightened fit and a steady pull away with the rest,
and Fully Reversed turns them round. For a load that stays on in use, the stress
swing is then wrong, and it can be told far too small: a steady -80 MPa and a load
that comes and goes with 100 MPa swing by 100 MPa, but the two in one load case only
by 20. Give the static study two load cases, one with all the loads and one with only
those that stay on, and choose **Between Two Load Cases**.

**Several rows take turns.** MitCad does not know in which order your rows come,
so it takes the harmful one: a load from the left in one row and a load from the
right in another are counted as one stress that goes all the way from the one to
the other, as often as both come. When that does more harm than each row alone,
Fatigue Results says so and names the two rows. If they never follow each other in
use, the part lasts longer than told.

**The S-N curve.** How much stress a metal stands for how many cycles is its S-N
curve. Give your material its own under Manage › Materials: a table of cycles and
stress amplitude and the endurance limit, the stress it stands any number of
times (see [Appearances and
rendering](appearances-and-rendering.md)). A supplier's data sheet or a
handbook has them.

A steel without a curve gets one **estimated** from its tensile strength. The
panel, the results and the report then say so: the life of a real steel can be
much shorter or longer. An austenitic stainless steel such as 304 stands about
10 % less than the estimate, and the results say so. Other metals differ too
much to be estimated. **Check** tells which material needs a curve, and so do
the panel and Solve.

**What makes the part weaker than the curve.** A curve is measured on small,
polished bars. Fatigue Settings has what differs in your part, and shows what
each does to the endurance limit, with both curves in a chart:

- **Surface Finish**: a crack starts sooner on a rough surface.
- **Section Diameter**: a thick section is weaker than a thin one in bending and
  twisting. Left empty, the size is not counted; for Pull and Push it never is.
- **Kind of Loading**: bending, pulling and pushing, or twisting. **Pull and
  Push** lowers the limit to 85 %. That is the careful choice for a thin part
  only: a section over about 34 mm thick loses more by its size when it is bent,
  so choose **Bending** and give its diameter.
- **Reliability**: at 99 %, ninety-nine parts of a hundred stand the endurance
  limit. It counts less for shorter lives, as the other factors do: about 95 of
  a hundred live as long as told at 100 000 cycles, 80 at 10 000 and half of
  them at 1000. It counts from the mean curve of a test. Choose 50 % for a
  supplier's design curve that already has a margin.
- **Notch Factor**: for a groove or a thread that is not in the model. Leave it at
  1 when the notch is modeled, since the static study then has its stress.

**Stress** is the stress that is counted: **Signed Von Mises** for ductile
metals, **Largest Principal** for brittle ones such as cast iron. **Mean Stress**
is how a steady pull under the cycles shortens the life: **Goodman** is the usual
choice, **Soderberg** the most careful, and **Gerber** fits ductile metals. A
steady pressure is never counted as a help.

**Fatigue Results** says it in words first, such as "Lasts the 100 000 cycles 3.2
times: a crack starts after about 320 000" or "Cracks after about 84 000 cycles,
before the 100 000 asked for". **Quantity** chooses the bodies' colors:

- **Life**: the cycles until a crack starts. The colors go by powers of ten, and
  the lowest life is marked in the view.
- **Damage**: how much of the life the load cycles use; at 1 it is used up.
- **Fatigue safety factor**: what the loads can be multiplied by before the part
  no longer lasts its cycles. The number under the colors is the lowest on the
  body, which can be at another place than where the first crack starts. A soft
  metal can yield at a smaller load than that: **Safety factor against
  yielding** beside it is the yield strength over the largest stress, and the
  lower of the two is the one to use.
- **Equivalent alternating stress**: the fully reversed stress that does the same
  as the cycle with its mean stress.

**Palette** chooses the colors, as in the other studies' Results. With the
Traffic Palette the shortest life is red.

Under them are the numbers, the S-N curve with a ring for each row of Load
Cycles, and what each row does where the part cracks first: the row with the
largest damage is the one to change. Its **Life** is that of the row alone.

Cycles under the endurance limit do no harm as long as every cycle is under it.
Once a larger one starts a crack, the small ones drive it on, so beside larger
cycles they count too, by a flatter line under the limit (Haibach's rule). A row
can then have damage and a life without end. Cycles of unlike sizes are also
where the sum is least sure: steel parts have cracked at a damage of about 0.3 on
the average, not at 1.

A change in Fatigue Settings or Load Cycles shows in the results at once. A
change of the design or of the static study makes them out of date.

Limits (the results and the report say what the life leaves out, too):

- It is for metals, and for more than about a thousand cycles. A part that yields
  in each cycle lives shorter than this says.
- Welds, printed parts and plastics are not covered.
- Rust, wear, heat and cold are left out.
- The life is until a crack starts. How long the part holds after that is not
  told.
- Loads that turn the stress to another direction out of step with each other can
  do more harm than this shows.
- Cycles under the endurance limit count as harmless only while every cycle is
  under it. Beside larger ones their harm is an estimate (Haibach's rule).
- A sharp inner corner in the model gives a stress that grows with a finer mesh.
  Model its radius before you trust the life there.
- Static studies with bolts, with contacts that open or slide, or with beams or
  shells cannot be repeated yet; Check says so.

A real part's life varies much from one to the next. Use the result to compare
designs and to find the weak place, and test a part that people depend on.

### Vibration studies: how strongly a part shakes

A modal study tells at which frequencies a part vibrates. A **vibration** study
tells how much it moves and how large its stress gets when something shakes it: a
motor, a fan, a road.

The study does what the field calls a **harmonic response** analysis, for a steady
swing at each frequency of a range, and a **random vibration** analysis, for a
shaking given by a spectrum. Command search finds New Study and the study's own
commands by these names too.

1. On the **Vibration** tab of the Simulate workspace, choose **New Study**. Give
   the bodies a **Material** with a density, and hold them with **Fixed** or another
   support, as in a static study.
2. **Shaking**: what shakes the part (below). For a part that a motor shakes, add
   the motor's force with **Force** first.
3. **Damping** opens **Frequencies and Damping**: the range of frequencies, and how
   soon a swing dies out by itself (below).
4. **Check** says what is missing. **Solve**, then **Results**. **Cancel Solve**
   stops a solve that takes too long.

**Shaken By** in Shaking is one of these:

- **Loads.** Each force, pressure and moment swings between its size and its
  opposite, all at the same frequency. With **Add Phase** a load is ahead of the
  others by an angle, as two forces of one turning shaft are: 90°.
- **Supports**, all together in one direction, with an acceleration (g), a
  displacement or a speed: a part on a shaker, or in a machine that vibrates.
- **Supports at Random** (random vibration), by a power spectrum (g²/Hz): transport,
  a rocket.
  Standards for tests give such a spectrum; type its points under **Spectrum**.

The study goes through a range of frequencies, 10 to 1000 Hz unless you change it,
and looks more closely around each natural frequency by itself.

**Damping** decides how large the peaks are: at a natural frequency half the
damping doubles the movement and the stress. It is given as a share of the damping
at which the part no longer swings at all (critical damping), 2 % at first. When
you have measured a mode, give it its own under **Own Damping** with **Add Mode**.
The panel shows what is usual:

| Part | Damping |
|---|---|
| One piece of metal | 0.2 to 1 % |
| Bolted or riveted metal | 2 to 5 % |
| Printed or molded plastic | 1 to 4 % |

Take the low end when you do not know it, or measure it. Under them stand the
study's own materials that have a **Loss factor** (their Mechanical properties in
the Materials manager), such as *MDF - raw, the bare material*: what the material
damps by itself. A finished part damps more, by its joints, glue and paint.

After the solve the bodies show the largest stress that each place gets anywhere in
the range, with the highest marked. **Vibration Results** says it in words first,
such as "The stress is the largest at 209 Hz, a natural frequency (mode 1): 34 % of
the yield strength". In it:

- **Quantity** chooses the bodies' colors: the largest stress, displacement or
  acceleration of the range, the frequency at which each place has its largest
  stress, or the values at one frequency. **Palette** chooses the colors, as in
  the other studies' Results.
- **Shape At** is the frequency whose shape is drawn: that of the largest stress, a
  peak by its mode, or **Another Frequency**. **Animate** plays the swing slowed
  down, each place with its own phase. The movement is drawn larger than it is;
  **Deformation** at **Actual** draws it as it is.
- **Largest values** has the largest stress, displacement and acceleration, at which
  frequency and in which mode.
- **The curve** shows the stress over the frequencies, with a ring and the mode's
  name at each peak. Click a point on the bodies to see how that place moves:
  **Chart** changes between its displacement and its acceleration, and **Curve Of**
  goes back to all bodies. OK keeps the points with the study as probes.
- Under random shaking the bodies show **three times the RMS** stress. The RMS is a
  value's size on the average, and the part stays within three times it for 99.7 %
  of the time. There is no single shape to play then; the curve of a picked point
  shows at which frequencies it moves the most.

The **report** has these numbers too.

The displacement is against the supports. The acceleration is the place's own.
Every value is from the middle to the end of the swing, not from end to end.

How long does the part last? On the **Fatigue** tab, choose the vibration study in
**New Study**, and under **Frequency** the frequency the part shakes at, or leave it
empty for that of the largest stress. The stress goes one way and as much the other,
so **Load Cycles** asks only how many times: 100 Hz for an hour is 360 000 cycles.
See [Fatigue studies](#fatigue-studies-how-long-a-part-lasts). A random shaking
cannot be counted this way.

Limits:

- The part behaves linearly: contacts are bonded, and nothing rattles, slides or
  yields. When the stress passes the yield strength, the results say so, and the
  numbers above it are not real.
- The shaking is steady. A quick run through the frequencies, a start or a single
  shock gives less or something else.
- All supports move alike.
- The stress of steady loads, such as weight and bolts, is not in it. Calculate it
  in a static study and add it.
- A sharp inner corner and the edge of a support give a stress that grows with a
  finer mesh and is not real.

### Drop Test: what a fall or a knock does

A **drop test** lets bodies fall on a hard floor, or strikes them with a hard
ball, and follows what happens in thousandths of a second: where the stress is
highest and when, what stays bent, how hard the floor is hit and how fast each
body is slowed down.

1. On the **Drop Test** tab of the Simulate workspace, choose **New Study** and the
   bodies that fall.
2. **Study Material**: each body needs a density. A material with a
   stress–strain curve yields and stays bent. One without it is calculated as
   elastic, and the results then say where its strength was passed. A body
   breaks only when its material gives its elongation at break.
3. **Drop Test**: how it falls, or what knocks it (see below).
4. **Mesh Settings**, and **Contact** when several bodies touch.
5. **Check** says what is missing, or about how long the solve takes. The OK of
   Drop Test does the same. "Up to about" means that the solve ends sooner when
   the impact is over.
6. **Solve**. The status line says how far it is and how long is left.
   **Cancel**, in Solve's place on the tab and beside the progress, stops it at
   any time. Nothing of a stopped solve is kept.

**A fall** (**Impact**: Fall in Drop Test):

- **Given As**: the **Height** it falls from, or its **Speed** at the impact. For
  a height the panel shows the speed it hits with.
- **Way Down**: **What Hits First** takes the face, edge or corner you pick. A
  face lands flat; over an edge or a corner the center of mass is straight above
  it. **Direction** instead says which way is down in the design.
- **Friction** on the floor and between bodies that have no contact. Left empty
  it is 0.3.

**A knock** (**Impact**: Knock): a hard ball hits the bodies.

- **Mass**, and **Diameter**: left empty it is that of a steel ball of that mass.
- **Hits**: the face, edge or corner it hits, in its middle. **Flies** is the way
  it comes: square into the surface, or a direction.
- **Floor under the Bodies** lets them stand on the floor. Without it only the
  study's supports hold them. The supports are for a knock; bodies that fall are
  not held.

**The time that is solved** is found by MitCad: until the bodies have come off the
floor. Give **Time** yourself to see less or more of it. **Moments Kept** is how many
pictures the motion has.

Small elements make the solve slow: half the size takes about sixteen times as
long. **Mass Scaling** makes a solve with a few tiny elements quicker, by making
them heavier. It is off unless you turn it on, and the panel and the results then
say how much mass it added. More than a few percent changes the answer.

After Solve the view shows the **highest stress of the whole time**: each place has
the largest stress it had at any moment, and the largest place is marked. The
status line says it in words, such as "The highest stress is 41.3 MPa in Body1,
after 0.42 ms. Body1 has yielded by 0.21 ms."

**Play** under the view plays the motion, much slowed down, and the slider beside it
shows any moment. The keyboard does the same once it is there: **Space** plays or
pauses, **Left** and **Right** go to the moment before and after.

**Drop Test Results** has the numbers. **Quantity** chooses the bodies' colors:

- **Highest stress of the whole time**, as after Solve.
- **Permanent deformation**: how far each place stays from where it was, when a
  body yields.
- **Stress**, **Displacement** or **Plastic strain at the moment** of the slider.

The colors mean the same at every moment, from 0 to the largest value of the
whole time. Under them are the largest values with their moments, each body's
stress beside its strengths, when it had yielded, and its deceleration. The first
chart is the force on the floor over the time, the second how hard each body is
slowed down, in g: 100 g presses a part inside the case with a hundred times its
weight. **Energies**, at the end, opens with a click.

A drop test can also be made and read with the AI assistant or with a script
([Command line](command-line.md#command-line)); `mitcad-cli simulate` solves it and
writes its report.

Read the results with care:

- **Look at the energies.** They show whether the solve can be trusted. The
  line of **Energies** says how much is missing at most, and the results warn
  when it is more than 5 %.
- **The floor and the ball do not give.** On wood or a carpet the blow is
  softer than calculated.
- **Most plastics and metals are stronger, and some plastics more brittle, when
  they are strained fast.** This is left out unless you give the numbers.
- **Cracks are as wide as an element.** The results tell where a body starts to
  break, not how it falls to pieces.
- **Thin walls need at least two elements through them.** With one they bend
  too little.
- **A body does not touch itself**, so a wall that folds onto another wall of
  the same body goes through it.
- A material is calculated as equally strong in every direction. A printed part
  is weaker between its layers.
- Beams, shells and bolts cannot be dropped yet; MitCad says so.

Use the result to compare designs and to find the weak place, and drop a real
part before people depend on it.

### Topology Optimization: the stiffest shape for less material

A **topology optimization** (New Study on the **Topology** tab) finds where material
is needed: of its bodies, the design space, it keeps the share that
carries the supports and loads most stiffly and removes the material that
carries little load. Set it up as a static study (Study Material, the
supports, the loads and load cases), then **Topology Settings** (Study
group):

- **Target:** the **Volume (%)** of the design space to keep (30 % by
  default), a **Mass** in kg (from the material's density, which must
  be the same for every body), or **Lightest**: the least material that
  carries the loads
  ([The lightest shape](#the-lightest-shape-that-carries-the-loads)).
- **Voxel Size:** the optimization works on a grid of small cubes over the
  design space; empty divides it into about 60 000, with a whole number of
  them across its thinnest side. Smaller voxels show
  finer members but take longer: halving the size makes eight times as
  many voxels. With a size of your own, choose one that divides the
  thinnest side evenly: a 5 mm plate on 2 mm voxels is 6 mm thick for the
  optimization, and 73 % stiffer in bending. MitCad warns when the voxels
  hold more than 2 % more or less than the bodies, and names the wall whose
  thickness they change the most when that is more than 5 % off. Only flat
  walls square to X, Y or Z are measured.
- **Smallest Member:** a guide, not a limit (empty: one and a half
  voxels): the thinnest members come out about as thick as this, some down to
  half of it. For a cutter's diameter or the thinnest wall a printer makes,
  give twice that, and measure the thin places of the shape.
- **Kept regions:** the material around the faces with supports and loads
  stays (the voxels the faces pass through, and **Keep Around Loads**
  further in, nothing more by default), so that the result
  still has those faces. A **Frictionless** support keeps nothing: it is
  most often a symmetry plane. **Keep Faces** and **Keep Bodies** keep more;
  **Obstacles** are other bodies of the design whose space must stay empty
  (a shaft, a cable's way, a neighboring part): every voxel one passes
  through is left empty. A hole or a gap of the bodies thinner than a voxel is
  filled, and the results say so: smaller voxels keep it. Pick them where they are
  in the assembly: a component placed twice can be the design space in one
  place and an obstacle in the other.
- **Manufacturing:** **Symmetric across X**, **Y** or **Z** (about a plane
  at the position you give), **Extrusion** (the result is the same along
  a direction, as an extruded profile is), **Milling** (the direction the
  tool moves in: every hollow opens towards it, nothing is hidden behind
  material; **Two-Sided Milling** lets the tool come from the opposite
  side too, as when a part is turned over on the machine) and **3D
  Printing** (no overhang flatter than the **Overhang Angle** from the
  build plate, 45° by default, in the **Build Direction**; as the print
  analysis judges overhangs). Each direction is along an axis or
  **Custom**: give its X, Y and Z components, for a tool or a build
  direction at a slant. On voxels only some overhang angles can be held:
  built along an axis, 36° to 45° holds 45°, and anything over 45° makes
  only vertical walls, which costs weight; the end of the solve and
  **Optimization History** say when the angle held is not the one you gave.
  Kept regions stay as they are, so they may overhang. Settings that undo
  each other are refused: a symmetry across the direction the tool moves in
  (unless it comes from both sides) or the part is built in, and milling in
  another direction than the build direction.
- **Iterations** (200 by default), the **Minimum Safety Factor** (empty:
  stresses not limited; when the loads need more material than the
  volume fraction to stay under the limit, the design takes more) and the
  **Shape Threshold** (0.5: the density at
  which the shape's surface lies); **Check the Shape** solves the result
  as a body afterwards.

**Solve** it as a static study. The optimization goes iteration by
iteration; the view shows the shape reached so far and the status line
the iteration, the compliance (how much the part gives under its loads;
lower is stiffer) and the volume. **Cancel Solve** stops it at any time
and keeps the shape reached: it is a result like any other (Solve starts
the optimization again). When it ends, the shape is checked: it is
meshed and solved as a static study with the same supports and loads, so
**Results** shows its stresses and displacements, and the message band
says how far its compliance is from the voxels'. **Optimization History**
(Results group) lists the compliance and volume of every iteration and
how the optimization ended; **Show Shape** shows the shape again. When the
iterations end before the design has settled, the message says so: more
**Iterations** may find a better shape.

**Make Body** (Results group) adds the shape to the design: a mesh body
of its surface, converted into a solid body (Convert Mesh's Faceted
solid, which hides the mesh body), in one undo step. Use it as a guide to
model the final part over, or print it as it is.

What the values mean and their limits:

- The result is the stiffest shape for the volume. Without a **Minimum
  Safety Factor** its stresses are not limited; with one, the optimization
  keeps the stresses under the material's yield strength over the factor
  (the material needs a yield strength) and gives up some stiffness for
  it, and the history shows the largest stress of each iteration beside
  the limit. The limit is held on the voxels, away from the faces of the
  supports and loads, whose material is kept: check the shape's stresses
  in Results, where the checked body's lowest safety factor says whether
  it reaches the factor.
- The shape can reach up to half a voxel outside the design space, or stop
  as much short of it, where a side is not a whole number of voxels. Check
  the clearance to neighboring components after **Make Body**.
- The check of the shape puts each support and load on the part of the
  shape that was made from its face. A force and a pressure keep their
  original force and act through the middle of the original face, and a
  **Frictionless** face stays free to slide along itself.
- The shape follows the voxels: members thinner than about two voxels
  are not resolved, and the surface is smoothed, so the checked body's
  compliance differs from the voxels' (of the same shape, the design cut at
  the threshold) by some percent, more on a coarse grid. Give members a few
  voxels across: a smaller Voxel Size or a larger Smallest Member.
- Bodies with a bonded contact count as one piece. Bodies apart by less than a
  voxel, or in contact without being bonded, would too, so Solve refuses them:
  take a smaller Voxel Size, or bond the contact.
- A topology optimization takes no gravity (the weight would change with the
  shape) and no support that moves.
- The method and its verification (the MBB beam of the topology
  optimization papers within 1 % of its published compliance on the same
  mesh, the cantilever, the voxel analysis converging to the finite
  element one) are described in the solver's notes (`core/fea/README.md`).

### Beams and shells

A frame of long profiles or a part of thin sheet takes a fine solid mesh
and a long solve, although beam and plate theory describe it well. A
static study can model such bodies as **beams** or **shells** instead,
beside its solid bodies, all in one solve.

Pick the bodies (in the view or the Browser) and choose **Beam or Shell**
(Materials group):

- **Beam**: the body becomes a straight member along its length, through
  its centroid. Its section is the body cut across its middle; MitCad works
  out the section's area, bending stiffness about both axes, torsion
  constant and shear center itself, so any profile shape works (a BUILD
  library profile, a tube, a channel). The body must be slender: at least
  twice as long as it is wide. **Elements** divides it (10 by default);
  **Pinned Ends** lets its ends turn freely where it meets other members,
  as in a truss. A flat truss whose members all have pinned ends needs a
  support across its plane at every joint, and its members' lines must end in
  one point at each joint. Where they stop short of it, as bodies cut to fit
  do, the joint can turn between them and the truss is refused as not held
  enough: leave Pinned Ends off for one member there; its bending is then
  counted too.
- **Shell**: the body becomes a shell on its mid-surface, of the
  **Thickness** given: its two faces the thickness apart (flat faces, or
  the inner and outer faces of a bend) are found and the surface half way
  between them is meshed. A sheet metal part or any plate of even
  thickness works; a body whose mid-surface cannot be found (its faces are
  not the thickness apart) stays solid, and the results say why.
- **Solid** makes the bodies solid again.

Members whose ends reach another member are joined rigidly at the
meeting point (or pinned there, with Pinned Ends). A member's end on a
shell is joined rigidly to the shell under its section. A member's end on
a solid body follows the mean motion of the solid's face under its
section and spreads its forces over it, so the face keeps its own shape,
as it would at a real joint. A shell's free edge on a solid body is
joined rigidly to the solid along it.

Supports and loads are put on the faces as for a solid: on a beam, its
end face holds or loads its end, a long side face the whole member (a force
there is spread along it, a pressure becomes the force on that face); on
a shell, either of its two faces holds or loads the shell under it
(pressure from that side), a thin edge face the shell's edge. Beams and
shells take Fixed and Displacement supports along the global axes, forces,
pressures and gravity.

The results:

- The bodies are shown as they are in the design, colored by the beam's
  axial and bending stress (on the outside of its section) with its
  torsion's and shear forces' largest shear stress, or by the shell's
  stresses on its two faces, and moved with the beam's or shell's
  displacement. The shear stress is that of the section's worst place, so
  the color of a beam that is not round can be a little too high.
- For each member, `simulation_results` lists its stations from end to
  end with the **axial force**, the **shear forces**, the **torsion**, the
  two **bending moments**, the largest and smallest normal stress, the
  shear stress, the **combined stress** (an upper bound of the von Mises
  stress, which adds the torsion's and the shear forces' largest shear
  stresses) and the deflection: the member's diagrams. Each shell lists its
  largest von Mises stress on the bottom and the top face.
- The largest stress and the lowest safety factor in the Results panel and
  the report are those of every body: solid, beam or shell. The report
  names the body and lists each beam's and shell's largest stress.

What the values mean and their limits:

- A beam is exact for loads at its ends and spread evenly along it
  (Timoshenko's beam theory, so short deep beams shear too). Stresses near
  a joint, a hole or a change of section are the beam theory's, not the
  local peaks a solid would show.
- A shell's bending and membrane stresses are exact in the limit of a fine
  mesh, for thin and moderately thick plates alike; its stresses vary
  linearly through the thickness.
- Rigid joints and couplings make connections a little stiffer than a
  welded or bolted joint really is.
- Studies with beams or shells are static, without contacts that open,
  bolts or mesh convergence. Bonded contacts between their solid bodies
  hold them together as in a study of solids only.
- The verification cases agree with beam theory and plate theory within
  1 % (a cantilever, a portal frame with fixed and hinged bases, simply
  supported and clamped plates, thin and thick, a solid bar against its
  beam model in torsion), and a BUILD frame of two square tubes in line as
  beams agrees with the same frame as solids within 1 % in deflection and
  3 % in stress.

#### Frames from BUILD, sheet metal shells and member diagrams

- **Joints from BUILD.** Where BUILD placed a profile with a joint, the
  member's end there is joined as the joint holds it: rigid when the joint
  leaves no motion free (as BUILD places its parts), pinned when it lets
  the parts only turn. Pinned Ends then sets only the ends at no joint. A
  joint that lets a part slide (a carriage on its rail) cannot join a
  beam; the solve says which joint.
- **Sheet metal as shells.** A sheet metal body modeled as a shell takes
  its mid-surface from its sheet metal model, panel by panel and bend by
  bend, and its thickness from its Sheet Rules: leave **Thickness** empty
  (it shows "Sheet metal's"). Another body needs its thickness typed;
  without one it stays solid, and the results say why.
- **More supports and loads.** Beams and shells also take Frictionless and
  Pin supports, Displacement along other axes (by 0), and Moment, Remote
  and Bearing loads. On a beam an end face holds or loads its end; a
  bearing load on a beam is its force there. One force, moment, remote or
  bearing load on several beams, shells and solid bodies is shared among
  the faces by their area.
- **Diagrams.** In **Results**, **Quantity** offers **Axial force**,
  **Shear force 1** and **2**, **Torque** and **Bending moment 1** and
  **2** for a study with beams: each member's diagram stands on its line
  as a colored band, its largest value a tenth of the frame's size off
  it, and the beams are colored along their length by the same value. The
  numbers 1 and 2 are the section's principal axes.
- **In the Browser** each beam or shell body has a row under its study;
  its tooltip says how it is modeled and which BUILD joints are at it.
  **Edit** opens Beam or Shell on it, **Make Solid** makes it solid again.
  In the view, a study's beams are drawn as lines and its shells as their
  mid-surface outlines, with its supports and loads.

#### The lightest shape that carries the loads

With the **Target** **Lightest** you do not choose how much material to
keep. You say how safe the part has to be, and MitCad looks for the shape
that holds it with the least material:

- **Minimum Safety Factor**, right under Target, 2 at first: the loads are
  carried this many times before the material yields, in every load case.
- **Largest Displacement**: how far the loaded faces may move. Empty: not
  limited.

Everything else in Topology Settings works as with the other targets. **Check
the Shape** stays on, since the check decides: after each optimization the
shape is meshed and analyzed as a body. When it misses the factor, the
optimization goes on with a stricter limit, and when it has much to spare, with
a looser one, five rounds at the most. In each round the shape also grows
where its body is stressed too much and shrinks where it is stressed too
little, until it holds the factor with at most 5 % to spare. A shape of thin
members can end with a little more to spare: they give way all at once, so a
shape hardly lighter may already not hold. The lightest shape that held is the
result.

**Example: a wall bracket.** A bracket carries 5000 N down, 60 mm from the
wall, in structural steel with a yield strength of 235 MPa.

1. Model the space the bracket may fill: a plate 60 mm deep, 130 mm high and
   10 mm thick, and draw a small area for the load in the middle of its outer
   face (Split Face), so that the force has its own face.
2. **New Study** on the Topology tab, with the steel as **Study Material**,
   the wall side **Fixed** and the force of 5000 N on the small face.
3. **Topology Settings**: **Target** **Lightest**, **Minimum Safety Factor**
   2, **Voxel Size** 2 mm so that the plate is five voxels thick.
4. **Solve**. The status line tells the round, the iteration, the mass so far
   and the safety factor.
5. **Results** lists the mass and its share of the design space, the lowest
   safety factor beside the wanted one, the displacement and the buckling
   multiplier.

You can judge the answer by hand. The steel may be stressed to 235 / 2 =
117.5 MPa. The lightest structure for a force beside a wall is two bars at
45°, and they take 2 × 5000 N × 60 mm / 117.5 MPa = 5100 mm³, 40 g of steel.
The shape MitCad finds weighs more than that: its members have a width, they
bend a little where they meet, and the material around the wall and the
force is kept.

How to read the result:

- **The safety factor** is the lowest outside the kept regions. The lowest
  inside them, beside the supports and loads, is given on a line of its own:
  the optimization cannot change that material.
- **It does not hold:** when even the full design space does not carry the
  loads, the study stops and says which factor it reaches. Make the design
  space larger, take a stronger material or lower the factor. A shape that
  still misses the factor after the rounds, or a search you canceled, is kept
  and you can use it, but the message says that it does not hold.
- **Buckling:** a thin member pressed from its ends can give way sideways
  long before the material yields. MitCad checks the finished shape for it.
  When the multiplier is below your safety factor, a warning says so and
  marks the place while you point at it; a larger **Smallest Member** makes
  thicker members. The optimization itself does not limit buckling.
- **The voxels:** the end of the solve and **Optimization History** warn, as
  with the other targets, when the voxels make a wall thicker or thinner, fill
  a thin hole or a gap, or hold another overhang than the angle you gave.
- **Optimization History** lists the volume and the highest stress of each
  iteration, and what the check found after each round.

Limits: MitCad finds a light structure, not a proven lightest one: other
voxels or members can give another shape of nearly the same mass. The analysis
is linear. The result is only as good as the loads and the factor you give:
add a load case for every way the part is loaded. The solve takes several times
as long as with a volume to keep. To print the shape, use **Make Body** and
give the new body a **Print Strength** study: a print is weaker than solid
material.

### Print Strength: a 3D printed part as it is printed

A part printed by fused filament is not solid plastic: it has walls along
its sides, solid layers under its top and over its bottom, and infill
inside, and its layers hold together less well than a line holds in
itself. A **Print Strength** study analyzes the part that way, from the
body's print settings.

1. Give the body its print settings (3D Print workspace): the process
   with its layer height, line width, walls, top and bottom layers and
   infill, the filament, and the print orientation if the part does not
   print standing on its XY plane.
2. In the Simulate workspace, choose the **Print Strength** tab and **New
   Study** with the body selected. The study prints with the filament of
   the body's print settings; **Study Material** changes it.
3. **Print Settings** (Study group) shows each value the study
   solves with. An empty field shows the body's print settings' value
   (its tooltip says so); a value you type is the study's own and is
   marked "The study's own value" under the field. Build Direction is the
   print orientation's (else +Z) unless you choose one. Layer Shear
   Strength is 0.6 times the material's tensile strength across the
   layers unless you type one.
4. **Use in Print Settings** writes the study's own values into the
   body's print settings (the build direction as its print orientation),
   in one undo step, and the study takes them from the body again.
5. Add supports and loads as on the Static tab, then **Check** and
   **Solve**.

A study of several bodies takes the print settings and the build direction
of its first body for all of them. **Check** names a body that is printed
differently: give the study its own values in **Print Settings** when they
fit every body, or analyze that body in a study of its own.

**Results** opens on the **Print safety factor**, the lower of the two
safety factors; **Material safety factor** and **Layer adhesion safety
factor** show each one, beside the stresses and displacements of a static
study. The material's is the tensile strength over the von Mises stress;
the layer adhesion's combines the tension across the layers with the
shear along them. Both are scaled down where the part is infill rather
than shell, and both are at most 10: the legend writes "10 or more". The **Safety factor** of a static
study and the comparison with the tensile strength are not shown: they
are the solid plastic's, which infill does not reach. A note in the Results panel gives
the lowest of each, the mass of the part as printed and the filament the
print takes (its length and mass, the print's estimate) and how long it
extrudes; the study's tooltip in the Browser gives the lowest of each, and the report and
`simulation_results` the mass of the part as printed.

The material needs its tensile strength and Young's modulus across the
layers besides the usual values; Check names any that is missing. PLA,
PETG, ABS and ASA have every value the study needs, from named sources.
Their strengths are those of specimens printed solid and pulled along and
across the layers (**Tensile strength along layers** and **across layers**
in the material): the raw plastic's **Tensile strength**, which data
sheets often give, is 20 to 40 % higher. Give another material its values
(Materials); without a strength along the layers of its own the study takes
its **Tensile strength**, so type the printed plastic's there.

Limits:

- It is a linear, advisory estimate: no residual stresses, warping, voids, seams, overhang sag or
  other print defects, and no failure beyond the first.
- The strengths across the layers that come with the materials are of one
  maker's good prints, ABS and ASA printed in a chamber of 90 °C. Another PLA's
  data sheet gives half as much, and so can your printer: break a printed test
  piece before you rely on the layers. The **Layer Shear Strength** the study
  takes when you give none, 0.6 times the strength across the layers, is an
  estimate that no measurement stands behind.
- The values are those of a short load at room temperature. Under a load
  that stays on, a shelf bracket's or a hook's, plastic keeps giving: after
  1000 hours ASA has about half its stiffness left, so the part bends about
  twice as much as shown, and it breaks at a much lower load. Warmth softens
  it: PLA from about 55 °C, as in a car in the sun, ABS from about 95 °C.
  Keep the part below its material's highest service temperature.
- The walls and the top and bottom layers are found by their distance
  from the faces (on a sloped face the shell is the thicker of the walls and
  the top or bottom layers as they lie there, and wall lines overlap a
  little), not from the slicer's paths; elements partly in them
  take a blend. The automatic mesh size is usually several times the walls'
  thickness: the blend then puts the walls too far inside, and a thin part
  can show about a third too much deflection. The Results panel and the
  report say when it is so. Use a mesh size no larger than the walls'
  thickness where the result matters.
- Pulled across its layers a part is judged by the infill between its top
  and bottom layers wherever its walls do not take the load beside it.
- The infill is an effective solid whose stiffness and strength follow its
  density by laws from the literature, not from tests of your printer and
  filament; its cells are not modeled. Published tests of printed gyroid
  differ several times from each other. The strength is taken from the
  weaker of them: 20 % gyroid is counted as about 2 % as strong as solid
  plastic and 9 % as stiff.
- An infill pattern counts by its weakest direction. **Grid**,
  **Rectilinear** and **Line** are strong along their lines and upwards but
  many times weaker at 45° to the lines, which is how slicers lay them for a
  part along X or Y, so with 20 % of them nearly all of the load is on the
  walls and skins. **Concentric** and lightning carry nothing in the study.
  **Gyroid** and **Cubic** have no weak direction of that kind. A pattern
  MitCad has no values for counts as **Grid**. At 100 % every pattern is
  solid.
- Gravity loads use the solid density.
- The print time counts the extrusion only, by the wall and infill speeds
  and the filament's highest volumetric speed of the body's print
  settings: no travel, acceleration, cooling, supports or heating, so the
  print takes longer. Without those speeds no time is given.

#### Optimize Infill: more infill where the loads need it

**Optimize Infill** (Print Strength tab, the Study group's menu) finds
how many wall loops to print and where the infill should be dense, so
that the part is as stiff as it can be without using more plastic than it does now,
or, with the target Lightest, so that it carries its loads with as little
plastic as possible.

1. Set up the Print Strength study as above: material, supports, loads
   and mesh size.
2. Choose **Optimize Infill** in the Study group's menu. Every field
   shows the value it takes when you leave it empty:
   - **Target**: **Stiffest**, or **Lightest**
     ([The lightest print](#the-lightest-print-that-carries-the-loads)).
   - **Mean Infill (%)**: with the study's wall loops it sets the mass the
     result may have. Empty: the study's own infill.
   - **Levels**: how many infill densities are printed, 2 to 5.
   - **Lowest Infill (%)** and **Highest Infill (%)**: no zone is printed
     outside them.
   - **Smallest Member**: zones thinner than this are not made.
   - **Wall Loops From** and **To**: the counts tried, each for the whole
     part. The same number in both keeps it.
3. **Solve**. The status line shows the wall loop count being tried.
   **Cancel Solve** keeps the best one found so far.
4. **Results** lists the wall loops chosen, each zone's density and its
   share of the infill, how much stiffer the part is than with uniform
   infill of the same mass, both safety factors beside the uniform
   infill's, the estimated mass and filament, and every wall loop count
   tried. Choose **Infill zones** as the result to see the zones; the
   legend lists them. **Section** shows the inside.
5. **Use in Print Settings** puts the zones and the wall loops into the
   design in one undo step. The zones are an **Infill Zones** row under
   the body in the Browser
   ([Infill Zones](outputs.md#infill-zones-different-infill-in-one-body)),
   and they go to your slicer in the 3MF file.

To solve the print as it is set again, clear **Optimize When Solving**.

Limits:

- It makes the part stiffer, not necessarily stronger. When a safety
  factor is lower than with uniform infill, MitCad says so. Read both
  before you print.
- The analysis is linear, and the zones are estimates as coarse as the
  optimization's voxels. Print and test a part that matters.
- It takes one body and no gravity load, since the weight changes with
  the infill. A part so thin that its walls leave no inside has nothing to
  optimize.
- The wall loops are one number for the whole part.

#### The lightest print that carries the loads

With the **Target** **Lightest** in Optimize Infill you say how safe the
printed part has to be instead of how much plastic it may take. **Minimum
Safety Factor** (2 at first) and **Largest Displacement** (empty: not limited)
stand where Mean Infill was. For every wall loop count from **Wall Loops From**
to **To**, MitCad looks for the least infill with which both safety factors,
the material's and the layer adhesion's, reach the one you want in every load
case, and takes the count whose whole part is the lightest, its walls and skins
included. Each print is analyzed as it is printed, with its zones, and that
decides.

**Example: a printed arm.** An arm 60 mm long with a 20 × 20 mm section is
screwed to a wall at one end and carries 120 N at the other, printed lying in
PETG with two walls.

1. Give the body its print settings and make a **Print Strength** study: the
   end at the wall **Fixed**, 120 N down on the other end.
2. **Optimize Infill**: **Target** **Lightest**, **Minimum Safety Factor** 2,
   **Wall Loops From** 2 **To** 4.
3. **Solve**, then open **Results**. It lists the wall loops, the zones, the
   mass and the filament, both safety factors beside the wanted one, and how
   much less plastic the print takes than your own print settings and than the
   lightest uniform infill that holds. Under them stands every wall loop count
   with its mass and whether it holds.
4. **Use in Print Settings** puts the zones and the wall loops into the design.

Expect the dense infill beside the wall, where the arm bends the most, and the
lowest infill towards its free end.

- **Nothing holds:** when the part breaks its limit even with the highest
  infill and the most walls you allow, the study stops with the factor it
  reaches. Allow more wall loops or a higher **Highest Infill (%)**, or make
  the part thicker.
- **The least already holds:** when the lowest infill with the fewest walls
  carries the loads, your settings and not the loads decide how light the
  print is. Allow less infill or fewer walls for a lighter one.
- **Test it:** the strength of infill is an estimate from published tests that
  differ a good deal from each other. Print a part that matters and load it
  before you rely on it, and take a higher factor for a load that stays on.
- Like the lightest shape it is a light print, not a proven lightest one, from
  a linear analysis.

### Aircraft: how a model aircraft flies

An **aircraft** study tells how a fixed-wing model aircraft you have
modeled flies: how slowly it can fly and where the wing stalls first, how far
it glides, whether it is stable, and which weight to move to make it so. You
can then fly it with the keyboard or a gamepad before you build it. The study needs no
support, load or mesh, and it solves in a moment. The air resistance of a car, a case
or any other shape is not for this study:
[External Flow](#external-flow-the-drag-and-the-flow-around-a-part) gives it.

1. Open the **Simulate** workspace and its **Aircraft** tab, and press
   **New Study** with the aircraft's bodies selected. Count everything that
   flies: a battery or a motor you have modeled adds its weight.
2. **Surfaces** tells which bodies are the wing, the tailplane, the fin and
   the fuselage. Leave the control surfaces out here. If only one half is
   modeled, check **Half Is Modeled**: the results and the flights then show
   the other half too, as its mirror image. MitCad reads the span, the chord, the
   twist and the section's shape off the bodies and draws the sections on
   them. Choose a section to see its chord and twist; type another value where
   the reading is wrong. A typed value is marked as the study's own, and an
   empty field goes back to what was read.
   A wing made with **Wing** needs no reading: choose it, or its **Wing
   Structure**, in **Linked Wing**. The study then has the wing's own sections,
   also when the wing is only ribs and spars, and follows every change of it.
   The mass is that of the ribs, spars and other parts, each once. **Use Its
   Control Surfaces** takes the ailerons and flaps of the structure too. The
   panel says what is simplified: a winglet is not counted in the lift and the
   drag.
3. **Control Surfaces** (under the Study group's arrow) sets the elevator, the
   ailerons, the rudder and the flaps: by their bodies, or by where they begin
   and end along the span and where the hinge is. Those of a linked wing are
   listed at the top and need nothing more. Turn one on here to correct it.
4. **Mass and Balance** shows the mass and the center of gravity from the
   bodies' materials. Type the weighed mass and the measured center of gravity
   if you know them, and add what is not modeled, such as a battery or a
   receiver. The **stability margin** you want belongs here too.
5. **Flight Conditions** sets the speed, the height and temperature of the
   air, and whether the skin is rough, as a 3D printed one. An empty speed is
   the one with the longest glide.
6. **Solve**, then **Results**.

**The picture.** The wing, the tail and the fin are colored by how much lift
each part has left before it stalls. The part nearest to its stall is where
the wing lets go first; near the root is safer than near the tip.
**Palette** chooses the colors, as in the other studies' Results; with the
Traffic Palette the part nearest to its stall is red. The center
of gravity and the neutral point are marked. The aircraft is stable when the
center of gravity is in front of the neutral point. **Lift Band** draws the
lift along the span as lines standing on the wing.

**The sliders** change the angle of attack, the sideslip, the speed and each
control surface. The colors and the numbers under them follow at once, without
a new solve. **Solved Flight** puts the sliders back. A value outside the
range the method holds for is refused, and the panel says why.

**Which weight to move.** Under the numbers MitCad says in words which weight
to move and how many millimeters, toward the nose or the tail, to get the
stability margin you want.

**Flight Modes** shows how the aircraft swings by itself after a gust, one
motion at a time, as a moving picture. You can turn the view while it moves.
A motion that grows by itself means the aircraft is hard or impossible to fly;
a spiral that grows slowly is common and easy to correct.

**The wing's strength.** A strength study can take its loads from the aircraft
study, for a whole wing or for its spar alone:

1. Solve the aircraft study, or leave that to MitCad.
2. On the **Static** tab make a study with the bodies to analyze: the wing, its
   ribs and spars, or only the spar. They must be bodies of the wing, the
   tailplane or the fin in the aircraft study's **Surfaces**. Hold the wing at
   its root with a support.
3. In the Loads group's menu choose **Aircraft Load** and the aircraft study.
   There is nothing to pick: the load acts on the bodies the two studies share. **Solved
   Flight** is the flight the aircraft study was solved in; **Own Flight** takes
   a speed and an angle of attack of its own, for example a tight pull-up. The
   panel shows the flight's lift, drag and load factor, and the view shows the
   lift along the span as arrows, before you click OK.

A spar analyzed alone carries the whole load of its wing. With **Half Is
Modeled** only the half in the design is loaded. To compare flights, add an
Aircraft Load for each and put each in its own load case. When you change the
wing or the aircraft study, the strength study is out of date, and its next solve
calculates the aircraft study first.

The load is the air's alone. The weight is a load of its own: add **Gravity** for
it. The fuselage's own air load is left out, and the lift does not change as the
wing bends. The results and the report say so, and repeat the aircraft study's
warnings about this flight.

To see how the wing bends over several angles of attack and spar sizes, use
**Parameter Range** on the Static tab: see
[Change the design from a study](#change-the-design-from-a-flow-study-and-compare-results).

You can change the design's parameters from the study, keep results and
compare them, and try a range of values: see
[Change the design from a flow study](#change-the-design-from-a-flow-study-and-compare-results).

Limits:

- It is an estimate for model aircraft with stiff wings in air, up to the
  first stall. Whole aircraft were not compared with measurements.
- The real stall speed can be higher than told, which is the unsafe side: about
  5 % with a well cambered wing, 10 to 15 % with little or no camber. Leave a
  margin.
- The neutral point is less sure for a thin symmetric tail. When the two
  sources of section data disagree, MitCad marks both ends of the range and
  counts the advice from the front one, the safe side.
- **Rough Surface** adds drag only. The stall speed told is a smooth wing's:
  with a rough skin the real one can be 10 to 20 % higher.
- A swept flying wing without a tailplane balances at less lift than told, so
  the real one flies up to about 30 % faster or needs its elevator turned up.
  MitCad says so in the results. Leave elevator travel to spare.
- Very small or slow aircraft are uncertain, and below a certain size the
  study gives no result and says so.
- The control surfaces count as sealed at the hinge. An open gap of 1 % of the
  chord (1 mm on a tail of 100 mm) leaves about 76 % of their effect, so they
  need about 30 % more deflection than told, and reach their largest one
  sooner. Tape over the gap closes it.
- The fuselage's drag is that of a smooth skin. Where its end is cut off, the
  suction behind it is counted too. Wing joints, hatches and a rough skin can
  make its friction up to 2.5 times as large; **Rough Surface** counts the
  whole aircraft's skin as rough.
- Left out: the propeller's stream over the wing, the ground's effect, the
  flow where the wing meets the fuselage, and flutter.

#### Test Flight: fly the design with the keyboard or a gamepad

**Test Flight** flies the study's aircraft in the 3D view, over a ground of
lines with a horizon. It needs no solve. A panel opens under the view, and the
flight waits, paused, until you press **Play** or Space.

- **Height**, **Speed** and **Wind** are how the flight starts. The speed
  **Balanced** is the one the aircraft flies at when you touch nothing. They
  are kept with the study.
- **Propeller** takes a solved propeller study whose propeller pulls the
  aircraft. With **None** it is a glider. With the throttle closed the
  propeller stands still and brakes, so the glide is steeper than without it.
  Choose **None** to see how the aircraft glides with a folding propeller.
- **View**: **Chase** follows the aircraft, **Ground** is a pilot who stands
  in the field. The dark or light spot on the ground is the place right under
  the aircraft.
- The panel shows the speed, the height and the angle of attack, and
  **Stalled** while a part of the wing or tail is stalled.

| Key | What it does |
|---|---|
| Down arrow, Up arrow | Nose up, nose down, as a stick pulled back and pushed forward |
| Left arrow, Right arrow | Roll to the left, to the right |
| A, D | Rudder to the left, to the right |
| W, S | More throttle, less throttle (with a propeller) |
| Space | Play or pause |
| Esc | Close |

**Up Arrow Raises the Nose** swaps the two arrows. The controls move
gradually and go back to the middle when you let go; the throttle stays. The
keys work while the 3D view has the keyboard. The flight pauses when you click
into a field or another window.

You can fly with a **gamepad** instead. Plug it in before or during the flight;
its name then appears in the panel, and the keys go on working.

| Gamepad | What it does |
|---|---|
| Right stick back, forward | Nose up, nose down |
| Right stick to the left, to the right | Roll to the left, to the right |
| Left stick to the left, to the right | Rudder to the left, to the right |
| Left stick forward, back | More throttle, less throttle (with a propeller) |
| Start | Play or pause |

The aircraft follows the sticks at once. **Up Arrow Raises the Nose** changes
the arrows only. On Linux gamepads need the SDL 3 library of your distribution
(for example the package libsdl3-0). On Windows and macOS you need nothing else.

The flight ends when the aircraft touches the ground, and the panel says how
fast it was. **Reset** starts again. A flight never changes the design.

Limits: a stall and a spin are only roughly right, and spins were not compared
with real ones. The balanced start holds the speed and the nose, not the roll:
with the propeller running its torque rolls the aircraft slowly, and you hold it
with the ailerons. The air is as dense at every height as the study's: at
1000 m real speeds are about 5 % higher, at 120 m under 1 %. There is no
take-off, landing or rolling, and no gusts or rising air.

### External Flow: the drag and the flow around a part

An **external flow** study puts the bodies in a steady flow of air, water or
another fluid and gives the drag, the lift and the flow around them, like a
small wind tunnel or water tunnel. It needs no material, support, load or mesh.

It solves the flow *around* bodies. It does not solve the flow *inside* a pipe,
a valve or a manifold, as it has no inlet or outlet, nor a water surface with its
waves, as around a boat's hull.

The study was called Airflow, and its settings Wind, before. A design with an
Airflow1 study opens as it was, and Command Search still finds the commands by
those names.

1. On the **External Flow** tab of the Simulate workspace, choose **New Study**
   with the bodies selected.
2. **Incoming Flow**: where it goes to (along an axis of the design, onto a face
   you pick, along a picked axis or edge, or **Custom**), its speed, the fluid
   (air at a temperature and a height, water, or a fluid by its density and
   viscosity), and a **Ground** that moves with the flow, a gap below the
   bodies, as under a car. An arrow in the view shows the fluid and
   its speed, such as "Water 2 m/s".
   In air the temperature is the one at the height you give, and stays at 15 °C until
   you change it. High up it is colder, about −4.5 °C at 3000 m: at 15 °C the
   air there, and with it the drag, comes out 7 % too low.
3. **Detail** in the same panel: **Quick**, **Normal** or **Fine**. The lines
   under it say how many cells the fluid is divided into, the memory they need
   and, after your first solve, the longest time a solve takes.
4. **Solve**. It takes minutes on a graphics card and much longer on the
   processor. The view shows the flow as it develops, and the status line says
   how far it is. The solve ends by itself when the drag settles. **Cancel
   Solve** keeps the flow so far, unless you stop it right after the start.

**Results** gives the drag, lift and side force with their coefficients, and
how often vortices leave the bodies. These forces are means over time. Behind
many bodies the force across the flow swings from side to side, and its mean
can be zero while the swing is a quarter of the drag. For strength or vibration
use the **Largest force across the flow**, which the panel shows beside them. When
the force across the flow swings too slowly to tell how often, a warning says so: the bodies can still
vibrate. You choose the picture:

- **Pressure** colors the bodies, and the streamlines are plain. **Flow speed**
  colors the streamlines, and the bodies are plain. The legend is always that
  of the colors you see.
- **Lines** sets how many streamlines there are, **Thickness** and **Opacity**
  how they are drawn. **Arrows** puts arrowheads on them that point where the
  flow goes. **Animate** moves dots along them, faster where the flow is faster.
- **Vortices** draws surfaces around the places where the flow turns. A lower
  **Strength** shows weaker ones; the panel says so when no vortex is as strong
  as the Strength asks.
- **Section** colors a plane through the flow beside the bodies. The chart
  **Pressure around the section** shows the pressure coefficient around each body
  the plane cuts, from its front (0) to its end (1) along the flow. Negative
  values, where the flow sucks, are on top, as is usual for a wing, and the upper
  and the lower side have a curve each. The chart follows **Across** and
  **Position**.
- **Probes**: click a body, and a probe reads the flow's speed and pressure a
  little off its surface (**Probe Distance**). OK keeps the probes with the
  study.
- **Path**: click its row, then pick edges of the bodies or curves of a sketch
  that meet end to end.
  The chart **Along the path** shows the pressure or the flow speed over the
  distance from the path's start, which the view marks. A sketch line behind a
  wing reads the flow there. The curve has a gap inside a body and outside the
  solved space.
- **Range** and **Bands** set the legend's colors, and **Palette** chooses
  them, as in the other studies' Results.

The study's report has the picture as you set it, and both charts while Section
and Path are on.

When you change the flow or the design, the results stay as they were, marked
out of date, until you press Solve.

**What the drag is worth.** The drag is compared with published values only
for very small or slow bodies: a ball and round bars at Reynolds numbers from
20 to 100, where it is within about 10 %. In air that is a ball of 1 mm at
1 m/s. A result outside that range says "Not checked at this speed and size.
The real drag can be very different." That is the case for nearly everything,
a car or a bicycle too: use it to see where the flow goes, not as the real
number. Nothing shows yet that it tells rightly which of two shapes has the
smaller drag.

Thin parts need smaller cells: a wire, a guard's bars or a small body beside a
large one comes out with far too much drag on a cell or two. The study then
says "Not checked" with the name of the first such body.

Limits:

- The fluid has one density. Speeds above 0.3 times the speed of sound (about
  100 m/s in air) are refused.
- The bodies stand still and stiff in a steady flow: nothing turns, bends or
  flutters.
- The surfaces are smooth and the flow comes in without turbulence.
- Walls and gaps thinner than two or three cells are not seen as they are.
- The lift and the stall of a wing at flying speeds are not for this study.
- The flow inside a pipe, a valve or a manifold is not solved: the study has no
  inlet or outlet.
- A water surface and its waves are not solved: a boat's hull gets the drag of a
  body deep under water.

### Cooling: how warm parts get in air

A **cooling** study tells how warm bodies get that give their heat to the air: a
heat sink, a case with a board in it, a motor's housing. The air may stand still,
so that only the warm air's own rise moves it, or a wind or a fan moves it.

The Simulate workspace has no tab for it yet. You can set one up and solve it
through an [assistant connected to MitCad](connect-an-ai-assistant.md#connect-an-ai-assistant) or a script, and
solve a study a design already has with `mitcad-cli simulate`.

What you give:

- **The heat**: how many watts a body makes, or the temperature it is held at.
- **The air**: its temperature, the height above the sea, a wind if there is one,
  and which way is down. A heat sink on its side cools differently.
- **Fans and vents**: a flat face of the case for each. A fan needs its curve from
  the data sheet: the pressure at each flow, or a [fan
  study](#fan-studies-pressure-flow-and-thrust) of the fan you modeled. A vent needs the share of its face
  that is open. Model the case's wall closed there; the study opens it.
- **The materials**: every body needs one with a thermal conductivity.
- **The surface**: bare metal radiates little heat, painted or anodized metal and
  plastic a lot. MitCad goes by the material; give the emissivity yourself for
  painted or anodized metal (about 0.9).

What you get: each body's highest and mean temperature, the temperatures on the
surfaces and in the air, the way the air goes, the heat through each face, the
fan's flow and pressure, and the **thermal resistance** in K/W: how many degrees
warmer the hottest spot gets for each watt. You can also give the found heat
transfer coefficients to a thermal study, in place of a guess for its
convection.

**What the temperatures are worth.** They have not been compared with measured
heat sinks yet, so every result says "Not checked against measured heat sinks of
this size and warmth." Use them to see where the heat goes and which of two
shapes is likely better, leave room, and measure the real thing.

Thin fins and narrow gaps need small cells: two cells through a fin and four
across a gap. A warning says when they are missing.

Limits:

- You get the temperatures at the end, not how long the warming takes.
- Bodies that touch pass their heat on as if they were one piece. A real joint
  without thermal paste or a pad is worse.
- Surfaces radiate to the surroundings, but not to each other, nor inside a case.
- Nothing stands near the bodies but what the study has, and walls and tables
  around have the air's temperature.
- Above about 120 °C over the air's temperature the results are rough.
- Eddies smaller than the cells are left out. In a fast wind or behind a fan the
  real cooling is often better.
- A fan blows evenly and straight, without swirl or a hub.

### Propeller studies: thrust, torque and power

A **propeller** study estimates the thrust, the torque and the shaft power
of a propeller you have modeled, at the rotation speed and the flight speed
you give. MitCad reads the blades off your bodies: their count and, along
the radius, their chord and twist. There is no mesh to set up, and the
bodies need no material. [**Propeller**](create-features.md#propeller) in the
Solid tab makes such bodies from a diameter, a pitch and a few sections.

1. On the **Propeller** tab choose **New Study**. Select the propeller's
   bodies first, or select nothing for every visible body.
2. Choose **Propeller Operating Point**. Give the **Rotation Speed**, and
   the **Flight Speed** if the propeller moves along its axis. The height
   above the sea and the temperature set the air.
3. Check **Blades as read**: the number of blades, the diameter, which way
   the propeller turns, and a list of sections with their radius, chord and
   twist. Click a row to see that section on the blade.
   The edge nearer the blades' thickest part is taken as the front one. Blades
   of bent sheet, equally thick all along, are taken to pull to the side they
   are bent to; flat ones lead with a round edge where the other one is cut off
   square. If the rear edge is thick, one edge is round and the other square, or
   both are alike, the panel asks you to check the direction.
4. If something is read wrongly, set it right at the bottom of the panel:
   pick the axis, turn the direction round, or give the radius where the
   blades start. A propeller that really runs with its rear edge ahead needs
   more power than calculated, and the panel says how much.
5. Choose **Solve**. It takes a few seconds.

**Propeller Results** colors the blades by the thrust along the radius or
by the angle of attack, with a legend, in the colors **Palette** chooses,
and an arrow shows the thrust. The
panel has the numbers, one curve at a time (a ring marks your operating
point), what makes the numbers less sure, and what the estimate leaves out.
Standing still the propeller has a **figure of merit** in place of an
efficiency. An inch design shows pounds-force, pound-feet and horsepower.

**How near it comes.** Against twelve measured model propellers of 9 in, the
thrust and the shaft power came mostly within 30 %, at some points about 35 %
off, too high or too low. Leave a margin when you choose a motor.

**The blades' strength.** A static study can take its loads from a turning
propeller. On the **Static** tab, in the Loads group's menu:

- **Rotation** is the centrifugal force of the study's bodies
  ([Set up a study](#set-up-a-study)).
- **Propeller Load** is what the air does to the blades at the operating
  point of a propeller study of the same bodies.

### Wind turbine studies: power from the wind

A **wind turbine** study estimates what an open rotor takes from a steady
wind: the shaft power, the torque and the thrust at a wind speed and a rotation
speed you give, the rotation speed that is best in that wind, and whether the
rotor starts by itself. Any rotor with its axis along the wind will do: one you
have modeled, a propeller, or the **Wind Turbine** that
[**Propeller**](create-features.md#propeller) in the Solid tab makes. MitCad
reads the blades off your bodies as in a [propeller
study](#propeller-studies-thrust-torque-and-power). There is no mesh to set up,
and the bodies need no material.

1. On the **Wind Turbine** tab choose **New Study**. Select the rotor's bodies
   first, or select nothing for every visible body.
2. Choose **Wind Turbine Operating Point**. Give the **Wind Speed** and the
   **Rotation Speed**. The height above the sea and the temperature set the air.
3. Look at the view: an arrow shows where the wind blows, another which way the
   rotor turns. MitCad takes the wind from the side where it gives this rotor
   more power. If yours comes from the other one, check **Wind from the Other
   Side** at the bottom of the panel. The axis, the direction of rotation and
   the radius where the blades start can be set right there too.
4. Check **Blades as read**: the number of blades, the diameter, which way the
   rotor turns, seen from behind and looking into the wind, and the sections.
   If the blades are cambered the wrong way for the wind, the panel says so:
   they bulge toward it, as a propeller's do. A turbine's blades bulge away
   from the wind and give more.
   The edge nearer the blades' thickest part is taken as the front one. Of blades
   equally thick all along, such as **Curved Plate** makes, it is the round edge
   where the other one is cut off square, whichever way they are bent. The panel
   then asks you to check the direction, and also when both edges are alike, where
   nothing tells the front one. If it is wrong, turn the direction round.
5. Choose **Solve**. It takes a few seconds.

**Wind Turbine Results** colors the blades by the power along the radius or by
the angle of attack, and shows the wind and the rotation. The panel has the
numbers, one curve at a time, what makes the numbers less sure, and what the
estimate leaves out.

What the numbers mean:

- **Shaft power** is the rotor's own. The generator, a gearbox and the bearings
  take their part of it. It is negative when the rotor has to be driven at this
  speed.
- **Power coefficient** is the share of the power in the wind that the rotor
  takes. No open rotor can take more than 59 %, and a small one that takes
  35 % is good.
- **Tip speed ratio** is how many times faster than the wind the blade tips
  move. The best power belongs to one tip speed ratio, so a rotor should turn
  faster in a stronger wind.
- **Best rotation speed** is where the power is highest in the wind you gave.
  Choose the generator and its load so that the rotor runs near it.
- **Rotation speed without a load** is what the rotor would reach with nothing
  to hold it. Make sure that it stands that.
- **Starting torque** is what the wind turns the standing rotor with. When it
  is negative, the wind turns it the wrong way. A rotor starts only when this
  torque is larger than what the bearings and the generator hold against it.
- **Stalled share** is the share of the blades where the air has come off.

The curves: the power coefficient over the tip speed ratio; the power over the
wind speed at your rotation speed, and at each wind's best rotation speed.

**How near it comes.** It was compared with three measured rotors:

- A small turbine of 0.8 m, near its best speed: the power came out 9 to 18 %
  too low, the thrust 3 to 10 % too low.
- A turbine of 10 m at a held rotation speed: the power 9 % too low in a light
  wind, 33 % too high shortly before the blades stall, and up to 65 % too high
  once they have. Do not trust the power where a large share is stalled.
- A propeller of 1.22 m that the wind drives: only roughly, the thrust 17 to
  37 % too low, the torque from 31 % too low to 48 % too high.

The starting torque was not compared with measurements.

MitCad refuses, and says why, a study without wind, bodies on which it finds no
separate blades, a rotor with a ring round its tips, and blade tips faster than
0.7 times the speed of sound. Left out are the tower, gusts, wind from the
side, other turbines nearby, ducts, turbines with an upright axis, the control
of the blades' angle, noise and the yield of a year. A strength study cannot
take a wind turbine's load.

### Fan studies: pressure, flow and thrust

A **fan** study estimates what a fan you have modeled does at a rotation speed:
the pressure it makes at each flow, the shaft power it takes, its efficiency, and
the thrust with which a ducted fan stands. It takes an axial fan in its frame, a
ducted fan or a blower: one that [**Fan**](create-features.md#fan) in the Solid
tab makes, or one of your own. There is no mesh to set up, and the bodies need no
material.

1. On the **Fan** tab choose **New Study**. Select the fan's bodies first, or
   select nothing for every visible body. The study needs the rotor and its
   housing, and a blower's lid too: the gap between them decides much of the
   pressure. The rotor must be one body.
2. Choose **Fan Operating Point** and give the **Rotation Speed**. The height
   above the sea and the temperature set the air.
3. Check **Fan as read**: the type, the number of blades, the diameter, the gap
   and the blades' angles. In the view one arrow shows where the air enters and
   another which way the fan turns. The axis, the direction and the gap can be set
   right at the bottom of the panel.
4. Choose **Solve**. It takes a few seconds.

**Fan Results** has the numbers, one curve over the flow at a time, what makes the
numbers less sure, and what the estimate leaves out. The bodies are not colored.

What the numbers mean:

- **Best flow** is where the efficiency is highest; the pressure, the power and the
  torque beside it belong to that flow. Choose a fan so that it works near it.
- **Pressure** is the static one, what the fan holds against a grille, a filter or
  a heat sink.
- **Highest pressure** is the most it can hold, and **Flow without pressure** what it
  moves with nothing in its way. In a device it does neither: it works in between,
  where its curve meets what the device needs.
- **Shaft power** is the rotor's own. The motor takes more.
- **Standing thrust** is that of a rotor in a duct, blowing into free air with
  nothing before it.

**In a cooling study** a fan can take the curve of a fan study of the same design, in
place of one from a data sheet ([Cooling](#cooling-how-warm-parts-get-in-air)).
When the fan changes, the cooling is out of date too.

**How near it comes.** It was compared with fans measured by others:

- **Axial fans**, three rotors. On one the pressure came out between 3 % too low and
  16 % too high in its working range, and part of the method was chosen on it. On
  the second the pressure came out 16 % too high, on the third 37 % too low. Near
  the flow without pressure it can be nearly twice the real one; that was calculated
  with the same equations, but not by MitCad.
- **Ducted fans**, two, standing. On the large one the thrust came out up to 7 % too
  low with steep blades and up to 30 % with flat ones, and the power 10 to 32 % too
  low. On the small one the duct raised the thrust by 0 to 12 %, where 20 to 37 %
  were measured.
- **Blowers**, two wheels with blades curved backward. On one the pressure came out
  between 12 % too low and 10 % too high up to a little past the best flow, and up to
  38 % too high toward the flow without pressure. On the other it came out 16 to 36 %
  too low at half to four fifths of that flow, and 38 % too low near a closed outlet.
- Blades curved forward, wheels without a housing, rings at the blade tips and
  stators behind the rotor were compared with no measurement. The results say so
  when your fan has one.

So use it to compare two shapes of a fan, and to see roughly what one will do. Leave
room, and measure the real one.

MitCad refuses, and says why, a study without a rotation speed, bodies on which it
finds no fan, an axial rotor without its housing when no gap is given, a rotor that
touches its housing, and blade tips faster than 0.7 times the speed of sound. Left
out are noise, grilles and filters, what stands close before the inlet, a blower's
second inlet, several rotors behind each other and the motor.

### Pump studies: flow, head and power of an impeller

A **pump** study estimates what a centrifugal pump impeller you have
modeled does in water or another liquid: the flow it pumps best, the head
it gives there, the shaft power it takes, its efficiency, and the suction
head it needs. MitCad reads the blades off your bodies: their count,
their angles, and the channel's diameters and widths. There is no mesh to
set up, and the bodies need no material.

On the **Pump** tab choose **New Study**, then **Pump Operating Point**,
then **Solve**. The Operating Point panel shows the impeller as MitCad
reads it: its blades and, at the inlet and the outlet, the diameter, the
width, the blade angle and the blade thickness. If the axis is not found,
pick it at the bottom of the panel.

What to give:

- **The bodies** of one impeller: the hub plate, the blades and the shroud
  if it has one, as one body or several. Leave the shaft and the casing
  out.
- **The rotation speed.**
- **The liquid**: water at a temperature, or a density and a viscosity.
- **The wear ring's gap**, if it is not the usual 0.25 mm.
- **The surface roughness**: 0.05 mm, the default, is a smooth wall. Give
  about 0.1 mm for a painted casting and 0.25 mm for raw cast iron, which
  can take 7 to 18 % off the efficiency.
- **The casing's throat area**, the smallest section of the volute, if you
  know it. Leave the field empty for a casing that suits the impeller; the
  results then say so and give its area. A real casing moves the best flow,
  so give the area when you can. The results warn when it is far from the
  area that suits the impeller.

**Pump Results** shows the numbers and one curve over the flow at a time.
In the view two arrows at one blade show how the liquid moves relative to
it: one where it meets the blade at the inlet, one where it leaves at the
outlet. The dashed line beside each is the blade's own direction. The
closer the two are at the inlet, the more smoothly the liquid enters. The
bodies are not colored.

What the numbers mean:

- **Head** is how high the pump lifts the liquid, in meters. It does not
  depend on the liquid's density; the pressure rise does.
- **The best flow** is where the efficiency is highest. It comes with a
  range, because the shape alone does not tell it exactly.
- **NPSH** is the suction head, above the liquid's vapor pressure, at
  which the pump has lost 3 % of its head. It is a range too. Bubbles
  form, and can wear the blades, at a higher suction head than this.

Limits:

- It is an estimate for one radial impeller at steady speed. On ten
  measured impellers with a shroud the head at the best flow came out
  between 3 % too low and 21 % too high, and the efficiency between 13
  points too low and 9 points too high. The method was adjusted once with
  these measurements known, so another pump can lie farther off. In a casing with a very small throat whose area is not
  given, the efficiency came out 26 points too high.
- The shaft power at the best flow came out between a third too low and a
  quarter too high, and it still grows at larger flows. Choose a motor with
  room for both.
- The best flow is the least sure number: in ordinary casings it came out
  between half and 1.3 times the measured one.
- An impeller without a shroud loses liquid over its blades. That is not
  counted, so its efficiency comes out far too high: 30 points on the one
  measured, its head 11 % too low.
- The curves end at half and at 1.25 times the best flow. Toward half the
  best flow the measured head was up to 20 % lower than the curve on three
  of the pumps.
- One wear ring is counted, at the suction opening. An impeller with balance
  holes has another behind it and leaks more: its efficiency is 2 to 12 %
  lower and its flow up to 17 % smaller.
- Liquids up to 255 mm²/s are taken; those thicker than water were
  compared with measurements on one pump only.
- Left out: liquid that turns before the impeller, backflow at low flow,
  gas or solids in the liquid, several stages, splitter blades, vaned
  diffusers, the forces on the shaft, and the motor.

### Change the design from a flow study, and compare results

A propeller, wind turbine, fan, pump, external flow or aircraft study can list the parameters
of your design that matter for it, such as a propeller's pitch. You can then
change them from the study, keep each result, and let MitCad try a range
of values. The commands are on each flow study's tab, and in the groups' menus
on the **Static** tab.

- **Changing a parameter**: in **Design Parameters**, or in the section of
  the same name at the end of the Results panel, choose **Add Parameter**,
  then the parameter, and type its value. This changes the design itself, as in
  the Parameters window, and can be undone. A study you have solved once is
  then solved again at once, except an external flow, which waits for **Solve**. A
  parameter that follows an expression
  cannot be changed here; MitCad tells you which one to change instead.
- **Keep Result** stores the present result under a name: its numbers,
  its curves, and the parameter values and settings it was solved with.
  Kept results are saved with the design. They do not include the picture
  of the flow or a mesh.
- **Compare Results** puts the kept results and the present one side by
  side in a table, and one curve of each in a chart. Each kept result is
  also a row under its study in the Browser. In the panel you can rename or
  delete it.
  Settings that differ between them, such as the rotation speed, are
  marked, because the numbers then do not differ by the design alone.
- **Use These Values** puts the parameter values of a kept result back
  into the design. One undo takes them away again.
- **Parameter Range** solves the study for several values of one or two
  parameters, from a first to a last one, in the steps you give. It works on a copy, so your
  design does not change. MitCad tells you before the start how many steps
  there are and, once the study has been solved, about how long they take.
  You can stop it; the finished steps stay. A value your design cannot be
  built with is listed with the reason. Pick the number that matters to
  you, and MitCad shows the step where it is highest or lowest; Use These
  Values takes that step into the design.

**A static study** has the same commands. Its table has the largest displacement,
the largest von Mises stress and the lowest safety factor of each load case, and
the bodies' mass. Its Parameter Range also takes the angle of attack or the speed
of an [Aircraft Load](#aircraft-how-a-model-aircraft-flies), with that flight's
lift, drag and load factor in the table. So the angle of attack by the diameter of
a spar is one range: the chart draws the number you choose over the first value,
with one line for each value of the second. Use These Values puts the size into the
design and the angle or the speed into the load; one undo takes both away.

An external flow takes minutes for each step, and the steps are solved one at a
time. Try a range with few steps first. The last range of a study is kept
until you close the design; keep the results you need.

### On the command line

`mitcad-cli simulate <design> <study>` solves a study without the window
and prints the results in brief; `--cache <folder>` keeps them in a
results folder, `--vtk <file.vtu>` writes a load case's results (an
external flow's fluid or a cooling study's air: `--vtk <file.vtm>`),
`--report <file.html>` the study's report in millimeters, newtons and
megapascals (see [Command line](command-line.md#command-line)).
`--time <seconds>` chooses the time of the VTK file of a thermal study over
time (without it the file has the end) or the moment of a drop test (without
it the highest stress of the whole time).
`--range "Pitch=120 mm:180 mm:5"` solves a propeller, wind turbine, fan, pump,
external flow, aircraft or static study for five values of a parameter it lists, and
prints the numbers of each. A static study also takes the angle of attack or the
speed of an Aircraft Load by the load's name: `--range "Aircraft1.angle=0:10:5"`.
