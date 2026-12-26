// SPDX-License-Identifier: MIT
// Port patch 3843: the draft places a vertex at the end of an edge between
// two tangent faces where that edge meets the third face, also where the
// edge carries no coded regularity (mitcad#3843).
//
// With OCCT alone, a tooth on a plate as a reported knob's shaft gives it,
// made with booleans as MitCad makes such a body: a trapezoid in the y-z
// plane (its bottom on the plate's top y = b from z = 4.04 to 5.96, sides
// at 30 degrees, a flat top at y = b + 0.266 from z = 4.5 to 5.5) extruded
// along x from -h to h, fused with a plate below y = b and with the
// cylinder of radius 1 about the x line through (b - 0.6, 5), whose arc
// above the flat top is tangent to the sides; the faces of one surface
// merged. The edges between the arc and the sides come from the booleans
// and carry no coded regularity (C0), although the faces meet smoothly
// (an extrusion of the whole profile would code them C1 itself). The
// tooth's end face at x = h drafted 45 degrees about the plane y = b,
// pulled up (+y), for the three sizes the shaft's diameter gave (b, h):
// - valid, one solid, 0.075 taken away (the same for every size). Before
//   the patch the corner vertex where the drafted plane meets the arc and
//   the side went where the plane's new ellipse meets the side's plane,
//   tangent to the arc's cylinder, which it only grazes: 1.1e-5 off the
//   straight edge between the arc and the side, and the draft of the
//   first size not valid (the others valid by chance).
// - the same body with its regularities encoded first: valid, the same
//   volume (as before the patch).
// (The OCCT lab's case 3843-draft-tooth-tangent-top: the same.)

#include <cmath>
#include <cstdio>

#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Bnd_Box.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Dir.hxx>
#include <gp_Pln.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

// The tooth on the plate, its top at b + 0.4, from x = -h to h.
TopoDS_Shape tooth_on_plate(double b, double h) {
  const double top = b + 0.26602540378443865; // the flat top, where the sides meet the arc
  BRepBuilderAPI_MakePolygon outline;
  outline.Add(gp_Pnt(-h, b, 4.0392304845413265));
  outline.Add(gp_Pnt(-h, top, 4.5));
  outline.Add(gp_Pnt(-h, top, 5.5));
  outline.Add(gp_Pnt(-h, b, 5.9607695154586735));
  outline.Close();
  CHECK(outline.IsDone());
  const TopoDS_Face trapezoid = BRepBuilderAPI_MakeFace(outline.Wire(), true).Face();
  const TopoDS_Shape prism = BRepPrimAPI_MakePrism(trapezoid, gp_Vec(2.0 * h, 0.0, 0.0)).Shape();
  // The arc's cylinder made along z and placed: turned a quarter about y
  // (its axis along x), moved to (-h, b - 0.6, 5).
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DY()), test::kPi / 2.0);
  gp_Trsf move;
  move.SetTranslation(gp_Vec(-h, b - 0.6, 5.0));
  const TopoDS_Shape cylinder =
      BRepPrimAPI_MakeCylinder(1.0, 2.0 * h).Shape().Moved(TopLoc_Location(move.Multiplied(turn)));
  const TopoDS_Shape plate = BRepPrimAPI_MakeBox(gp_Pnt(-4.0, b - 1.7, 1.7), 8.0, 1.7, 8.5).Shape();
  BRepAlgoAPI_Fuse first(plate, prism);
  CHECK(first.IsDone() && !first.HasErrors());
  BRepAlgoAPI_Fuse second(first.Shape(), cylinder);
  CHECK(second.IsDone() && !second.HasErrors());
  ShapeUpgrade_UnifySameDomain unify(second.Shape());
  unify.Build();
  return unify.Shape();
}

// The tooth's end face at x = h.
TopoDS_Face end_face(const TopoDS_Shape& body, double h) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(it.Current(), box);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(x0 - h) < 1e-3 && std::abs(x1 - h) < 1e-3) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The end face drafted 45 degrees about y = b, pulled up; a null shape
// where the draft fails.
TopoDS_Shape drafted(const TopoDS_Shape& body, double b, double h) {
  const TopoDS_Face face = end_face(body, h);
  CHECK(!face.IsNull());
  if (face.IsNull()) {
    return TopoDS_Shape();
  }
  try {
    OCC_CATCH_SIGNALS
    BRepOffsetAPI_DraftAngle draft(body);
    draft.Add(face, gp_Dir(0.0, 1.0, 0.0), test::kPi / 4.0, gp_Pln(gp_Pnt(0.0, b, 0.0), gp_Dir(0.0, 1.0, 0.0)),
              true);
    if (!draft.AddDone()) {
      return TopoDS_Shape();
    }
    draft.Build();
    return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
  } catch (const Standard_Failure& failure) {
    std::printf("draft: %s\n", failure.what());
    return TopoDS_Shape();
  }
}

// The shaft's three sizes: the plate's top and the tooth's half length.
const double kSizes[3][2] = {{-1.6, 1.5226293048539447},
                             {-1.3000000000005265, 1.8199901065723700},
                             {-1.010000000000598, 2.0669978229306400}};

// What the draft takes away: the tooth's section integrated over its height
// is 0.075236 mm3.
void check_taken_away(const TopoDS_Shape& body, const TopoDS_Shape& made) {
  const double taken = port::volume_of(body) - port::volume_of(made);
  if (std::abs(taken - 0.075) > 1.5e-3) {
    std::fprintf(stderr, "the draft took %.6f mm3 away\n", taken);
  }
  CHECK(std::abs(taken - 0.075) <= 1.5e-3);
}

void test_tooth_end_drafted_beside_uncoded_tangent_edges() {
  for (const auto& size : kSizes) {
    const TopoDS_Shape body = tooth_on_plate(size[0], size[1]);
    CHECK(port::valid(body));
    const TopoDS_Shape made = drafted(body, size[0], size[1]);
    std::printf("tooth at %.2f: %s\n", size[0], port::valid(made) ? "valid" : "not valid");
    CHECK(port::valid(made));
    CHECK(port::count_of(made, TopAbs_SOLID) == 1);
    check_taken_away(body, made);
  }
}

void test_tooth_end_drafted_with_encoded_regularities() {
  for (const auto& size : kSizes) {
    const TopoDS_Shape body = tooth_on_plate(size[0], size[1]);
    BRepLib::EncodeRegularity(body);
    const TopoDS_Shape made = drafted(body, size[0], size[1]);
    CHECK(port::valid(made));
    check_taken_away(body, made);
  }
}

} // namespace

MITCAD_PORT_TEST("3843", test_tooth_end_drafted_beside_uncoded_tangent_edges);
MITCAD_PORT_TEST("3843", test_tooth_end_drafted_with_encoded_regularities);
