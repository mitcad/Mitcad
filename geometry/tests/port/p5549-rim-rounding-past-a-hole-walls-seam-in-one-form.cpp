// SPDX-License-Identifier: MIT
// Port patch 5549: a piece of a constant-radius rounding that the walk
// starts past the seam of one of its faces, on the same two faces as the
// piece before it, takes the piece before's quasi-angular sections, so that
// both pieces have surfaces of one form across and meet along the section
// at the seam. Each piece chose its sections' form by its own widest
// section (BlendFunc::GetShape): the quasi-angular one (degree 6, 7 poles
// across) beyond a third of a turn, the rational one of one span (degree 2,
// 3 poles) below it; a rounding whose section narrows below a third of a
// turn just past the seam came out as two surfaces of other forms, which
// the faces' join cannot make one face (mitcad#5549, mitcad#5557).
//
// A block 40 x 40 x 15 whose top falls to its +x side through a 45-degree
// chamfer (z = 25 - x from x = 10 to x = 20), a vertical hole of radius 3.5
// at x = 11.75 across the chamfer's top edge. The hole's rim on the chamfer
// runs from -120 to 120 degrees round the axis (0 towards +x), a chain of
// two edges split at the wall's seam, open, ending at corners on the
// chamfer's top edge. Its section (the angle between the faces' normals) is
// 135 degrees at 0 and narrows to 111 at +-60 and 69 at the ends, past a
// third of a turn at +-45. The rim rounded with 0.5: the walk starts at the
// spine's start, ends its piece where the contact on the wall reaches the
// seam and walks the next one on the same two faces past it.

#include <cmath>
#include <utility>

#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kHoleX  = 11.75;
constexpr double kHoleR  = 3.5;
constexpr double kRadius = 0.5;

// The block with the hole, the hole's seam at `degrees` round its axis
// (0 towards +x).
TopoDS_Shape holed_block(double degrees) {
  BRepBuilderAPI_MakePolygon profile;
  profile.Add(gp_Pnt(-20, -20, 0));
  profile.Add(gp_Pnt(20, -20, 0));
  profile.Add(gp_Pnt(20, -20, 5));
  profile.Add(gp_Pnt(10, -20, 15));
  profile.Add(gp_Pnt(-20, -20, 15));
  profile.Close();
  const TopoDS_Shape block = BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(profile.Wire(), true).Face(),
                                                   gp_Vec(0, 40, 0))
                               .Shape();
  const double       a = degrees * test::kPi / 180.0;
  const TopoDS_Shape hole =
    BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(kHoleX, 0, -1), gp_Dir(0, 0, 1), gp_Dir(std::cos(a), std::sin(a), 0)),
                             kHoleR, 17)
      .Shape();
  return BRepAlgoAPI_Cut(block, hole).Shape();
}

// The edges of the hole's rim on the chamfer.
std::vector<TopoDS_Edge> rim_on_the_chamfer(const TopoDS_Shape& body) {
  return port::edges_where(body, [](const gp_Pnt& m) {
    return std::abs(std::hypot(m.X() - kHoleX, m.Y()) - kHoleR) < 1e-6 && std::abs(m.X() + m.Z() - 25.0) < 1e-6;
  });
}

struct Piece {
  TopoDS_Face                     face;
  occ::handle<Geom_BSplineSurface> surface;
};

// The rounding's pieces: the faces on B-spline surfaces (the block has
// planes and the hole's cylinder only).
std::vector<Piece> pieces_of(const TopoDS_Shape& rounded) {
  std::vector<Piece>                                            pieces;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
  TopExp::MapShapes(rounded, TopAbs_FACE, faces);
  for (int i = 1; i <= faces.Extent(); ++i) {
    const TopoDS_Face&                     face = TopoDS::Face(faces(i));
    const occ::handle<Geom_BSplineSurface> s    = occ::down_cast<Geom_BSplineSurface>(BRep_Tool::Surface(face));
    if (!s.IsNull()) {
      pieces.push_back({face, s});
    }
  }
  return pieces;
}

// Whether two faces share an edge.
bool share_an_edge(const TopoDS_Face& a, const TopoDS_Face& b) {
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> edges;
  TopExp::MapShapes(a, TopAbs_EDGE, edges);
  for (TopExp_Explorer e(b, TopAbs_EDGE); e.More(); e.Next()) {
    if (edges.Contains(e.Current())) {
      return true;
    }
  }
  return false;
}

// Whether the surface has the quasi-angular sections across: rational, of
// degree 6 and 7 poles in u.
bool quasi_angular(const occ::handle<Geom_BSplineSurface>& s) {
  return s->IsURational() && s->UDegree() == 6 && s->NbUPoles() == 7;
}

// How far apart two pieces that meet at a section are along it, at like
// parameters across (the end sections of each whose contacts coincide);
// a negative value when no end sections meet.
double joint_gap(const occ::handle<Geom_BSplineSurface>& a, const occ::handle<Geom_BSplineSurface>& b) {
  double au0 = 0, au1 = 0, av0 = 0, av1 = 0, bu0 = 0, bu1 = 0, bv0 = 0, bv1 = 0;
  a->Bounds(au0, au1, av0, av1);
  b->Bounds(bu0, bu1, bv0, bv1);
  double best = -1.0;
  for (const double va : {av0, av1}) {
    for (const double vb : {bv0, bv1}) {
      if (a->Value(au0, va).Distance(b->Value(bu0, vb)) > 1e-4 ||
          a->Value(au1, va).Distance(b->Value(bu1, vb)) > 1e-4) {
        continue;
      }
      double gap = 0.0;
      for (int k = 0; k <= 20; ++k) {
        const double t = k / 20.0;
        gap = std::max(gap, a->Value(au0 + t * (au1 - au0), va).Distance(b->Value(bu0 + t * (bu1 - bu0), vb)));
      }
      best = best < 0.0 ? gap : std::min(best, gap);
    }
  }
  return best;
}

