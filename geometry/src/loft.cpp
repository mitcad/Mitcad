// SPDX-License-Identifier: MIT
#include "mitcad/geometry/loft.hpp"

#include <algorithm>
#include <cmath>
#include <limits>
#include <optional>
#include <stdexcept>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopExp.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepGProp.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <BRepTools.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Tool.hxx>
#include <GProp_GProps.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomConvert.hxx>
#include <GeomFill_SectionGenerator.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_TrimmedCurve.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Ax2.hxx>

#include "bend_reach.hpp"
#include "circle_starts.hpp"
#include "framed_copies.hpp"
#include "history.hpp"
#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "loft_corners.hpp"
#include "loft_merge.hpp"
#include "loft_skin.hpp"
#include "spine.hpp"
#include "sweep.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// A section ready to loft: its wire (or vertex), the names of the faces its
// edges make, the key of its cap, and what end conditions measure from: a
// region's plane, a face and its body.
struct Prepared {
  TopoDS_Shape shape;
  detail::NamedWire named;
  std::string key;
  bool point = false;
  std::optional<gp_Dir> normal;
  ShapePtr body;
  TopoDS_Face face;
  // Tangent Edges: Merge (mitcad#2162): each joined edge with the section's
  // edges it joins.
  std::vector<std::pair<TopoDS_Edge, std::vector<TopoDS_Edge>>> sources;
};

// The section is one closed edge (a circle, an ellipse, a closed spline).
bool one_closed_edge(const Prepared& section) {
  if (section.point || section.shape.IsNull() || section.shape.ShapeType() != TopAbs_WIRE) {
    return false;
  }
  TopoDS_Edge only;
  int edges = 0;
  for (TopExp_Explorer it(section.shape, TopAbs_EDGE); it.More(); it.Next()) {
    if (edges == 0 || !it.Current().IsSame(only)) {
      only = TopoDS::Edge(it.Current());
      ++edges;
    }
  }
  return edges == 1 && BRep_Tool::IsClosed(only);
}

// A chain section's curves joined into a wire (mitcad#2345), each edge
// named side(<curve>) after the curve whose middle is nearest to its own
// (the wire maker may copy an edge to join it), as loft_sheet names them.
detail::NamedWire chain_wire(const std::string& feature, const Path& chain, const std::string& which) {
  if (chain.empty()) {
    throw std::invalid_argument(which + " has no curves");
  }
  const auto middle_of = [](const TopoDS_Edge& edge) {
    const BRepAdaptor_Curve curve(edge);
    return curve.Value((curve.FirstParameter() + curve.LastParameter()) / 2.0);
  };
  BRepBuilderAPI_MakeWire make;
  std::vector<std::pair<gp_Pnt, std::string>> middles;
  for (const PathCurve& piece : chain) {
    const TopoDS_Edge edge = detail::model_edge(piece.curve);
    make.Add(edge);
    if (!make.IsDone()) {
      throw std::invalid_argument(placed_error(which + ": a curve does not join the curve before it",
                                               which + ": curve " + piece.name +
                                                   " does not join the curve before it"));
    }
    middles.emplace_back(middle_of(edge), piece.name);
  }
  detail::NamedWire named;
  named.wire = make.Wire();
  for (TopExp_Explorer it(named.wire, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    const gp_Pnt middle = middle_of(edge);
    double best = std::numeric_limits<double>::infinity();
    std::string name;
    for (const auto& [point, curve] : middles) {
      const double d = point.Distance(middle);
      if (d < best) {
        best = d;
        name = curve;
      }
    }
    named.edges.emplace_back(edge, face_name(feature, "side", name));
  }
  return named;
}

int wire_count(const TopoDS_Face& face) {
  int count = 0;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    ++count;
  }
  return count;
}

// The one hole of a face section (Keep Opening, mitcad#5928), refused in
// words naming the section (`which`) where the face has none or several.
TopoDS_Wire only_hole(const TopoDS_Face& face, const std::string& which) {
  const TopoDS_Wire outer = BRepTools::OuterWire(face);
  std::vector<TopoDS_Wire> holes;
  for (TopExp_Explorer w(face, TopAbs_WIRE); w.More(); w.Next()) {
    if (!w.Current().IsSame(outer)) {
      holes.push_back(TopoDS::Wire(w.Current()));
    }
  }
  if (holes.empty()) {
    throw std::invalid_argument(which + ": the face has no opening to keep");
  }
  if (holes.size() > 1) {
    throw std::invalid_argument(which + ": the face has more than one opening; keeping the opening needs one");
  }
  return holes.front();
}

