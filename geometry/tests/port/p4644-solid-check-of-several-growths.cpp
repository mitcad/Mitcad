// SPDX-License-Identifier: MIT
// Port patch 4644 (mitcad#4644, follow-up of mitcad#4518 and mitcad#4631):
// the check of a solid of several closed shells, two or more of them
// growths (outer shells).
//
// BRepCheck_Solid::Minimum made a classifier for each closed shell in turn
// and stopped at the second growth (too many growths: the solid is
// invalid); it then classified each shell's inner point against the shells
// before it, using the classifier of a shell it had stopped before: a null
// handle, read at address 0x30 (SIGSEGV). The geometry kernel's offset with
// rounded joins checks the solid it makes of its shells so: the offset of
// half a torus with holes narrower than the wall, patterned so close that
// their walls cross (the Shell stress items of mitcad#4517 and
// mitcad#4644), crashed in about one run of three, depending on the shells'
// order.
//
// The solid here: a box 20 across and a box 10 across round the origin
// (two growths), then two small boxes reversed (voids) inside both. Before
// the patch the shells after the second growth had no classifier, and the
// check read through a null pointer classifying the third against the
// fourth. Expected: the check finishes and finds the solid invalid with too
// many growths (BRepCheck_EnclosedRegion), and with no other finding.

#include <OSD.hxx>
#include <BRepCheck_Analyzer.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRep_Builder.hxx>
#include <NCollection_List.hxx>
#include <Standard_ErrorHandler.hxx>
#include <Standard_Failure.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>

#include "port_test.hpp"

namespace {

TopoDS_Shell box_shell(double from, double to, bool reversed) {
  const double size = to - from;
  TopoDS_Shell shell = BRepPrimAPI_MakeBox(gp_Pnt(from, from, from), size, size, size).Shell();
  if (reversed) {
    shell.Reverse();
  }
  return shell;
}

void test_solid_check_of_several_growths() {
  // OCCT's handlers, so that a read through a null pointer is this test's
  // failure, not the end of the executable.
  OSD::SetSignal(false);
  BRep_Builder builder;
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, box_shell(-10.0, 10.0, false));
  builder.Add(solid, box_shell(-5.0, 5.0, false));
  builder.Add(solid, box_shell(1.0, 2.0, true));
  builder.Add(solid, box_shell(3.0, 4.0, true));
  bool checked = false;
  bool valid = true;
  bool enclosed = false;
  int findings = 0;
  try {
    OCC_CATCH_SIGNALS
    BRepCheck_Analyzer analyzer(solid, false);
    valid = analyzer.IsValid();
    const occ::handle<BRepCheck_Result>& result = analyzer.Result(solid);
    if (!result.IsNull()) {
      for (const BRepCheck_Status status : result->Status()) {
        if (status == BRepCheck_EnclosedRegion) {
          enclosed = true;
        }
        if (status != BRepCheck_NoError) {
          ++findings;
        }
      }
    }
    checked = true;
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the check of a solid of two growths and two voids raised: %s\n", failure.what());
  }
  std::printf("a solid of two growths and two voids: checked %d, valid %d, too many growths %d, findings %d\n",
              checked ? 1 : 0, valid ? 1 : 0, enclosed ? 1 : 0, findings);
  CHECK(checked);
  CHECK(!valid);
  CHECK(enclosed);
  // (The voids lie inside both growths, and each growth's point inside the
  // other's: too many growths is the one finding.)
  CHECK(findings == 1);
}

} // namespace

MITCAD_PORT_TEST("4644", test_solid_check_of_several_growths);
