// SPDX-License-Identifier: MIT
// A boolean's invalid result is refused in words that say why (mitcad#3157,
// geometry/src/invalid_result.hpp), not with the bare "the boolean
// operation produced an invalid shape" and the checker's status names.
//
// The words are made from what OCCT's checker found first and how the
// result and the operands lie; the checker's findings are given here as
// the checker gives them for the stress corpus's refusals the ticket lists
// (a face whose outline does not close, two outlines of a face that cross,
// a shell that faces the wrong way), on bodies built in the test:
//   - a cylinder whose side face's outline does not close, the tool body
//     crossing the side's seam: the words name the seam; the tool body on
//     the far side: the words say only that the outline does not close;
//   - two outlines of a box's top face that cross, the tool body on it (a
//     flat face has no seam): the words say they cross;
//   - a result one of whose edges has a tolerance of 0.5 mm where the
//     operands' were 1e-7: the words say the edges were widened; with a
//     fuzzy value of 0.1 mm (which widens tolerances on purpose) they do
//     not;
//   - the error's text: the message "the boolean operation produced an
//     invalid shape: <words>", no checker's names in it, the checker's
//     finding and the cause's numbers in the detail.
//
// The second round (the 30 items rerun on dev):
//   - a finding the checker keeps only in the context of a shape that holds
//     the faulty one (a box's shell with a face turned the wrong way, in its
//     solid): found, with words; before, the refusal had none;
//   - a body that comes with an edge of a 5 mm tolerance, the tool body
//     within it: the words say an earlier step left the edge off its faces;
//     the tool body farther away: they do not;
//   - a tool cylinder running along a cylinder's seam 1e-7 and 1e-6 mm inside it:
//     the words say the tool runs along the seam; turned away from the
//     seam, or 1e-5 mm inside it, they do not;
//   - the stress corpus's hole leaving a wall of 1e-7 mm under a rounded
//     top edge, on the side's seam, rebuilt: since port patch 3382
//     (mitcad#3382) the cut is built, removing what the same hole turned
//     10 degrees about the axis removes (before, OCCT's result was invalid,
//     larger than the body, and the cut was refused with those words).
//
// mitcad#3620 (follow-up of mitcad#3382):
//   - a notch 0.48 mm across centred on a spline plate's outline beside its
//     closing point, the closing point 1e-6 mm outside it (its side crosses
//     the plate's side 1e-6 mm past the seam): with port patch 3382 OCCT's
//     face/face step found no section line there and the cut was invalid
//     (before the patch it was valid and took out the whole notch), refused
//     in words. Since port patch 3638 (mitcad#3638) MitCad's Cut builds it,
//     removing what the notch 1e-5 mm off the closing point removes.

#include <cmath>
#include <cstdio>
#include <exception>
#include <optional>
#include <string>
#include <vector>

#include <BRepAlgoAPI_Common.hxx>
#include <BRepBuilderAPI_Copy.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepGProp.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_Curve.hxx>
#include <NCollection_Array1.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>

#include "../src/invalid_result.hpp"
#include "../src/util.hpp"
#include "bundled_test.hpp"
#include "check.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/query.hpp"

namespace {

namespace d = mitcad::geometry::detail;
namespace g = mitcad::geometry;

bool has(const std::string& text, const char* piece) { return text.find(piece) != std::string::npos; }

// Whether `text` ends with `end` (mitcad#5895: a seam's words end with what
// the user can do).
bool ends_in(const std::string& text, const std::string& end) {
  return text.size() >= end.size() && text.compare(text.size() - end.size(), end.size(), end) == 0;
}

// The first face of `shape` on a closed surface (a cylinder's side), or the
// first face otherwise.
TopoDS_Face side_face(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      if (BRep_Tool::IsClosed(TopoDS::Edge(e.Current()), face)) {
        return face;
      }
    }
  }
  return TopoDS::Face(TopExp_Explorer(shape, TopAbs_FACE).Current());
}