Prepared prepare(const std::string& feature, const LoftSection& section, std::size_t index) {
  const std::string which = "section " + std::to_string(index + 1);
  Prepared prepared;
  switch (section.kind) {
  case LoftSection::Kind::Point:
    prepared.shape = BRepBuilderAPI_MakeVertex(section.point).Vertex();
    prepared.point = true;
    return prepared;
  case LoftSection::Kind::Region: {
    const ProfileFace profile = make_profile(section.frame, section.region);
    // loft() takes the holes into a hollow loft or leaves them out
    // (mitcad#3207, mitcad#5245) before the sections are prepared.
    if (wire_count(profile.face) > 1) {
      throw std::invalid_argument("unsupported: a loft " + which + " with holes");
    }
    prepared.named.wire = BRepTools::OuterWire(profile.face);
    for (const auto& [edge, segment] : profile.edges) {
      prepared.named.edges.emplace_back(edge, face_name(feature, "side", segment));
    }
    prepared.key = section.region.name;
    prepared.normal = section.frame.normal();
    break;
  }
  case LoftSection::Kind::Face: {
    if (!section.body) {
      throw std::invalid_argument(which + " has no body");
    }
    // A copy of the body: OCCT's lofts widen the tolerances of the
    // sections' edges, which are the body's (input_check.hpp).
    const ShapePtr body = detail::working_copy(*section.body);
    const std::vector<int> faces = body->find_faces(section.face);
    if (faces.size() != 1) {
      const std::string why = faces.empty() ? " does not exist" : " is in several pieces";
      throw std::invalid_argument(face_error(section.face, which + ": the face" + why,
                                             which + ": face " + section.face + why));
    }
    const TopoDS_Face face = body->face(faces.front());
    // A face with holes lofts its outer boundary, as a face without them
    // (mitcad#1183); the face itself, holes and all, stays what tangent and
    // smooth ends measure from. Keep Opening's opening (mitcad#5928) lofts
    // the face's hole instead, a tangent end following the faces next to
    // the hole's edges (the walls of the opening).
    prepared.named.wire = section.opening ? only_hole(face, which) : BRepTools::OuterWire(face);
    for (TopExp_Explorer e(prepared.named.wire, TopAbs_EDGE); e.More(); e.Next()) {
      if (const std::optional<std::string> name = body->name_of_edge(e.Current())) {
        prepared.named.edges.emplace_back(TopoDS::Edge(e.Current()), face_name(feature, "side", *name));
      }
    }
    prepared.key = section.face;
    prepared.body = body;
    prepared.face = face;
    break;
  }
  case LoftSection::Kind::Chain:
    // Curves joined end to end (mitcad#2345), a surface loft's section:
    // no cap, so no key.
    prepared.named = chain_wire(feature, section.chain, which);
    prepared.normal = section.normal;
    break;
  }
  prepared.shape = prepared.named.wire;
  return prepared;
}

gp_Pnt center_of(const TopoDS_Shape& shape) {
  if (shape.ShapeType() == TopAbs_VERTEX) {
    return BRep_Tool::Pnt(TopoDS::Vertex(shape));
  }
  GProp_GProps props;
  BRepGProp::LinearProperties(shape, props);
  return props.CentreOfMass();
}

// What a loft along a centre line meets in the bends of it, told whether the
// loft is built or not.
struct LoftBends {
  // The worst bend whose center a section reaches (mitcad#7054).
  std::optional<detail::BendReach> reached;
  // Where the loft passes through itself: a section past the center of a
  // bend, or sections that run backwards between two of them (mitcad#7069).
  std::optional<detail::BendFold> fold;
};

// Along a centre line: the sections swept along the part of it between the
// first and the last section, at right angles to it. `met` becomes what it
// meets in the bends.
ShapePtr along_centerline(const LoftSpec& spec, const std::vector<Prepared>& sections, const NameList& first,
                          const NameList& last, LoftBends& met) {
  const Path& centerline = spec.centerline;
  const bool solid = spec.solid;
  const detail::Spine spine(detail::path_wire(centerline));
  double a = spine.nearest(center_of(sections.front().shape));
  double b = spine.nearest(center_of(sections.back().shape));
  TopoDS_Wire part;
  if (a <= b) {
    part = spine.part(a, b);
  } else {
    part = TopoDS::Wire(spine.part(b, a).Reversed());
  }
  BRepOffsetAPI_MakePipeShell pipe(part);
  const detail::Spine along(part);
  const bool framed = spec.frenet || !spec.auxiliary.empty() || spec.constant_binormal.has_value();
  // (mitcad#7054) A section that reaches past the center of a bend of the
  // center line turns back through the sections beside it: the solid passes
  // through itself there, which its check does not tell (along_bends says it).
  // (With a frame, and between the sections, below.)
  if (solid && !spec.parallel && !framed) {
    std::vector<detail::SectionInBend> bends;
    for (const Prepared& section : sections) {
      if (!section.point && section.shape.ShapeType() == TopAbs_WIRE) {
        detail::add_section(bends, along, along.nearest(center_of(section.shape)),
                            {detail::NamedWire{TopoDS::Wire(section.shape), {}}});
      }
    }
    met.reached = detail::reached_bend(bends);
    if (met.reached && met.reached->reach > met.reached->radius + detail::kAxisTouch) {
      met.fold = detail::BendFold{met.reached->at, met.reached};
    }
  }
  // The sections at right angles to the centre line, or as its frame turns
  // them (mitcad#543), the frame's within OCCT's confusion as a framed
  // sweep's.
  if (int(spec.frenet) + int(!spec.auxiliary.empty()) + int(spec.constant_binormal.has_value()) > 1) {
    throw std::invalid_argument(
        "a loft follows the Frenet frame, an auxiliary curve or a constant binormal, not both");
  }
  detail::PipeMode mode = detail::frame_mode(spec.frenet, spec.auxiliary, spec.curvilinear,
                                             spec.constant_binormal, detail::perpendicular_mode(along));
  // Parallel (mitcad#547): a constant frame, so the sections only move
  // along the centre line, as a parallel sweep's profile does.
  if (spec.parallel) {
    if (framed) {
      throw std::invalid_argument("a parallel loft along a center line takes no frame");
    }
    mode.kind = detail::PipeMode::Kind::Fixed;
    mode.fixed = gp_Ax2(along.point(0.0), along.tangent(0.0));
  }
  constexpr double kFramed = 1.0e-7;
  // (The pipe shell's own.)
  constexpr double kUnframed = 1.0e-4;
  if (framed || spec.parallel) {
    pipe.SetTolerance(kFramed, kFramed, 1.0e-2);
  }
  // (mitcad#7407) Circles start where the ones beside them do in the frame;
  // one on a body stays as it is.
  std::vector<detail::NamedWire> outlines;
  std::size_t kept = sections.size();
  for (std::size_t i = 0; i < sections.size(); ++i) {
    outlines.push_back(sections[i].point ? detail::NamedWire{} : sections[i].named);
    if (sections[i].body) {
      kept = std::min(kept, i);
    }
  }
  detail::match_circle_starts(along, mode, outlines, kept < sections.size() ? kept : 0,
                              framed || spec.parallel ? kFramed : kUnframed);
  std::vector<TopoDS_Shape> placed;
  for (std::size_t i = 0; i < sections.size(); ++i) {
    placed.push_back(sections[i].point ? sections[i].shape : TopoDS_Shape(outlines[i].wire));
  }
  // (mitcad#7065, mitcad#7069) Past the center of a bend at a section or
  // between two of them, in a frame, where the sections turn on the way, and
  // without one. (Along straight lines sections without a frame only move on.)
  bool bends = false;
  for (int i = 0; i < along.edge_count(); ++i) {
    bends = bends || !along.edge_straight(i);
  }
  if (solid && !spec.parallel && !met.fold && (framed || bends)) {
    met.fold = detail::fold_between_sections(along, mode, placed, framed ? kFramed : kUnframed);
  }
  detail::set_mode(pipe, mode);
  for (const TopoDS_Shape& section : placed) {
    pipe.Add(section, false, false);
  }
  detail::build(pipe);
  // (MITCAD_TEST_OCCT_REFUSES="loft along a center line", for the refusal
  // of one that folds.)
  if (!pipe.IsDone() || detail::refusal_asked("loft along a center line")) {
    throw std::runtime_error("the sections could not be lofted along the center line");
  }
  if (solid && !pipe.MakeSolid()) {
    throw std::runtime_error("the loft along the center line does not close into a solid");
  }
  detail::FaceNamer namer(solid ? detail::oriented_solid(pipe.Shape(), "the loft") : pipe.Shape());
  // The sides are named after the first section that is not a point.
  for (const detail::NamedWire& outline : outlines) {
    if (outline.wire.IsNull()) {
      continue;
    }
    for (const auto& [edge, name] : outline.edges) {
      namer.generated(pipe, edge, name);
    }
    break;
  }
  if (!sections.front().point) {
    detail::name_caps(namer, pipe.FirstShape(), first);
  }
  if (!sections.back().point) {
    detail::name_caps(namer, pipe.LastShape(), last);
  }
  return namer.shape();
}

