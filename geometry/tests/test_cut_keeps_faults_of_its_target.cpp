// SPDX-License-Identifier: MIT
// A cut of a body that OCCT's checker rejects in places of its own, away
// from the cut (mitcad#4512): the stored bodies of an imported design are
// at times invalid there (slivers a revolve left along a cavity, whose
// outlines cross themselves), and the cuts after them failed only on those
// inherited faults ("the boolean operation produced an invalid shape").
//
// The body: a box 60 x 40 x 20 whose face x = 60 has the curve of its top
// edge (z = 20) moved 0.01 off the edge in the face's parameters, far
// beyond the edge's tolerance: the checker rejects that edge and that face,
// and nothing else. The tool: a hole of radius 5 drilled 10 deep into the
// face x = 0 (axis along x through y = 20, z = 10), which changes the face
// x = 0 alone.
//   - The fault on the face x = 60, which the cut leaves as it was with all
//     its neighbours: the cut is taken (before mitcad#4512 it was refused),
//     its result not marked valid, the hole's volume taken away, the faulty
//     face the target's own.
//   - The control, the same fault on the face x = 0, which the cut
//     changes: refused as before.
//   - The fault on the face x = 60 and a hole drilled into its neighbour
//     y = 0 (mitcad#5263): the faulty face is left as it was beside a face
//     the cut changed, its faulty top edge only between unchanged faces.
//     A face's own faults do not depend on its neighbours: the cut is
//     taken (before, refused for the changed neighbour).
//   - The boundary: the hole drilled into the top face z = 20 instead,
//     beside the faulty edge itself: an edge's fault is measured against
//     its faces, and the cut is refused.
// The target is the caller's and stays as it was.

#include <cmath>
#include <cstdio>
#include <exception>
#include <optional>

#include <BRepCheck_Analyzer.hxx>
#include <BRepGProp_Domain.hxx>
#include <BRepGProp_Face.hxx>
#include <BRepGProp_Vinert.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <BRepBndLib.hxx>
#include <Bnd_Box.hxx>
#include <GProp_GProps.hxx>
#include <Geom2d_Curve.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec2d.hxx>

#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"

namespace {

namespace g = mitcad::geometry;

constexpr double kPi = 3.14159265358979323846;

// The volume integral of the shape's faces, each taken relative to the
// origin. BRepGProp::VolumeProperties takes them relative to the mean of
// the shape's vertices instead; for closed outlines that point cancels
// out, but the share of a face whose outline has a gap (the fault here)
// depends on it, and the hole's vertices move it between the target and
// the result. With one fixed point the faulty face, unchanged by the cut,
// adds the same share to both.
double volume_of(const TopoDS_Shape& shape) {
  const gp_Pnt origin(0.0, 0.0, 0.0);
  GProp_GProps props(origin);
  BRepGProp_Vinert inertia;
  inertia.SetLocation(origin);
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face face = TopoDS::Face(it.Current());
    if (face.Orientation() != TopAbs_FORWARD && face.Orientation() != TopAbs_REVERSED) {
      continue;
    }
    BRepGProp_Face surface(face);
    BRepGProp_Domain domain(face);
    inertia.Perform(surface, domain);
    props.Add(inertia);
  }
  return props.Mass();
}

Bnd_Box box_of(const TopoDS_Shape& shape) {
  Bnd_Box box;
  BRepBndLib::Add(shape, box, false);
  return box;
}

// The box's face in the plane x = `x`.
TopoDS_Face face_at(const TopoDS_Shape& body, double x) {
  for (TopExp_Explorer it(body, TopAbs_FACE); it.More(); it.Next()) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box_of(it.Current()).Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(x0 - x) < 1e-3 && std::abs(x1 - x) < 1e-3) {
      return TopoDS::Face(it.Current());
    }
  }
  return TopoDS_Face();
}

// The box 60 x 40 x 20 with the curve on its face x = `x` of that face's
// top edge (z = 20) moved 0.01 along both of the face's parameters.
TopoDS_Shape box_with_a_fault_at(double x) {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(60.0, 40.0, 20.0)).Shape();
  const TopoDS_Face face = face_at(box, x);
  CHECK(!face.IsNull());
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(it.Current());
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box_of(edge).Get(x0, y0, z0, x1, y1, z1);
    if (std::abs(z0 - 20.0) > 1e-3 || std::abs(z1 - 20.0) > 1e-3) {
      continue;
    }
    double first = 0.0, last = 0.0;
    const occ::handle<Geom2d_Curve> pcurve = BRep_Tool::CurveOnSurface(edge, face, first, last);
    CHECK(!pcurve.IsNull());
    if (pcurve.IsNull()) {
      break;
    }
    const occ::handle<Geom2d_Curve> moved = occ::down_cast<Geom2d_Curve>(pcurve->Copy());
    moved->Translate(gp_Vec2d(0.01, 0.01));
    BRep_Builder().UpdateEdge(edge, moved, face, BRep_Tool::Tolerance(edge));
    break;
  }
  return box;
}