// The checker's finding for a face it calls unorientable because its
// outline does not close, as it gave it for the bosses joined beside a
// spline outline's closing point.
d::CheckFinding open_outline(const TopoDS_Face& face) {
  d::CheckFinding finding;
  finding.shape = face;
  finding.status = BRepCheck_UnorientableShape;
  finding.kind = "face";
  finding.cause_shape = TopExp_Explorer(face, TopAbs_WIRE).Current();
  finding.cause = BRepCheck_NotClosed;
  finding.cause_kind = "wire";
  finding.text = " (face: BRepCheck_UnorientableShape; its wire: BRepCheck_NotClosed)";
  return finding;
}

// A cylinder 10 mm in radius and 20 high about Z: its side's seam is the
// line x = 10, y = 0.
TopoDS_Shape cylinder() { return BRepPrimAPI_MakeCylinder(10.0, 20.0).Shape(); }

void test_outline_open_at_the_seam() {
  const TopoDS_Shape body = cylinder();
  const TopoDS_Face side = side_face(body);
  // A box across the seam, and one on the other side of the cylinder.
  const TopoDS_Shape across = BRepPrimAPI_MakeBox(gp_Pnt(9.0, -1.0, 5.0), gp_Pnt(11.0, 1.0, 10.0)).Shape();
  const TopoDS_Shape away = BRepPrimAPI_MakeBox(gp_Pnt(-11.0, -1.0, 5.0), gp_Pnt(-9.0, 1.0, 10.0)).Shape();
  const d::InvalidCause at_seam = d::invalid_boolean_cause(open_outline(side), body, {body, across});
  CHECK(has(at_seam.words, "seam"));
  CHECK(has(at_seam.words, "outline does not close up"));
  CHECK(ends_in(at_seam.words, "; to build it, move the tool body about 0.1 mm away from that line or across it"));
  CHECK(has(at_seam.detail, "the tool body comes within"));
  CHECK(at_seam.places.size() == 1);
  const d::InvalidCause far_side = d::invalid_boolean_cause(open_outline(side), body, {body, away});
  CHECK(far_side.words == "the outline of a face of the result does not close up");
  CHECK(far_side.places.size() == 1);
}

void test_crossing_outlines_on_a_flat_face() {
  const TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(10.0, 10.0, 10.0)).Shape();
  const TopoDS_Shape tool = BRepPrimAPI_MakeBox(gp_Pnt(4.0, 4.0, 8.0), gp_Pnt(6.0, 6.0, 12.0)).Shape();
  d::CheckFinding finding;
  finding.shape = side_face(body);
  finding.status = BRepCheck_IntersectingWires;
  finding.kind = "face";
  finding.text = " (face: BRepCheck_IntersectingWires)";
  const d::InvalidCause cause = d::invalid_boolean_cause(finding, body, {body, tool});
  CHECK(cause.words == "two outlines of a face of the result cross each other");
  // A shell that faces the wrong way.
  d::CheckFinding shell;
  shell.shape = TopExp_Explorer(body, TopAbs_SOLID).Current();
  shell.status = BRepCheck_BadOrientationOfSubshape;
  shell.kind = "solid";
  shell.text = " (solid: BRepCheck_BadOrientationOfSubshape)";
  CHECK(has(d::invalid_boolean_cause(shell, body, {body, tool}).words, "faces the wrong way"));
}

void test_widened_edges() {
  const TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(10.0, 10.0, 10.0)).Shape();
  const TopoDS_Shape tool = BRepPrimAPI_MakeBox(gp_Pnt(4.0, 4.0, 8.0), gp_Pnt(6.0, 6.0, 12.0)).Shape();
  // The result: a copy of the body with one edge's tolerance widened to
  // 0.5 mm (the inputs keep theirs: operations do not modify them).
  const TopoDS_Shape result = BRepBuilderAPI_Copy(body).Shape();
  BRep_Builder().UpdateEdge(TopoDS::Edge(TopExp_Explorer(result, TopAbs_EDGE).Current()), 0.5);
  d::CheckFinding finding;
  finding.shape = TopExp_Explorer(result, TopAbs_SOLID).Current();
  finding.status = BRepCheck_BadOrientationOfSubshape;
  finding.kind = "solid";
  finding.text = " (solid: BRepCheck_BadOrientationOfSubshape)";
  const d::InvalidCause widened = d::invalid_boolean_cause(finding, result, {body, tool});
  CHECK(has(widened.words, "widened the edges"));
  CHECK(has(widened.detail, "0.5 mm"));
  CHECK(widened.places.size() == 1);
  // Made with a fuzzy value of 0.1 mm, a tolerance of 0.5 is not far
  // beyond what the operation allowed itself.
  const d::InvalidCause fuzzy = d::invalid_boolean_cause(finding, result, {body, tool}, 0.1);
  CHECK(!has(fuzzy.words, "widened"));
  CHECK(has(fuzzy.words, "faces the wrong way"));
}