// The finished loft along a centre line. One that passes through itself in a
// bend (mitcad#7054, mitcad#7069) is kept where the kernel's check takes it
// as a valid solid of positive volume, with a note that says so
// (detail::keep_folded). One that is not built, is invalid or is turned inside
// out is refused with the bend as the reason.
ShapePtr along_bends(const LoftSpec& spec, const std::vector<Prepared>& sections, const NameList& first,
                     const NameList& last) {
  LoftBends met;
  try {
    // (In a run of its own, so that OCCT's failures get the reason too.)
    return detail::run("loft", [&] {
      ShapePtr done = detail::finished(*along_centerline(spec, sections, first, last, met), "the loft");
      if (!met.fold) {
        return done;
      }
      if (!(volume(*done) > 0.0)) {
        throw std::runtime_error("the solid is turned inside out");
      }
      if (met.fold->bend) {
        detail::keep_folded(*done, "the loft", "a section", *met.fold);
      } else {
        // (A loft is not built in pieces, as keep_folded() says of a sweep.)
        const gp_Pnt& at = met.fold->at;
        done->add_note("the loft passes through itself along its center line",
                       {Shape::NotePlace::at(at.X(), at.Y(), at.Z())});
      }
      return done;
    });
  } catch (const Cancelled&) {
    throw;
  } catch (const std::runtime_error& error) {
    const std::string text = error.what();
    const std::optional<detail::BendReach> bend = met.fold ? met.fold->bend : met.reached;
    if ((!bend && !met.fold) || text.find("out of memory") != std::string::npos) {
      throw;
    }
    throw std::runtime_error(bend ? detail::bend_refusal("the loft", "a section", *bend, error_message(text))
                                  : detail::loft_crossing_refusal(error_message(text), met.fold->at));
  }
}

// A sketch region section with holes (mitcad#3207).
bool has_holes(const LoftSection& section) {
  return section.kind == LoftSection::Kind::Region && section.region.loops.size() > 1;
}

// Whether the sections can make a hollow loft (mitcad#3207): a solid whose
// sections are all sketch regions of one hole each. Otherwise their holes
// are left out (mitcad#5245).
bool makes_hollow(const LoftSpec& spec) {
  return spec.solid && std::all_of(spec.sections.begin(), spec.sections.end(), [](const LoftSection& s) {
           return s.kind == LoftSection::Kind::Region && s.region.loops.size() == 2;
         });
}

// The sections 1 to count in words: "sections 1 and 2", "sections 1, 2
// and 3".
std::string sections_listed(std::size_t count) {
  if (count < 2) {
    return "section 1";
  }
  std::string listed = "sections ";
  for (std::size_t n = 1; n < count; ++n) {
    listed += (n == 1 ? "" : ", ") + std::to_string(n);
  }
  return listed + " and " + std::to_string(count);
}