// Each face's share of the volume integral, with its bounding box.
void print_faces(const char* label, const TopoDS_Shape& shape) {
  std::printf("  %s: %.6f mm3\n", label, volume_of(shape));
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box_of(it.Current()).Get(x0, y0, z0, x1, y1, z1);
    std::printf("    face [%.3f %.3f %.3f]-[%.3f %.3f %.3f] %s: %.6f\n", x0, y0, z0, x1, y1, z1,
                BRepCheck_Analyzer(it.Current()).IsValid() ? "valid" : "faulty", volume_of(it.Current()));
  }
}

// The hole drilled into the face x = 0.
TopoDS_Shape hole() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(-1.0, 20.0, 10.0), gp_Dir(1.0, 0.0, 0.0)), 5.0, 11.0).Shape();
}

// The hole drilled into the face y = 0, beside the face x = 60.
TopoDS_Shape hole_beside() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(30.0, -1.0, 10.0), gp_Dir(0.0, 1.0, 0.0)), 5.0, 11.0).Shape();
}

// The hole drilled into the top face z = 20, beside the faulty top edge of
// the face x = 60.
TopoDS_Shape hole_in_the_top() {
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(30.0, 20.0, 21.0), gp_Dir(0.0, 0.0, -1.0)), 5.0, 11.0).Shape();
}

// The cut of `drilled` (10 deep, radius 5) from the box with the fault on
// its face x = 60: taken, with the fault, the hole's volume taken away.
void cut_taken_with_the_fault(const TopoDS_Shape& drilled) {
  const TopoDS_Shape faulty = box_with_a_fault_at(60.0);
  CHECK(!BRepCheck_Analyzer(faulty).IsValid());
  // The moved curve leaves a gap in the face's outline as the volume
  // integral reads it, so the faulty box does not measure 48000: the cut
  // is compared with the target's own measure (see volume_of).
  const double before = volume_of(faulty);
  const g::Shape body(faulty);
  const g::Shape tool(drilled);
  g::BooleanResult cut;
  try {
    cut = g::boolean(g::BooleanOp::Cut, {&body}, tool);
  } catch (const std::exception& error) {
    std::printf("  the cut refused: %s\n", error.what());
    CHECK(false);
    return;
  }
  CHECK(cut.pieces.size() == 1);
  if (cut.pieces.size() != 1) {
    return;
  }
  const g::Shape& result = *cut.pieces.front().shape;
  // Taken with the target's fault, not found valid.
  CHECK(result.checked_valid() != std::optional<bool>(true));
  CHECK(!BRepCheck_Analyzer(result.occt()).IsValid());
  // The hole's volume taken away.
  const double expected = kPi * 25.0 * 10.0;
  const double taken = before - volume_of(result.occt());
  std::printf("  cut took %.6f mm3 (expected %.6f; target %.6f)\n", taken, expected, before);
  CHECK(std::abs(taken - expected) < 1e-6 * before);
  if (std::abs(taken - expected) >= 1e-6 * before) {
    print_faces("target", faulty);
    print_faces("result", result.occt());
  }
  // The faulty face is the target's own, unchanged (OCCT's checker
  // rejects it in the result as in the target).
  const TopoDS_Face kept = face_at(result.occt(), 60.0);
  CHECK(!kept.IsNull());
  if (!kept.IsNull()) {
    CHECK(!BRepCheck_Analyzer(kept).IsValid());
  }
  // The target stays as it was.
  CHECK(std::abs(volume_of(body.occt()) - before) < 1e-9 * before);
}

void test_cut_away_from_the_targets_fault_is_taken() { cut_taken_with_the_fault(hole()); }

void test_cut_beside_the_faulty_face_is_taken() { cut_taken_with_the_fault(hole_beside()); }

// The cut of `drilled` from the box with the fault on its face x =
// `fault_at`: refused.
void cut_refused(double fault_at, const TopoDS_Shape& drilled) {
  const TopoDS_Shape faulty = box_with_a_fault_at(fault_at);
  CHECK(!BRepCheck_Analyzer(faulty).IsValid());
  const g::Shape body(faulty);
  const g::Shape tool(drilled);
  bool refused = false;
  try {
    const g::BooleanResult cut = g::boolean(g::BooleanOp::Cut, {&body}, tool);
    std::printf("  the cut of the faulty face was taken: %zu pieces\n", cut.pieces.size());
  } catch (const std::exception& error) {
    std::printf("  refused as before: %s\n", error.what());
    refused = true;
  }
  CHECK(refused);
}

void test_cut_of_the_faulty_face_is_refused() { cut_refused(0.0, hole()); }

void test_cut_beside_the_faulty_edge_is_refused() { cut_refused(60.0, hole_in_the_top()); }

} // namespace

MITCAD_BUNDLED_TEST(cut_keeps_faults_of_its_target) {
  test::guarded("test_cut_away_from_the_targets_fault_is_taken", test_cut_away_from_the_targets_fault_is_taken);
  test::guarded("test_cut_beside_the_faulty_face_is_taken", test_cut_beside_the_faulty_face_is_taken);
  test::guarded("test_cut_of_the_faulty_face_is_refused", test_cut_of_the_faulty_face_is_refused);
  test::guarded("test_cut_beside_the_faulty_edge_is_refused", test_cut_beside_the_faulty_edge_is_refused);
  if (test::failures == 0) {
    std::puts("test_cut_keeps_faults_of_its_target: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