void test_error_text() {
  const TopoDS_Shape body = cylinder();
  const TopoDS_Shape across = BRepPrimAPI_MakeBox(gp_Pnt(9.0, -1.0, 5.0), gp_Pnt(11.0, 1.0, 10.0)).Shape();
  const d::CheckFinding finding = open_outline(side_face(body));
  const d::ExplainInvalid explain = [&](const d::CheckFinding& found) {
    return d::invalid_boolean_cause(found, body, {body, across});
  };
  const std::string text = d::invalid_error("the boolean operation", finding, explain);
  const std::string message = text.substr(0, text.find('\n'));
  CHECK(has(message, "the boolean operation produced an invalid shape: the tool body meets a curved face"));
  CHECK(!has(message, "BRepCheck"));
  CHECK(has(text, "[placed: "));
  CHECK(has(text, "BRepCheck_UnorientableShape; its wire: BRepCheck_NotClosed"));
  CHECK(has(text, "\"kind\":\"point\""));
  // Without words, the message stays the generic one.
  const std::string plain = d::invalid_error("the boolean operation", finding, d::ExplainInvalid());
  CHECK(plain.substr(0, plain.find('\n')) == "the boolean operation produced an invalid shape");
  // A valid body has no finding.
  CHECK(!d::check_finding(body).has_value());
}

// (mitcad#4417) An operation with no operands to look at (a fillet whose
// result the checker rejects) says what is wrong from the finding alone:
// "fillet produced an invalid shape: the outline of a face of the result
// does not close up", the checker's names in the detail only, the face
// painted; a finding the words have nothing for leaves the generic message.
void test_fillet_result_words() {
  const TopoDS_Shape body = cylinder();
  const d::CheckFinding finding = open_outline(side_face(body));
  const d::InvalidCause cause = d::invalid_result_cause(finding);
  CHECK(cause.words == "the outline of a face of the result does not close up");
  CHECK(cause.places.size() == 1);
  const std::string text = d::invalid_error("fillet", finding, [](const d::CheckFinding& found) {
    return d::invalid_result_cause(found);
  });
  const std::string message = text.substr(0, text.find('\n'));
  CHECK(message == "fillet produced an invalid shape: the outline of a face of the result does not close up");
  CHECK(!has(message, "BRepCheck"));
  CHECK(has(text, "BRepCheck_UnorientableShape; its wire: BRepCheck_NotClosed"));
  CHECK(has(text, "\"kind\":\"point\""));
  d::CheckFinding other;
  other.shape = side_face(body);
  other.status = BRepCheck_InvalidPolygonOnTriangulation;
  other.kind = "edge";
  other.text = " (edge: BRepCheck_InvalidPolygonOnTriangulation)";
  const std::string plain = d::invalid_error("fillet", other, [](const d::CheckFinding& found) {
    return d::invalid_result_cause(found);
  });
  CHECK(plain.substr(0, plain.find('\n')) == "fillet produced an invalid shape");
}