// The opening's loft `inner` cut out of the outside's `outer` (a hollow
// loft's, mitcad#3207, and Keep Opening's, mitcad#5928): one valid solid,
// refused where the cut leaves pieces or where the opening's wall reaches
// through the outer wall between the sections (less cut away than the
// opening holds, by more than 1e-5 of the outside's volume).
ShapePtr cut_opening(const ShapePtr& outer, const ShapePtr& inner) {
  const BooleanResult cut = boolean(BooleanOp::Cut, {outer.get()}, *inner);
  if (cut.pieces.size() != 1) {
    throw std::runtime_error("the loft's opening cuts its walls apart");
  }
  // Where the opening's wall reaches through the outer wall between the
  // sections, less is cut away than the opening holds.
  const ShapePtr& hollow = cut.pieces.front().shape;
  const double whole = detail::closed_volume_of(outer->occt());
  const double left = detail::closed_volume_of(hollow->occt()) + detail::closed_volume_of(inner->occt());
  if (std::abs(whole - left) > 1.0e-5 * whole) {
    throw std::invalid_argument("the loft's opening runs through its outer wall between the sections");
  }
  return detail::run("loft", [&] { return detail::finished(*hollow, "the loft"); });
}

ShapePtr lofted(const LoftSpec& spec, bool walls, const std::vector<std::size_t>& numbers = {});

// The matching points of a loft of an outside and an opening (a hollow
// loft's, Keep Opening's; mitcad#6198): the two are lofted on their own,
// each matched at the matches whose points lie on its outlines, with their
// numbers among all of them for the refusals. `outer` and `holes`: each
// section's outer outline and its hole's. A match that joins an outline to
// a hole is refused in words.
struct SplitMatches {
  std::vector<std::vector<gp_Pnt>> outside;
  std::vector<std::size_t> outside_numbers;
  std::vector<std::vector<gp_Pnt>> opening;
  std::vector<std::size_t> opening_numbers;
};

SplitMatches split_matches(const std::vector<std::vector<gp_Pnt>>& matches, const std::vector<TopoDS_Wire>& outer,
                           const std::vector<TopoDS_Wire>& holes) {
  // The model's geometric tolerance (mitcad#224).
  constexpr double kOnSection = 0.01;
  const auto away = [](const gp_Pnt& p, const TopoDS_Wire& wire) {
    BRepExtrema_DistShapeShape distance(BRepBuilderAPI_MakeVertex(p).Vertex(), wire);
    return distance.IsDone() && distance.NbSolution() > 0 ? distance.Value()
                                                          : std::numeric_limits<double>::infinity();
  };
  SplitMatches split;
  for (std::size_t m = 0; m < matches.size(); ++m) {
    const std::string which = "matching point " + std::to_string(m + 1);
    if (matches[m].size() != outer.size()) {
      throw std::invalid_argument(which + " has no point on every section");
    }
    std::size_t on_holes = 0;
    for (std::size_t i = 0; i < outer.size(); ++i) {
      const double to_outer = away(matches[m][i], outer[i]);
      const double to_hole = away(matches[m][i], holes[i]);
      if (std::min(to_outer, to_hole) > kOnSection) {
        throw std::invalid_argument(placed_error(
            which + " does not lie on " + (i == 0 ? "the first profile" : "the second profile"),
            which + " does not lie on section " + std::to_string(i + 1), {point_place(matches[m][i])}));
      }
      on_holes += to_hole < to_outer ? 1 : 0;
    }
    if (on_holes != 0 && on_holes != outer.size()) {
      throw std::invalid_argument(which + " joins the outer outline of one profile to the opening of the other");
    }
    (on_holes == 0 ? split.outside : split.opening).push_back(matches[m]);
    (on_holes == 0 ? split.outside_numbers : split.opening_numbers).push_back(m + 1);
  }
  return split;
}

// A hollow loft (mitcad#3207): two sketch regions of one hole each. Their
// outer loops are lofted into the outside, their holes into the opening, as
// any loft of those loops (ruled or smooth, edges merged or kept), and the
// opening is cut out of the outside, so the opening runs through from one
// section to the other. Faces: side(<segment>) of the outer loops' and of
// the holes' segments, the caps start(<key>) and end(<key>) the rings the cut
// leaves of the outside's caps. The opening must stay inside the outside
// all the way between the sections. Its own limits are refused naming the
// sections, all of which have a hole (makes_hollow). Matching points
// (mitcad#6198) match the outside or the opening, whichever they lie on.
ShapePtr hollow_loft(const LoftSpec& spec) {
  const std::string sections = sections_listed(spec.sections.size());
  if (spec.sections.size() != 2) {
    throw std::invalid_argument(sections + ": unsupported: a hollow loft through more than two sections");
  }
  if (spec.closed || !spec.centerline.empty() || !spec.rails.empty()) {
    throw std::invalid_argument(sections +
                                ": unsupported: a hollow loft that is closed, along a center line or through rails");
  }
  if (spec.start.kind != LoftEnd::Kind::Free || spec.end.kind != LoftEnd::Kind::Free) {
    throw std::invalid_argument(sections + ": unsupported: end conditions of a hollow loft");
  }
  LoftSpec outside = spec;
  LoftSpec opening = spec;
  for (std::size_t i = 0; i < 2; ++i) {
    outside.sections[i].region.loops.resize(1);
    std::vector<Loop>& loops = opening.sections[i].region.loops;
    loops.erase(loops.begin());
  }
  SplitMatches split;
  if (!spec.matches.empty()) {
    split = detail::run("loft", [&] {
      std::vector<TopoDS_Wire> outer;
      std::vector<TopoDS_Wire> holes;
      for (std::size_t i = 0; i < 2; ++i) {
        const LoftSection& around = outside.sections[i];
        const LoftSection& hole = opening.sections[i];
        outer.push_back(BRepTools::OuterWire(make_profile(around.frame, around.region).face));
        holes.push_back(BRepTools::OuterWire(make_profile(hole.frame, hole.region).face));
      }
      return split_matches(spec.matches, outer, holes);
    });
  }
  outside.matches = split.outside;
  opening.matches = split.opening;
  return cut_opening(lofted(outside, false, split.outside_numbers), lofted(opening, false, split.opening_numbers));
}

