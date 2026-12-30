// SPDX-License-Identifier: MIT
// Port patch 7254 (mitcad#7254): the splits of a reversed solid in a
// compound keep their material inside.
//
// Bars that run into a round hub, some of them reversed solids whose shell
// is turned the other way (the material is inside all the same, as
// BRepLib::OrientClosedSolid leaves a solid it turned), in one compound.
// Without the patch the union of the hub and such a compound gave the hub
// back without the reversed bars, valid and without an error; a bar that is
// the argument itself was joined.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAlgoAPI_BooleanOperation.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <NCollection_List.hxx>
#include <TopAbs_Orientation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Solid.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>

#include "port_test.hpp"

namespace {

constexpr double kPi = test::kPi;
constexpr double kHub = 20.0;    // the hub's radius
constexpr double kHeight = 32.0; // and height
constexpr double kBar = 7.0;     // a bar's radius
constexpr double kFrom = 10.0;   // its ends from the hub's axis
constexpr double kTo = 60.0;

TopoDS_Shape hub() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0.0, 0.0, -0.5 * kHeight), gp_Dir(0.0, 0.0, 1.0)), kHub, kHeight)
      .Shape();
}

// The bar at `angle` round the hub; `reversed`: the same material as a
// reversed solid with its shell turned the other way.
TopoDS_Shape bar(double angle, bool reversed) {
  const gp_Dir along(std::cos(angle), std::sin(angle), 0.0);
  const gp_Pnt start(kFrom * along.X(), kFrom * along.Y(), 0.0);
  const TopoDS_Shape made = BRepPrimAPI_MakeCylinder(gp_Ax2(start, along), kBar, kTo - kFrom).Shape();
  if (!reversed) {
    return made;
  }
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  for (TopExp_Explorer shell(made, TopAbs_SHELL); shell.More(); shell.Next()) {
    builder.Add(solid, shell.Current().Reversed());
  }
  return solid.Reversed();
}

TopoDS_Shape compound(const std::vector<TopoDS_Shape>& shapes) {
  BRep_Builder builder;
  TopoDS_Compound made;
  builder.MakeCompound(made);
  for (const TopoDS_Shape& shape : shapes) {
    builder.Add(made, shape);
  }
  return made;
}

TopoDS_Shape combined(BRepAlgoAPI_BooleanOperation&& operation, const TopoDS_Shape& object, const TopoDS_Shape& tool) {
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(object);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.Build();
  CHECK(operation.IsDone() && !operation.HasErrors());
  return operation.IsDone() ? operation.Shape() : TopoDS_Shape();
}

// What a bar shares with the hub: its section's strips, each from the bar's
// end to the hub's round side.
double shared() {
  constexpr int kSteps = 20000;
  double sum = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    const double t = kPi * (i + 0.5) / kSteps;
    const double y = kBar * std::cos(t);
    const double width = kBar * std::sin(t);
    sum += 2.0 * width * width * (std::sqrt(kHub * kHub - y * y) - kFrom);
  }
  return sum * kPi / kSteps;
}

void check(const char* what, const TopoDS_Shape& result, int solids, double expected) {
  const double volume = port::volume_of(result);
  std::printf("%s: %d solids, %.4f mm3 of %.4f\n", what, port::count_of(result, TopAbs_SOLID), volume, expected);
  CHECK(port::valid(result));
  CHECK(port::count_of(result, TopAbs_SOLID) == solids);
  CHECK(std::abs(volume - expected) <= 1.0e-5 * expected);
}

void test_reversed_solids_in_a_compound_are_joined() {
  const double hub_volume = kPi * kHub * kHub * kHeight;
  const double bar_volume = kPi * kBar * kBar * (kTo - kFrom);
  const double overlap = shared();
  CHECK(bar(0.0, true).Orientation() == TopAbs_REVERSED);
  CHECK(std::abs(port::volume_of(bar(0.0, true)) - bar_volume) <= 1.0e-6 * bar_volume);

  const double third = 2.0 * kPi / 3.0;
  // One bar off the hub's seam; one across it; three, all turned or some.
  const std::vector<std::vector<TopoDS_Shape>> tools{
      {bar(1.0, true)},
      {bar(0.0, true)},
      {bar(0.0, true), bar(third, true), bar(2.0 * third, true)},
      {bar(0.0, false), bar(third, true), bar(2.0 * third, false)},
      {bar(0.0, false), bar(third, false), bar(2.0 * third, false)}};
  for (const std::vector<TopoDS_Shape>& bars : tools) {
    const int count = static_cast<int>(bars.size());
    const TopoDS_Shape tool = compound(bars);
    const double joined = hub_volume + count * (bar_volume - overlap);
    check("fuse", combined(BRepAlgoAPI_Fuse(), hub(), tool), 1, joined);
    check("fuse, the bars first", combined(BRepAlgoAPI_Fuse(), tool, hub()), 1, joined);
    check("cut from the hub", combined(BRepAlgoAPI_Cut(), hub(), tool), 1, hub_volume - count * overlap);
    check("cut by the hub", combined(BRepAlgoAPI_Cut(), tool, hub()), count, count * (bar_volume - overlap));
    check("common", combined(BRepAlgoAPI_Common(), hub(), tool), count, count * overlap);
  }
  // The argument itself, no compound: as before the patch.
  check("fuse, a solid", combined(BRepAlgoAPI_Fuse(), hub(), bar(0.0, true)), 1,
        hub_volume + bar_volume - overlap);
}

} // namespace

MITCAD_PORT_TEST("7254", test_reversed_solids_in_a_compound_are_joined);