// A finding the checker keeps only in the context of the shape holding the
// faulty one (OCCT's check prints it as one shape "on" another): a box's
// shell with one face turned the wrong way, in its solid.
void test_finding_in_its_holders_context() {
  const TopoDS_Shape box = BRepPrimAPI_MakeBox(10.0, 10.0, 10.0).Shape();
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  bool first = true;
  for (TopExp_Explorer it(box, TopAbs_FACE); it.More(); it.Next()) {
    builder.Add(shell, first ? it.Current().Complemented() : it.Current());
    first = false;
  }
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  const std::optional<d::CheckFinding> finding = d::check_finding(solid);
  CHECK(finding.has_value());
  if (!finding) {
    return;
  }
  CHECK(finding->status == BRepCheck_BadOrientationOfSubshape);
  CHECK(!finding->context.IsNull());
  CHECK(has(finding->text, " in its "));
  const TopoDS_Shape far_tool = BRepPrimAPI_MakeBox(gp_Pnt(40.0, 40.0, 40.0), gp_Pnt(41.0, 41.0, 41.0)).Shape();
  CHECK(has(d::invalid_boolean_cause(*finding, solid, {box, far_tool}).words, "the wrong way"));
}

// The vertical edge of a box 100 mm across at x = y = 100.
TopoDS_Edge corner_edge(const TopoDS_Shape& box) {
  for (TopExp_Explorer it(box, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (curve.IsNull()) {
      continue;
    }
    const gp_Pnt a = curve->Value(first);
    const gp_Pnt b = curve->Value(last);
    if (a.Distance(gp_Pnt(100.0, 100.0, a.Z())) < 1e-9 && b.Distance(gp_Pnt(100.0, 100.0, b.Z())) < 1e-9) {
      return edge;
    }
  }
  return TopoDS_Edge();
}

// A body that came with an edge left far off its faces (its tolerance
// widened to 5 mm, as the variable rounding ended at a notch left one at
// over a metre): the words name it where the tool body reaches into it.
void test_edge_left_off_its_faces() {
  const TopoDS_Shape body = BRepPrimAPI_MakeBox(gp_Pnt(0.0, 0.0, 0.0), gp_Pnt(100.0, 100.0, 100.0)).Shape();
  const TopoDS_Edge edge = corner_edge(body);
  CHECK(!edge.IsNull());
  if (edge.IsNull()) {
    return;
  }
  BRep_Builder().UpdateEdge(edge, 5.0);
  // 2.8 mm from the edge, and 14 mm from it.
  const TopoDS_Shape near_tool = BRepPrimAPI_MakeBox(gp_Pnt(102.0, 102.0, 40.0), gp_Pnt(110.0, 110.0, 60.0)).Shape();
  const TopoDS_Shape far_tool = BRepPrimAPI_MakeBox(gp_Pnt(110.0, 110.0, 40.0), gp_Pnt(120.0, 120.0, 60.0)).Shape();
  d::CheckFinding finding;
  finding.shape = TopExp_Explorer(body, TopAbs_SOLID).Current();
  finding.status = BRepCheck_BadOrientationOfSubshape;
  finding.kind = "solid";
  finding.text = " (solid: BRepCheck_BadOrientationOfSubshape)";
  const d::InvalidCause near = d::invalid_boolean_cause(finding, body, {body, near_tool});
  CHECK(has(near.words, "left an edge of the body far off its faces"));
  CHECK(has(near.detail, "5 mm"));
  CHECK(near.places.size() == 1);
  const d::InvalidCause far = d::invalid_boolean_cause(finding, body, {body, far_tool});
  CHECK(!has(far.words, "left an edge"));
  CHECK(has(far.words, "faces the wrong way"));
}

gp_Trsf turn_about_z(double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp_Pnt(0.0, 0.0, 0.0), gp_Dir(0.0, 0.0, 1.0)), degrees * 3.14159265358979323846 / 180.0);
  return turn;
}