// The loft through the sections; `walls` (Keep Opening, mitcad#5928): one
// of opening_loft's two, two face sections skinned with their walls
// (SkinSection::walls) whatever their ends. `numbers`: the matches' numbers
// in the refusals where they are some of a loft's (split_matches); empty:
// 1, 2, ...
ShapePtr lofted(const LoftSpec& spec, bool walls, const std::vector<std::size_t>& numbers) {
  const std::size_t count = spec.sections.size();
  if (count < 2) {
    throw std::invalid_argument("a loft needs two or more sections");
  }
  // Sketch profiles with holes (mitcad#3207): a hollow loft where they can
  // make one; otherwise their holes are left out (mitcad#5245) and each
  // profile lofts its outer outline, solid across its holes as a face with
  // holes does (mitcad#1183). The model warns about the holes it leaves out.
  if (std::any_of(spec.sections.begin(), spec.sections.end(), has_holes)) {
    if (makes_hollow(spec)) {
      return hollow_loft(spec);
    }
    LoftSpec outlines = spec;
    for (LoftSection& section : outlines.sections) {
      if (section.kind == LoftSection::Kind::Region) {
        section.region.loops.resize(1);
      }
    }
    return loft(outlines);
  }
  for (std::size_t i = 1; i + 1 < count; ++i) {
    if (spec.sections[i].kind == LoftSection::Kind::Point) {
      throw std::invalid_argument("a point can only be the first or the last section of a loft");
    }
  }
  if (spec.closed && (spec.sections.front().kind == LoftSection::Kind::Point ||
                      spec.sections.back().kind == LoftSection::Kind::Point)) {
    throw std::invalid_argument("a closed loft has no point sections");
  }
  if (spec.closed && !spec.centerline.empty()) {
    throw std::invalid_argument("a closed loft has no center line");
  }
  if ((spec.frenet || !spec.auxiliary.empty() || spec.constant_binormal) && spec.centerline.empty()) {
    throw std::invalid_argument("a loft's frame turns its sections along a center line: it needs one");
  }
  if (spec.parallel && spec.centerline.empty()) {
    throw std::invalid_argument("a parallel loft moves its sections along a center line: it needs one");
  }
  if (spec.closed && !spec.ruled && count < 3) {
    throw std::invalid_argument("a smooth closed loft needs three or more sections");
  }
  // Chains of curves (mitcad#2345): a surface through chains only, all
  // open or all closed (checked once they are wires), and points first or
  // last (mitcad#4290; checked above): the sheet ends in the point, an open
  // chain's ends running to it along the side edges.
  const bool chains = std::any_of(spec.sections.begin(), spec.sections.end(),
                                  [](const LoftSection& s) { return s.kind == LoftSection::Kind::Chain; });
  if (chains) {
    if (!std::all_of(spec.sections.begin(), spec.sections.end(), [](const LoftSection& s) {
          return s.kind == LoftSection::Kind::Chain || s.kind == LoftSection::Kind::Point;
        })) {
      throw std::invalid_argument("a loft of curve sections has only curve sections, and points first or last");
    }
    if (spec.solid) {
      throw std::invalid_argument("a loft of curve sections is a surface");
    }
    if (!spec.centerline.empty()) {
      throw std::invalid_argument("unsupported: a loft of curve sections along a center line");
    }
  }
  const auto imposes = [](const LoftEnd& end) {
    return end.kind != LoftEnd::Kind::Free && end.kind != LoftEnd::Kind::PointSharp;
  };
  const bool imposed = imposes(spec.start) || imposes(spec.end) || !spec.rails.empty();
  if (imposed) {
    if (spec.closed) {
      throw std::invalid_argument("a closed loft has no end conditions or rails");
    }
    if (spec.ruled) {
      throw std::invalid_argument("a ruled loft has no end conditions or rails");
    }
    if (!spec.centerline.empty()) {
      if (!spec.rails.empty()) {
        throw std::invalid_argument("a loft has a center line or rails, not both");
      }
      throw std::invalid_argument("unsupported: end conditions of a loft along a center line");
    }
  }
  // Smooth lofts through three or more sections, and closed ones, are the
  // stored ones' piecewise cubic Hermite surfaces (skin.hpp), which OCCT's
  // through-sections do not give; two sections it makes the same ruled
  // surface.
  const bool hermite = !imposed && spec.centerline.empty() && !spec.ruled && count >= 3;
  // Reverse Edge Pairing (mitcad#4438): open chains of curves, skinned so
  // that the chains after the first can be turned round once matched (two
  // sections ruled between them as OCCT rules them, more the Hermite
  // surfaces); whether the chains are open is checked once they are wires.
  if (spec.reverse_pairing) {
    if (!chains) {
      throw std::invalid_argument("Reverse Edge Pairing turns sections of curves or edges round, and the loft has "
                                  "none");
    }
    if (spec.closed) {
      throw std::invalid_argument("a closed loft has no Reverse Edge Pairing");
    }
    if (spec.ruled && count > 2) {
      throw std::invalid_argument("a ruled loft through more than two sections has no Reverse Edge Pairing");
    }
  }
  // Matching points and inner sections crossed at right angles
  // (mitcad#4669): skinned, the sections matched at the points (as along
  // rails) and the derivative across a crossed section along its normal.
  // Along a centre line OCCT's pipe shell matches the sections itself,
  // whatever edges it is given (BRepFill_PipeShell runs its own
  // BRepFill_CompatibleWires over them), and takes no derivative at a
  // section, so neither can be held there (mitcad#6198).
  const bool matching = !spec.matches.empty();
  const bool crossing = !spec.perpendicular_at.empty();
  if (matching) {
    if (!spec.rails.empty()) {
      throw std::invalid_argument("a loft matches its sections by its rails or by matching points, not both");
    }
    if (!spec.centerline.empty()) {
      throw std::invalid_argument("unsupported: matching points of a loft along a center line");
    }
    for (std::size_t m = 0; m < spec.matches.size(); ++m) {
      if (spec.matches[m].size() != count) {
        throw std::invalid_argument("matching point " + std::to_string(m + 1) + " has no point on every section");
      }
    }
  }
  if (crossing) {
    for (const std::size_t i : spec.perpendicular_at) {
      if (i == 0 || i + 1 >= count) {
        throw std::invalid_argument("only an inner section is crossed at right angles; the first and the last "
                                    "take end conditions");
      }
    }
    if (spec.ruled) {
      throw std::invalid_argument("a ruled loft runs straight between its sections and crosses none at right "
                                  "angles");
    }
    if (!spec.centerline.empty()) {
      throw std::invalid_argument("unsupported: a loft along a center line crossing an inner section at right "
                                  "angles");
    }
  }
  // (mitcad#6198) A ruled loft through more than two sections, or closed,
  // is OCCT's ruled one, a face from section to section per edge, of the
  // sections matched at the points.
  const bool ruled_matched = matching && spec.ruled && (count > 2 || spec.closed);
  // Keep Opening's lofts (mitcad#5928) are skinned with free ends too, so
  // that a side along an edge the sections share is left out
  // (SkinSection::walls).
  const bool skinned =
      imposed || hermite || spec.reverse_pairing || (matching && !ruled_matched) || crossing || walls;
  // Without rails, matching points or a centre line the sections say
  // themselves which points meet (mitcad#7369): thin curved strips and
  // others the kernel cannot match are matched at their corners.
  const bool unguided = !matching && spec.rails.empty() && spec.centerline.empty();
  return detail::run("loft", [&] {
    std::vector<Prepared> sections;
    for (std::size_t i = 0; i < count; ++i) {
      sections.push_back(prepare(spec.feature, spec.sections[i], i));
    }
    // Tangent Edges: Merge (mitcad#2162): the sections' tangent edges
    // joined; sections that each became one smooth closed edge start at
    // corresponding points and loft edge for edge as they are.
    bool aligned = false;
    if (spec.merge_tangent) {
      std::vector<detail::MergeSection> merging;
      for (const Prepared& section : sections) {
        detail::MergeSection one;
        one.point = section.point;
        one.named = section.named;
        merging.push_back(std::move(one));
      }
      aligned = detail::merge_tangent_edges(merging);
      for (std::size_t i = 0; i < count; ++i) {
        if (!sections[i].point) {
          sections[i].named = merging[i].named;
          sections[i].shape = merging[i].named.wire;
          sections[i].sources = merging[i].sources;
        }
      }
    }
    const auto named = std::find_if(sections.begin(), sections.end(), [](const Prepared& s) { return !s.point; });
    if (named == sections.end()) {
      throw std::invalid_argument("a loft needs a section that is not a point");
    }
    if (chains) {
      // A point section is neither (mitcad#4290).
      const bool open = !BRep_Tool::IsClosed(named->shape);
      for (const Prepared& section : sections) {
        if (!section.point && BRep_Tool::IsClosed(section.shape) == open) {
          throw std::invalid_argument("the curve sections must be all open or all closed");
        }
      }
      // (mitcad#4438) Closed sections have no ends to pair.
      if (spec.reverse_pairing && !open) {
        throw std::invalid_argument("Reverse Edge Pairing turns open sections round, and the sections are closed");
      }
    }
    // A Perpendicular end's face (mitcad#2345), found on its body: read
    // only, its surface's normals along the section; so a Tangent end's at
    // a chain (mitcad#4438), the face it continues; a region's or a face
    // section's Tangent takes none.
    const auto end_face_of = [](const LoftEnd& end, const LoftSection& section, const char* which) {
      const bool tangent_at_chain = end.kind == LoftEnd::Kind::Tangent && section.kind == LoftSection::Kind::Chain;
      if ((end.kind != LoftEnd::Kind::Perpendicular && !tangent_at_chain) || !end.body) {
        return TopoDS_Face();
      }
      const std::vector<int> faces = end.body->find_faces(end.face);
      if (faces.size() != 1) {
        const std::string why = faces.empty() ? " does not exist" : " is in several pieces";
        throw std::invalid_argument(face_error(end.face, std::string("the ") + which + " condition's face" + why,
                                               std::string("the ") + which + " condition's face " + end.face +
                                                   why));
      }
      return end.body->face(faces.front());
    };
    const TopoDS_Face start_face = end_face_of(spec.start, spec.sections.front(), "start");
    const TopoDS_Face end_face = end_face_of(spec.end, spec.sections.back(), "end");
    const auto skin_of = [&] {
      std::vector<detail::SkinSection> skin;
      for (const Prepared& section : sections) {
        skin.push_back({section.shape, section.point, section.normal, section.body, section.face, section.sources,
                        TopoDS_Face(), walls});
      }
      skin.front().end_face = start_face;
      skin.back().end_face = end_face;
      return skin;
    };
    // (mitcad#7369) The sections paired at their corners: `paired`, edge for
    // edge as they now are, or `at_corners`, corners as matching points.
    detail::SectionPairing pairing;
    if (unguided && !aligned) {
      pairing = detail::pair_at_corners(skin_of(), spec.solid ? "profile" : "section");
    }
    const bool paired = !pairing.wires.empty();
    const bool at_corners = !pairing.corners.empty();
    for (std::size_t i = 0; paired && i < count; ++i) {
      if (!sections[i].point) {
        sections[i].named.wire = pairing.wires[i];
        sections[i].shape = pairing.wires[i];
      }
    }
    const bool ruled_at_corners = at_corners && spec.ruled && (count > 2 || spec.closed);
    // Chains have no caps (mitcad#2345).
    const NameList first = sections.front().point || spec.closed || chains
                               ? NameList{}
                               : NameList{face_name(spec.feature, "start", sections.front().key)};
    const NameList last = sections.back().point || spec.closed || chains
                              ? NameList{}
                              : NameList{face_name(spec.feature, "end", sections.back().key)};
    ShapePtr result;
    if (skinned || (at_corners && !ruled_at_corners)) {
      // End conditions and rails: OCCT's through-sections cannot impose
      // them; free ends without rails keep its results.
      const std::vector<detail::SkinSection> skin = skin_of();
      // (mitcad#4669) The matching points, and the planes of the inner
      // sections crossed at right angles: a region's or a chain's plane, a
      // planar face's.
      detail::SkinExtra extra;
      extra.matches = at_corners ? pairing.corners : spec.matches;
      extra.numbers = numbers;
      extra.by_length = at_corners;
      extra.crossing.assign(count, std::nullopt);
      for (const std::size_t i : spec.perpendicular_at) {
        const Prepared& section = sections[i];
        std::optional<gp_Dir> normal = section.normal;
        if (!normal && !section.face.IsNull()) {
          const BRepAdaptor_Surface surface(section.face);
          if (surface.GetType() == GeomAbs_Plane) {
            normal = surface.Plane().Axis().Direction();
          }
        }
        if (!normal) {
          throw std::invalid_argument("section " + std::to_string(i + 1) +
                                      " does not lie in a plane, so the loft cannot cross it at right angles");
        }
        extra.crossing[i] = normal;
      }
      result = detail::skinned_loft(skin, spec.start, spec.end, spec.rails, named->named, first, last, spec.closed,
                                    spec.solid, false, (aligned || paired) && spec.rails.empty() && !matching,
                                    spec.reverse_pairing, extra);
    } else if (ruled_matched || ruled_at_corners) {
      detail::SkinExtra extra;
      extra.matches = at_corners ? pairing.corners : spec.matches;
      extra.numbers = numbers;
      detail::PointMatched matched = detail::matched_at_points(skin_of(), named->named, extra, spec.solid);
      if (spec.closed) {
        matched.sections.push_back(matched.sections.front());
      }
      result = detail::through_sections(matched.sections, matched.named, first, last, true, false, spec.solid);
    } else if (!spec.centerline.empty()) {
      return along_bends(spec, sections, first, last);
    } else {
      // (mitcad#2141, mitcad#2143) Two sections ruled face by face: where
      // both run on smoothly through matched vertices (a circle and a
      // slot), OCCT's faces meet at a crease between them that no offset
      // closes; skinned with the faces tangent there instead. Ruled and
      // smooth alike (mitcad#2191): two sections are straight either way,
      // and the eased faces are still straight between them.
      //
      // (mitcad#2271) Sections merged into one smooth closed edge each
      // (mitcad#2162) have no such vertices, and their one side face is
      // tangent-continuous; but OCCT's through-sections makes its surface a
      // clamped one that only closes on itself, which the kernel's offset
      // does not take (Shell failed Inside): skinned here as they are, the
      // side's surface periodic where it closes (skinned_loft).
      if (count == 2 && !spec.closed) {
        const std::vector<detail::SkinSection> skin = skin_of();
        const bool rings = aligned && !sections.front().point && !sections.back().point;
        if (rings) {
          result = detail::skinned_loft(skin, spec.start, spec.end, {}, named->named, first, last, false, spec.solid,
                                        false, true);
        } else if (!aligned) {
          result = detail::skinned_loft(skin, spec.start, spec.end, {}, named->named, first, last, false,
                                        spec.solid, true, paired);
        }
      }
      if (!result) {
        std::vector<TopoDS_Shape> shapes;
        for (const Prepared& section : sections) {
          shapes.push_back(section.shape);
        }
        if (spec.closed) {
          shapes.push_back(sections.front().shape);
        }
        // Matching the wires' starts would turn the repeated first section
        // of a closed loft on its own, twisting the last piece. Sections
        // merged into one smooth edge each, or paired at their corners, are
        // matched already.
        result = detail::through_sections(shapes, named->named, first, last, spec.ruled,
                                          !spec.closed && !aligned && !paired, spec.solid);
        // (mitcad#2271) Two sections of one closed edge each with Tangent
        // Edges Keep (a circle and an ellipse or a closed spline): OCCT's
        // side closes on itself as a clamped surface, which the kernel's
        // offset does not take outward (Shell Outside Sharp failed). The
        // same surface made periodic where it closes smoothly, as Merge's
        // skinned rings are: the loft's geometry and topology unchanged.
        if (count == 2 && !spec.closed && one_closed_edge(sections.front()) && one_closed_edge(sections.back())) {
          detail::periodic_closed_sides(result->occt());
        }
      }
    }
    return detail::finished(*result, "the loft");
  });
}