// The rim rounded with the seam at `degrees`; a null shape when it fails.
TopoDS_Shape rim_rounded(double degrees, std::size_t rim_edges) {
  const TopoDS_Shape             body = holed_block(degrees);
  const std::vector<TopoDS_Edge> rim  = rim_on_the_chamfer(body);
  CHECK(rim.size() == rim_edges);
  if (rim.empty()) {
    return TopoDS_Shape();
  }
  // One edge: the fillet takes the rest of the tangent chain with it.
  const TopoDS_Shape rounded = port::rounded(body, {rim.front()}, kRadius);
  CHECK(port::valid(rounded));
  return rounded;
}

// The rounding's pieces that meet at the seam (the pair of pieces sharing
// an edge); empty when there is none.
std::vector<std::pair<Piece, Piece>> pieces_at_a_seam(const TopoDS_Shape& rounded) {
  const std::vector<Piece>             pieces = pieces_of(rounded);
  std::vector<std::pair<Piece, Piece>> pairs;
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    for (std::size_t j = i + 1; j < pieces.size(); ++j) {
      if (share_an_edge(pieces[i].face, pieces[j].face)) {
        pairs.emplace_back(pieces[i], pieces[j]);
      }
    }
  }
  return pairs;
}

// How the two pieces at the seam at `degrees` meet.
enum class AtTheSeam { failed, one_form, two_forms };

// The pieces at the seam: both quasi-angular across (degree 6, 7 poles)
// and their joint along the section within 1e-6 at like parameters, or one
// of them with the rational sections (degree 2, 3 poles) and the other
// quasi-angular.
AtTheSeam pieces_meeting_at_the_seam(double degrees) {
  const TopoDS_Shape rounded = rim_rounded(degrees, 2);
  if (!port::valid(rounded)) {
    std::fprintf(stderr, "seam at %g degrees: no valid rounding\n", degrees);
    return AtTheSeam::failed;
  }
  const std::vector<std::pair<Piece, Piece>> pairs = pieces_at_a_seam(rounded);
  CHECK(pairs.size() == 1);
  if (pairs.size() != 1) {
    return AtTheSeam::failed;
  }
  const occ::handle<Geom_BSplineSurface>& a = pairs.front().first.surface;
  const occ::handle<Geom_BSplineSurface>& b = pairs.front().second.surface;
  const double                            gap = joint_gap(a, b);
  std::fprintf(stderr, "seam at %g degrees: pieces of degrees %d and %d, %d and %d poles across, joint %.3g mm\n",
               degrees, a->UDegree(), b->UDegree(), a->NbUPoles(), b->NbUPoles(), gap);
  if (quasi_angular(a) && quasi_angular(b) && gap >= 0.0 && gap <= 1e-6) {
    return AtTheSeam::one_form;
  }
  const bool rational_a = a->IsURational() && a->UDegree() == 2 && a->NbUPoles() == 3;
  const bool rational_b = b->IsURational() && b->UDegree() == 2 && b->NbUPoles() == 3;
  CHECK((rational_a && quasi_angular(b)) || (quasi_angular(a) && rational_b));
  return AtTheSeam::two_forms;
}

// The walk starts at the spine's start, at one end of the rim: of the
// seams at 60 and -60 degrees, it crosses one from the piece with the
// widest section (quasi-angular) into a piece whose sections are all under
// a third of a turn, and the other from such a piece (rational, walked
// first) into the piece with the widest section. In the first order the
// piece past the seam takes the quasi-angular sections of the piece before:
// one form across, the joint within 1e-6. The other order is left as it
// was: two forms (the piece before is built first). Without the patch both
// seams give two forms.
void test_piece_past_the_seam_takes_the_quasi_angular_sections() {
  const AtTheSeam plus  = pieces_meeting_at_the_seam(60.0);
  const AtTheSeam minus = pieces_meeting_at_the_seam(-60.0);
  CHECK(plus != AtTheSeam::failed && minus != AtTheSeam::failed);
  CHECK((plus == AtTheSeam::one_form) != (minus == AtTheSeam::one_form));
  CHECK(plus == AtTheSeam::two_forms || minus == AtTheSeam::two_forms);
}

// The seam at 180 degrees, on the top's arc, is never crossed: one piece,
// quasi-angular, with and without the patch.
void test_seam_not_crossed_one_piece() {
  const TopoDS_Shape rounded = rim_rounded(180.0, 1);
  if (!port::valid(rounded)) {
    return;
  }
  const std::vector<Piece> pieces = pieces_of(rounded);
  CHECK(pieces.size() == 1);
  for (const Piece& piece : pieces) {
    CHECK(quasi_angular(piece.surface));
  }
}

} // namespace

MITCAD_PORT_TEST("5549", test_piece_past_the_seam_takes_the_quasi_angular_sections);
MITCAD_PORT_TEST("5549", test_seam_not_crossed_one_piece);