// A tool cylinder 2 mm in radius whose side runs 1e-7 mm inside the
// cylinder's side along its seam (x = 10, y = 0), from z = 5 to 15; and
// the same turned 10 degrees about Z, its side 0.54 mm from the seam.
void test_tool_along_the_seam() {
  const TopoDS_Shape body = cylinder();
  const TopoDS_Shape along =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(7.9999999, 0.0, 5.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), 2.0,
                               10.0)
          .Shape();
  const TopoDS_Shape turned = BRepBuilderAPI_Transform(along, turn_about_z(10.0), true).Shape();
  d::CheckFinding finding;
  finding.shape = TopExp_Explorer(body, TopAbs_SHELL).Current();
  finding.status = BRepCheck_BadOrientationOfSubshape;
  finding.kind = "shell";
  finding.context = TopExp_Explorer(body, TopAbs_SOLID).Current();
  finding.context_kind = "solid";
  finding.text = " (shell in its solid: BRepCheck_BadOrientationOfSubshape)";
  const d::InvalidCause on_seam = d::invalid_boolean_cause(finding, body, {body, along});
  CHECK(has(on_seam.words, "the tool body runs along a curved face of the body right on its seam"));
  // mitcad#5895: what to do last; the distance only in the detail.
  CHECK(ends_in(on_seam.words, "; to build it, move the tool body about 0.1 mm off that line (with an offset or a "
                            "sketch dimension of the feature) or turn it a little"));
  CHECK(!has(on_seam.words, "e-0"));
  CHECK(has(on_seam.detail, "of the face's seam"));
  CHECK(has(on_seam.detail, "the tool body lies within"));
  CHECK(on_seam.places.size() == 1);
  const d::InvalidCause away = d::invalid_boolean_cause(finding, body, {body, turned});
  CHECK(!has(away.words, "runs along"));
  CHECK(away.words == "a closed surface of the result faces the wrong way for where it lies");
  // 1e-6 mm from the seam (the notches the stress corpus refused there),
  // and 1e-5 mm (those it cut).
  for (const double gap : {1e-6, 1e-5}) {
    const TopoDS_Shape tool =
        BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(8.0 - gap, 0.0, 5.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)),
                                 2.0, 10.0)
            .Shape();
    const d::InvalidCause cause = d::invalid_boolean_cause(finding, body, {body, tool});
    CHECK(has(cause.words, "runs along") == (gap < 2e-6));
  }
}

// The stress corpus's cylinder 1200 mm across and 2400 tall, its top edge
// rounded with 60 mm (a torus whose seam lies, as the side's, in the half
// plane y = 0, x > 0).
TopoDS_Shape rounded_cylinder() {
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(600.0, 2400.0).Shape();
  BRepFilletAPI_MakeFillet rounding(cylinder);
  for (TopExp_Explorer it(cylinder, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom_Curve> curve = BRep_Tool::Curve(edge, first, last);
    if (!curve.IsNull() && std::abs(curve->Value(first).Z() - 2400.0) < 1e-9 &&
        std::abs(curve->Value(0.5 * (first + last)).Z() - 2400.0) < 1e-9) {
      rounding.Add(60.0, edge);
    }
  }
  rounding.Build();
  return rounding.Shape();
}

// A hole 140 mm across and 600 deep from z = 1800 at x, turned by
// `degrees` about Z.
TopoDS_Shape hole_at(double x, double degrees) {
  const TopoDS_Shape hole =
      BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(x, 0.0, 1800.0), gp_Dir(0.0, 0.0, 1.0), gp_Dir(1.0, 0.0, 0.0)), 70.0,
                               600.0)
          .Shape();
  return degrees == 0.0 ? hole : BRepBuilderAPI_Transform(hole, turn_about_z(degrees), true).Shape();
}

// The volume integrated to a relative error of 1e-9 (the plain integration
// differs by thousands of mm3 between two splits of the same body here).
double accurate_volume_of(const TopoDS_Shape& shape) {
  GProp_GProps props;
  BRepGProp::VolumeProperties(shape, props, 1e-9, true);
  return props.Mass();
}

// The body left by MitCad's Cut of `hole` from `body`; null when refused.
TopoDS_Shape cut_by(const g::Shape& body, const TopoDS_Shape& hole, const char* what) {
  const g::Shape tool(hole);
  g::BooleanResult cut;
  try {
    cut = g::boolean(g::BooleanOp::Cut, {&body}, tool);
  } catch (const std::exception& error) {
    const std::string message = error.what();
    std::printf("  %s refused: %s\n", what, message.substr(0, message.find('\n')).c_str());
    return TopoDS_Shape();
  }
  CHECK(cut.pieces.size() == 1);
  return cut.pieces.size() == 1 ? cut.pieces.front().shape->occt() : TopoDS_Shape();
}