// Keep Opening (mitcad#5928, LoftSpec::keep_opening): the outer boundaries
// of two planar faces of one hole each lofted into the outside and their
// holes into the opening, both with their walls, the opening cut out of
// the outside (cut_opening). What it cannot take is refused in words, a
// face naming its section, so that an edit that leaves a face without its
// opening fails there instead of filling it.
ShapePtr opening_loft(const LoftSpec& spec) {
  const std::size_t count = spec.sections.size();
  if (!spec.solid) {
    throw std::invalid_argument("a surface loft has no opening to keep");
  }
  if (count != 2) {
    throw std::invalid_argument(sections_listed(count) + ": keeping the opening needs exactly two sections");
  }
  if (spec.closed || !spec.centerline.empty() || !spec.rails.empty()) {
    throw std::invalid_argument("keeping the opening needs an open loft without rails or a center line");
  }
  const auto free_or_tangent = [](const LoftEnd& end) {
    return end.kind == LoftEnd::Kind::Free || end.kind == LoftEnd::Kind::Tangent;
  };
  if (!free_or_tangent(spec.start) || !free_or_tangent(spec.end) ||
      (spec.start.kind == LoftEnd::Kind::Tangent && spec.end.kind == LoftEnd::Kind::Tangent)) {
    throw std::invalid_argument("keeping the opening takes free ends or a tangent end at one of them");
  }
  for (std::size_t i = 0; i < count; ++i) {
    const LoftSection& section = spec.sections[i];
    const std::string which = "section " + std::to_string(i + 1);
    if (section.kind != LoftSection::Kind::Face || !section.body) {
      throw std::invalid_argument(which + ": keeping the opening needs a face of a body");
    }
    const std::vector<int> faces = section.body->find_faces(section.face);
    if (faces.size() != 1) {
      const std::string why = faces.empty() ? " does not exist" : " is in several pieces";
      throw std::invalid_argument(face_error(section.face, which + ": the face" + why,
                                             which + ": face " + section.face + why));
    }
    const TopoDS_Face face = section.body->face(faces.front());
    if (BRepAdaptor_Surface(face).GetType() != GeomAbs_Plane) {
      throw std::invalid_argument(which + ": keeping the opening needs a planar face");
    }
    only_hole(face, which);
  }
  LoftSpec outside = spec;
  outside.keep_opening = false;
  LoftSpec opening = outside;
  for (LoftSection& section : opening.sections) {
    section.opening = true;
  }
  // Matching points on the outer boundaries or on the openings
  // (mitcad#6198), as a hollow loft's.
  SplitMatches split;
  if (!spec.matches.empty()) {
    split = detail::run("loft", [&] {
      std::vector<TopoDS_Wire> outlines;
      std::vector<TopoDS_Wire> holes;
      for (std::size_t i = 0; i < count; ++i) {
        const LoftSection& section = spec.sections[i];
        const TopoDS_Face face = section.body->face(section.body->find_faces(section.face).front());
        outlines.push_back(BRepTools::OuterWire(face));
        holes.push_back(only_hole(face, "section " + std::to_string(i + 1)));
      }
      return split_matches(spec.matches, outlines, holes);
    });
  }
  outside.matches = split.outside;
  opening.matches = split.opening;
  const ShapePtr outer = lofted(outside, true, split.outside_numbers);
  const ShapePtr inner = lofted(opening, true, split.opening_numbers);
  return cut_opening(outer, inner);
}

} // namespace

