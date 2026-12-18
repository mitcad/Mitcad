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

#include "history.hpp"
#include "mitcad/geometry/boolean.hpp"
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
    // smooth ends measure from.
    prepared.named.wire = BRepTools::OuterWire(face);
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

// Along a centre line: the sections swept along the part of it between the
// first and the last section, at right angles to it.
ShapePtr along_centerline(const LoftSpec& spec, const std::vector<Prepared>& sections,
                          const detail::NamedWire& named, const NameList& first, const NameList& last) {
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
  // The sections at right angles to the centre line, or as its frame turns
  // them (mitcad#543), the frame's within OCCT's confusion as a framed
  // sweep's.
  const bool framed = spec.frenet || !spec.auxiliary.empty() || spec.constant_binormal.has_value();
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
      throw std::invalid_argument("a parallel loft along a centre line takes no frame");
    }
    mode.kind = detail::PipeMode::Kind::Fixed;
    mode.fixed = gp_Ax2(along.point(0.0), along.tangent(0.0));
  }
  if (framed || spec.parallel) {
    pipe.SetTolerance(1.0e-7, 1.0e-7, 1.0e-2);
  }
  detail::set_mode(pipe, mode);
  for (const Prepared& section : sections) {
    pipe.Add(section.shape, false, false);
  }
  detail::build(pipe);
  if (!pipe.IsDone()) {
    throw std::runtime_error("the sections could not be lofted along the centre line");
  }
  if (solid && !pipe.MakeSolid()) {
    throw std::runtime_error("the loft along the centre line does not close into a solid");
  }
  detail::FaceNamer namer(solid ? detail::oriented_solid(pipe.Shape(), "the loft") : pipe.Shape());
  for (const auto& [edge, name] : named.edges) {
    namer.generated(pipe, edge, name);
  }
  if (!sections.front().point) {
    detail::name_caps(namer, pipe.FirstShape(), first);
  }
  if (!sections.back().point) {
    detail::name_caps(namer, pipe.LastShape(), last);
  }
  return namer.shape();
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

// A hollow loft (mitcad#3207): two sketch regions of one hole each. Their
// outer loops are lofted into the outside, their holes into the opening, as
// any loft of those loops (ruled or smooth, edges merged or kept), and the
// opening is cut out of the outside, so the opening runs through from one
// section to the other. Faces: side(<segment>) of the outer loops' and of
// the holes' segments, the caps start(<key>) and end(<key>) the rings the cut
// leaves of the outside's caps. The opening must stay inside the outside
// all the way between the sections. Its own limits are refused naming the
// sections, all of which have a hole (makes_hollow).
ShapePtr hollow_loft(const LoftSpec& spec) {
  const std::string sections = sections_listed(spec.sections.size());
  if (spec.sections.size() != 2) {
    throw std::invalid_argument(sections + ": unsupported: a hollow loft through more than two sections");
  }
  if (spec.closed || !spec.centerline.empty() || !spec.rails.empty()) {
    throw std::invalid_argument(sections +
                                ": unsupported: a hollow loft that is closed, along a centre line or through rails");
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
  const ShapePtr outer = loft(outside);
  const ShapePtr inner = loft(opening);
  const BooleanResult cut = boolean(BooleanOp::Cut, {outer.get()}, *inner);
  if (cut.pieces.size() != 1) {
    throw std::runtime_error("the loft's opening cuts its walls apart");
  }
  // Where the opening's wall reaches through the outer wall between the
  // sections, less is cut away than the opening holds.
  const ShapePtr& hollow = cut.pieces.front().shape;
  const double whole = detail::volume_of(outer->occt());
  const double left = detail::volume_of(hollow->occt()) + detail::volume_of(inner->occt());
  if (std::abs(whole - left) > 1.0e-5 * whole) {
    throw std::invalid_argument("the loft's opening runs through its outer wall between the sections");
  }
  return detail::run("loft", [&] { return detail::finished(*hollow, "the loft"); });
}

} // namespace

ShapePtr loft(const LoftSpec& spec) {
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
    throw std::invalid_argument("a closed loft has no centre line");
  }
  if ((spec.frenet || !spec.auxiliary.empty() || spec.constant_binormal) && spec.centerline.empty()) {
    throw std::invalid_argument("a loft's frame turns its sections along a centre line: it needs one");
  }
  if (spec.parallel && spec.centerline.empty()) {
    throw std::invalid_argument("a parallel loft moves its sections along a centre line: it needs one");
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
      throw std::invalid_argument("unsupported: a loft of curve sections along a centre line");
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
        throw std::invalid_argument("a loft has a centre line or rails, not both");
      }
      throw std::invalid_argument("unsupported: end conditions of a loft along a centre line");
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
  const bool skinned = imposed || hermite || spec.reverse_pairing;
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
                        TopoDS_Face()});
      }
      skin.front().end_face = start_face;
      skin.back().end_face = end_face;
      return skin;
    };
    // Chains have no caps (mitcad#2345).
    const NameList first = sections.front().point || spec.closed || chains
                               ? NameList{}
                               : NameList{face_name(spec.feature, "start", sections.front().key)};
    const NameList last = sections.back().point || spec.closed || chains
                              ? NameList{}
                              : NameList{face_name(spec.feature, "end", sections.back().key)};
    ShapePtr result;
    if (skinned) {
      // End conditions and rails: OCCT's through-sections cannot impose
      // them; free ends without rails keep its results.
      const std::vector<detail::SkinSection> skin = skin_of();
      result = detail::skinned_loft(skin, spec.start, spec.end, spec.rails, named->named, first, last, spec.closed,
                                    spec.solid, false, aligned && spec.rails.empty(), spec.reverse_pairing);
    } else if (!spec.centerline.empty()) {
      result = along_centerline(spec, sections, named->named, first, last);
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
                                        spec.solid, true);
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
        // merged into one smooth edge each are matched already.
        result = detail::through_sections(shapes, named->named, first, last, spec.ruled, !spec.closed && !aligned,
                                          spec.solid);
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

} // namespace mitcad::geometry