// The hole at 529.9999999 mm from the axis leaves a wall of 1e-7 mm to the
// side, on the side's seam. Before port patch 3382, OCCT's cut kept the
// hole's seam and the rounding's seam over their lowest 0.0035 mm as two
// edges, each face took the other's as its seam on one side, and a face of
// the result was turned the wrong way (4589017 mm3 more than the body): the
// cut was refused. It is now built and removes what the same hole turned
// 10 degrees about the axis removes (9177423.875 mm3 by the plain
// integration, as in OCCT alone).
void test_hole_along_the_seam_under_a_rounding() {
  const TopoDS_Shape rounded = rounded_cylinder();
  const g::Shape body(rounded);
  const TopoDS_Shape on_seam = cut_by(body, hole_at(529.9999999, 0.0), "the hole on the seam");
  const TopoDS_Shape turned = cut_by(body, hole_at(529.9999999, 10.0), "the turned hole");
  CHECK(!on_seam.IsNull());
  CHECK(!turned.IsNull());
  if (on_seam.IsNull() || turned.IsNull()) {
    return;
  }
  const double removed = d::volume_of(rounded) - d::volume_of(turned);
  std::printf("  the turned hole removes %.6f mm3\n", removed);
  CHECK(std::abs(removed - 9177423.875) < 1.0);
  const double left_on_seam = accurate_volume_of(on_seam);
  const double left_turned = accurate_volume_of(turned);
  std::printf("  left: %.6f mm3 with the hole on the seam, %.6f with it turned\n", left_on_seam, left_turned);
  CHECK(std::abs(left_on_seam - left_turned) < 0.01);
  CHECK(!d::check_finding(on_seam).has_value());
}

// The plate 1 mm thick from a closed spline outline 2100 mm around (a
// cubic over [0, 1] clamped at both ends, its end poles at (500, 0), its
// closing point), as port patch 3382's test builds it.
TopoDS_Shape spline_plate() {
  const double xy[11][2] = {{500.0, 0.0},
                            {497.577172865502, 24.4087420268553},
                            {271.286413000382, 141.15679919328},
                            {0.0, 52.8308773878928},
                            {-271.286413000382, 141.15679919328},
                            {-576.990314364786, -16.5621309732174},
                            {-236.449211765853, -84.6216954980913},
                            {0.0, -126.353902076828},
                            {236.449211765853, -84.6216954980912},
                            {503.10960886756, -31.3277161098041},
                            {500.0, 0.0}};
  const double knot_values[9] = {0.0,
                                 0.068807839753969,
                                 0.251649287198632,
                                 0.434490734643296,
                                 0.503298574397265,
                                 0.591610887566439,
                                 0.751649287198633,
                                 0.911687686830826,
                                 1.0};
  NCollection_Array1<gp_Pnt> poles(1, 11);
  for (int i = 0; i < 11; ++i) {
    poles.SetValue(i + 1, gp_Pnt(xy[i][0], xy[i][1], 0.0));
  }
  NCollection_Array1<double> knots(1, 9);
  NCollection_Array1<int> mults(1, 9);
  for (int i = 0; i < 9; ++i) {
    knots.SetValue(i + 1, knot_values[i]);
    mults.SetValue(i + 1, i == 0 || i == 8 ? 4 : 1);
  }
  const occ::handle<Geom_BSplineCurve> outline = new Geom_BSplineCurve(poles, knots, mults, 3);
  const TopoDS_Wire wire = BRepBuilderAPI_MakeWire(BRepBuilderAPI_MakeEdge(outline).Edge()).Wire();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire, true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0.0, 0.0, 1.0)).Shape();
}