ShapePtr loft(const LoftSpec& spec) {
  if (spec.keep_opening) {
    return opening_loft(spec);
  }
  return lofted(spec, false);
}

std::vector<std::vector<gp_Pnt>> loft_connections(const LoftSpec& spec, const Shape& loft) {
  return detail::run("loft connection lines", [&] {
    // What lies on a section: a region's face (its holes' edges too), a
    // face section's face, a chain's curves, a point.
    std::vector<TopoDS_Shape> on_sections;
    for (std::size_t i = 0; i < spec.sections.size(); ++i) {
      const LoftSection& section = spec.sections[i];
      switch (section.kind) {
      case LoftSection::Kind::Region:
        on_sections.push_back(make_profile(section.frame, section.region).face);
        break;
      case LoftSection::Kind::Face:
        if (section.body) {
          const std::vector<int> faces = section.body->find_faces(section.face);
          if (faces.size() == 1) {
            on_sections.push_back(section.body->face(faces.front()));
          }
        }
        break;
      case LoftSection::Kind::Point:
        on_sections.push_back(BRepBuilderAPI_MakeVertex(section.point).Vertex());
        break;
      case LoftSection::Kind::Chain:
        on_sections.push_back(chain_wire(spec.feature, section.chain, "section " + std::to_string(i + 1)).wire);
        break;
      }
    }
    // The model's geometric tolerance (mitcad#224).
    static constexpr double kOnSection = 0.01;
    constexpr int kSteps = 16;
    std::vector<std::vector<gp_Pnt>> lines;
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
    TopExp::MapShapes(loft.occt(), TopAbs_EDGE, edges);
    for (int e = 1; e <= edges.Extent(); ++e) {
      const TopoDS_Edge& edge = TopoDS::Edge(edges(e));
      if (BRep_Tool::Degenerated(edge)) {
        continue;
      }
      const BRepAdaptor_Curve curve(edge);
      const double first = curve.FirstParameter();
      const double last = curve.LastParameter();
      // On a section where it lies on that one section all along: a line
      // through three sections evenly apart has its middle on the middle
      // one (mitcad#6198).
      std::vector<TopoDS_Shape> along;
      for (const double share : {0.5, 0.25, 0.75}) {
        along.push_back(BRepBuilderAPI_MakeVertex(curve.Value(first + (last - first) * share)).Shape());
      }
      const bool on_a_section =
          std::any_of(on_sections.begin(), on_sections.end(), [&along](const TopoDS_Shape& section) {
            return std::all_of(along.begin(), along.end(), [&section](const TopoDS_Shape& point) {
              BRepExtrema_DistShapeShape distance(point, section);
              return distance.IsDone() && distance.NbSolution() > 0 && distance.Value() <= kOnSection;
            });
          });
      if (on_a_section) {
        continue;
      }
      std::vector<gp_Pnt> points;
      for (int k = 0; k <= kSteps; ++k) {
        points.push_back(curve.Value(first + (last - first) * k / kSteps));
      }
      lines.push_back(std::move(points));
    }
    return lines;
  });
}

} // namespace mitcad::geometry
