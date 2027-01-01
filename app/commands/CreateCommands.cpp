// SPDX-License-Identifier: MIT
// The CREATE group of the SOLID tab (U4), in menu order.
#include "Commands.hpp"

#include "../framework/CommandRegistry.hpp"
#include "CommandFactories.hpp"

namespace mitcad {

void registerCreateCommands(CommandRegistry& registry, const CommandContext& context,
                            const CommandDef& createSketch) {
  using namespace cmd;
  registry.add(newComponentCommand(context));
  registry.add(createSketch);
  // The menu's sections (CommandDef::section, mitcad#579): from profiles,
  registry.add(extrudeCommand(context));
  registry.add(revolveCommand(context));
  registry.add(sweepCommand(context));
  registry.add(loftCommand(context));
  registry.add(ribCommand(context));
  registry.add(webCommand(context));
  registry.add(embossCommand(context));
  // on a body's faces (Plastic Feature: mitcad#459),
  registry.add(holeCommand(context));
  registry.add(threadCommand(context));
  registry.add(plasticCommand(context));
  // the primitives,
  registry.add(boxCommand(context));
  registry.add(cylinderCommand(context));
  registry.add(tubeCommand(context)); // mitcad#5761
  registry.add(coneCommand(context)); // mitcad#2239
  registry.add(sphereCommand(context));
  registry.add(torusCommand(context));
  registry.add(coilCommand(context));
  registry.add(helixCommand(context));
  registry.add(pipeCommand(context));
  registry.add(wingCommand(context)); // mitcad#6185
  registry.add(wingStructureCommand(context)); // mitcad#7196
  registry.add(propellerCommand(context)); // mitcad#7254
  registry.add(fanCommand(context)); // mitcad#8138
  // the curve tools' Intersection Curve (mitcad#1405), Helix Curve
  // (mitcad#1777) and Isoparametric Curve (mitcad#2522),
  registry.add(intersectionCurveCommand(context));
  // Projected Curve (mitcad#4962): an intersection_curve of sketch curves
  // and faces, edited in its own panel (editsMade).
  registry.add(projectedCurveCommand(context));
  registry.add(helixCurveCommand(context));
  registry.add(isoparametricCurveCommand(context));
  // the Pattern submenu and Mirror, Envelope (mitcad#1276); the Machine
  // Elements submenu (Gear, Pulley) follows from
  // MainWindow::registerCommands.
  registry.add(rectangularPatternCommand(context));
  registry.add(circularPatternCommand(context));
  registry.add(pathPatternCommand(context));
  registry.add(pointPatternCommand(context));
  registry.add(tablePatternCommand(context)); // mitcad#2691
  registry.add(mirrorCommand(context));
  registry.add(envelopeCommand(context));
  // Form (mitcad#1757): a section of its own before the Machine Elements.
  registry.add(formCommand(context));
  // Boundary Fill (mitcad#2149): the space solids, surfaces and planes
  // close off, filled; its places are the layout's (after Thicken).
  registry.add(boundaryFillCommand(context));
  // Cell Grid (mitcad#2238): its place is the layout's (after Hole).
  registry.add(cellGridCommand(context));
  // Split for Print Bed (mitcad#2691): its place is the layout's (3D
  // Print's Prepare group, after Print Analysis).
  registry.add(splitForBedCommand(context));
  // Blend Curve (mitcad#3116): its place is the layout's (the Curves
  // submenu, after Isoparametric Curve).
  registry.add(blendCurveCommand(context));
  // 3D Equation Curve (mitcad#3222): its place is the layout's (the Curves
  // submenu, after Helix Curve).
  registry.add(equationCurve3dCommand(context));
  // Curve on Face and Offset Curve (mitcad#3532): their places are the
  // layout's (the Surface tab's Curves group).
  registry.add(curveOnFaceCommand(context));
  registry.add(offsetCurveCommand(context));
  // Composite Curve (mitcad#3866): its place is the layout's (the Curves
  // submenu, after Blend Curve).
  registry.add(compositeCurveCommand(context));
  // Print Regions (mitcad#3837): its place is the layout's (3D Print's
  // Prepare group, after Split for Print Bed).
  registry.add(printRegionsCommand(context));
  // Curve Through Points (mitcad#4130): its place is the layout's (the
  // Curves submenu, after Composite Curve).
  registry.add(curveThroughPointsCommand(context));
  // Support Regions (mitcad#4406): its place is the layout's (3D Print's
  // Prepare group, after Print Regions).
  registry.add(supportRegionsCommand(context));
  // Infill Zones (mitcad#6068): only to edit one, not offered.
  registry.add(infillZonesCommand());
  // Silhouette Curve (mitcad#7003): its place is the layout's (the Surface
  // tab's Curves group, after Intersection Curve).
  registry.add(silhouetteCurveCommand(context));
}

} // namespace mitcad