// A notch 0.48 mm across and 0.5 deep from the plate's top, its centre on
// the outline 0.24 mm from the closing point and moved off it so that the
// closing point lies `outside` mm outside the notch.
TopoDS_Shape notch_past_the_closing_point(double outside) {
  // The centre that leaves the closing point 1.4e-6 mm inside the notch
  // (the stress corpus's placement, port patch 3382's test).
  const double cx = 499.97444847966585;
  const double cy = 0.23863456950699194;
  const double reach = std::hypot(cx - 500.0, cy);
  const double off = (0.24 + outside) / reach;
  return BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(500.0 + (cx - 500.0) * off, cy * off, 0.5), gp_Dir(0.0, 0.0, 1.0)),
                                  0.24, 0.5)
      .Shape();
}

// mitcad#3620, mitcad#3638: the notch whose side crosses the plate's side
// 1e-6 mm past the closing point, the seam of the plate's side face. With
// port patch 3382 alone OCCT's face/face step found no section line there
// and the cut was refused in words (before the patch it was valid and took
// out the whole notch, 0.0904779 mm3). Since port patch 3638 the section
// is found, and the seam is split where it ends and its upper part made
// the section's edge (within the section's tolerance of it): the cut is
// built and removes what the notch 1e-5 mm off the closing point removes,
// 0.0450919 mm3.
void test_notch_past_the_closing_point() {
  const TopoDS_Shape plate = spline_plate();
  const g::Shape body(plate);
  // What a cut took out, measured in a box 2 mm across about the closing
  // point (from below the plate to above it): the plate's whole volume,
  // 1.6e5 mm3, is integrated less exactly than the notch's 0.045 mm3 (the
  // difference of the whole plate and the cut one came out -2.3 mm3).
  const TopoDS_Shape about_closing = BRepPrimAPI_MakeBox(gp_Pnt(499.0, -1.0, -1.0), gp_Pnt(501.0, 1.0, 2.0)).Shape();
  const auto inside_box = [&](const TopoDS_Shape& shape) {
    BRepAlgoAPI_Common common(shape, about_closing);
    CHECK(common.IsDone());
    return common.IsDone() ? accurate_volume_of(common.Shape()) : -1.0;
  };
  const double whole = inside_box(plate);
  const TopoDS_Shape clear = cut_by(body, notch_past_the_closing_point(1e-5), "the notch 1e-5 mm off");
  CHECK(!clear.IsNull());
  if (clear.IsNull()) {
    return;
  }
  const double removed_clear = whole - inside_box(clear);
  std::printf("  the notch 1e-5 mm off the closing point removes %.7f mm3\n", removed_clear);
  CHECK(std::abs(removed_clear - 0.0450919) < 1e-3);
  const TopoDS_Shape left = cut_by(body, notch_past_the_closing_point(1e-6), "the notch 1e-6 mm past");
  CHECK(!left.IsNull());
  if (left.IsNull()) {
    return;
  }
  const double removed = whole - inside_box(left);
  std::printf("  the notch 1e-6 mm past the closing point is cut, removing %.7f mm3\n", removed);
  CHECK(std::abs(removed - removed_clear) < 1e-6);
  CHECK(!d::check_finding(left).has_value());
}

} // namespace

MITCAD_BUNDLED_TEST(invalid_boolean_words) {
  test::guarded("test_outline_open_at_the_seam", test_outline_open_at_the_seam);
  test::guarded("test_crossing_outlines_on_a_flat_face", test_crossing_outlines_on_a_flat_face);
  test::guarded("test_widened_edges", test_widened_edges);
  test::guarded("test_error_text", test_error_text);
  test::guarded("test_finding_in_its_holders_context", test_finding_in_its_holders_context);
  test::guarded("test_edge_left_off_its_faces", test_edge_left_off_its_faces);
  test::guarded("test_tool_along_the_seam", test_tool_along_the_seam);
  test::guarded("test_hole_along_the_seam_under_a_rounding", test_hole_along_the_seam_under_a_rounding);
  test::guarded("test_notch_past_the_closing_point", test_notch_past_the_closing_point);
  test::guarded("test_fillet_result_words", test_fillet_result_words);
  if (test::failures == 0) {
    std::puts("test_invalid_boolean_words: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
