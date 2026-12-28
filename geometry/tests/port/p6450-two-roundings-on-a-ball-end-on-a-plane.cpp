// SPDX-License-Identifier: MIT
// Port patch 6450 (mitcad#6450): port patch 5873's corner where the face the
// two roundings share is curved. A ball's top is crossed by the plane z = 0
// between two leaning walls that both hold the y axis: above the plane a
// pocket's wall, its rim with the ball convex, below it a boss's wall, its
// rim concave. The rims meet at the origin at an angle. Both roundings end
// on the plane, which grows out to both and meets the ball in an arc between
// their contacts.
//
// Before the patch only a plane was taken for the shared face, and the two
// roundings were joined by a patch filling the corner, whose edges lay up to
// tenths of a millimetre off it. The wanted volume is made apart: each
// rounding alone on a body without the crossing, cut by the plane.
//
// The plane's own edges can then be rounded in a second fillet. Between the
// two first roundings it narrows to a tip, a convex chain on its one side, a
// concave one on the other: the convex chain first, then the concave one on
// its result, which ends in a point where the two roundings it runs between
// come tangent. That walk was refused a few thousandths of a millimetre short
// of the point.
//
// Port patch 6582 (mitcad#6582): on the bodies with equal radii but the one
// tilted sideways the tip's own edge, the ball's between the two first
// roundings, is shorter than the second rounding is wide (0.54 mm on the
// upright walls). The convex chain then leaves the plane at the tip before it
// has come to the ball, and its end was not found; the earlier rounding now
// cuts its last two pieces. With one wall leaning the concave chain also
// stopped an edge short of its point, at an edge along which its faces close
// from 3.6 degrees to none. With two radii the boss's rounding reaches past
// the pocket's: the convex chain ends where it meets the ball, cut by the
// pocket's rounding and the ball, and the result was not valid.
//
// Port patch 6797 (mitcad#6797): the plane's edges the other way round, the
// concave chain first, started from each of its edges, and then the convex
// one on its result. The concave rounding is cut at the tip by the boss's
// rounding run on and by the ball; the convex one ends where its ball has
// become the pocket rounding's own, or, with two radii, fades out at the
// point the two chains share.
//
// Port patch 6855 (mitcad#6855): both of the plane's chains in one fillet,
// added either way round. They end at one tip, where each needs the other's
// result, and one computation refused them as overlapping. The convex one now
// comes first, whichever was added first, and the concave one on its result.

#include <cmath>
#include <cstdio>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepPrimAPI_MakeSphere.hxx>
#include <ShapeUpgrade_UnifySameDomain.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <gp_Vec.hxx>

#include "port_test.hpp"

namespace {

constexpr double kBall = 60.0;

// The profile (x, z), extruded from y = -50 to y = 50.
TopoDS_Shape wedge(const std::vector<gp_Pnt>& profile) {
  BRepBuilderAPI_MakePolygon wire;
  for (const gp_Pnt& p : profile) {
    wire.Add(gp_Pnt(p.X(), -50.0, p.Z()));
  }
  wire.Close();
  return BRepPrimAPI_MakePrism(BRepBuilderAPI_MakeFace(wire.Wire()).Face(), gp_Vec(0.0, 100.0, 0.0)).Shape();
}

struct Case {
  const char* name;
  double      nx, ny;          // the ball's normal at the origin: (nx, ny, 1)
  double      wall, side;      // the pocket's wall is x = wall z, the boss's x = side z
  double      convex, concave; // the radii
  bool        floor;           // the plane's edges rounded too, in a second fillet (by `convex`)
  double      floor_volume;    // the body's volume then, as the OCCT lab built it
  double      turned_volume;   // the same with the plane's concave chain rounded first
  int         taken;           // the concave chain's edges that the convex one's rounding takes away
};

struct Bodies {
  gp_Pnt       centre;
  TopoDS_Shape crossed; // the body with both rims
  TopoDS_Shape pocket;  // the pocket's wall alone, going on below z = 0
  TopoDS_Shape boss;    // the boss's wall alone, going on above z = 0
};

Bodies bodies_of(const Case& c) {
  const double scale = kBall / std::sqrt(c.nx * c.nx + c.ny * c.ny + 1.0);
  Bodies made;
  made.centre             = gp_Pnt(-scale * c.nx, -scale * c.ny, -scale);
  const TopoDS_Shape ball = BRepPrimAPI_MakeSphere(made.centre, kBall).Shape();
  const TopoDS_Shape box  = BRepPrimAPI_MakeBox(gp_Pnt(-20, -20, -40), gp_Pnt(30, 20, 40)).Shape();
  const TopoDS_Shape top  = BRepAlgoAPI_Common(ball, box).Shape();
  const TopoDS_Shape cavity =
      wedge({gp_Pnt(0, 0, 0), gp_Pnt(60.0 * c.wall, 0, 60), gp_Pnt(-60, 0, 60), gp_Pnt(-60, 0, 0)});
  const TopoDS_Shape block =
      wedge({gp_Pnt(0, 0, 0), gp_Pnt(-60, 0, 0), gp_Pnt(-60, 0, -60), gp_Pnt(-60.0 * c.side, 0, -60)});
  const TopoDS_Shape standing = BRepAlgoAPI_Common(block, box).Shape();
  const TopoDS_Shape cut      = BRepAlgoAPI_Cut(top, cavity).Shape();
  ShapeUpgrade_UnifySameDomain unify(BRepAlgoAPI_Fuse(cut, standing).Shape(), true, true, false);
  unify.Build();
  TopExp_Explorer solid(unify.Shape(), TopAbs_SOLID);
  made.crossed = solid.More() ? solid.Current() : TopoDS_Shape();
  const auto left_of = [](double lean) {
    return wedge({gp_Pnt(-60.0 * lean, 0, -60), gp_Pnt(60.0 * lean, 0, 60), gp_Pnt(-80, 0, 60), gp_Pnt(-80, 0, -60)});
  };
  made.pocket = BRepAlgoAPI_Cut(top, left_of(c.wall)).Shape();
  made.boss   = BRepAlgoAPI_Fuse(top, BRepAlgoAPI_Common(left_of(c.side), box).Shape()).Shape();
  return made;
}

// The body's edges between the ball and the wall x = `lean` z, on the side
// `up` of z = 0 (0: anywhere).
std::vector<TopoDS_Edge> rims(const TopoDS_Shape& body, const gp_Pnt& centre, double lean, double up) {
  return port::edges_where(body, [&](const gp_Pnt& m) {
    return std::abs(m.Distance(centre) - kBall) < 1e-5 && std::abs(m.X() - lean * m.Z()) < 1e-5 && m.Z() * up >= 0.0;
  });
}

TopoDS_Shape rounded(const TopoDS_Shape& body, const TopoDS_Edge& edge, double radius, const char* name) {
  BRepFilletAPI_MakeFillet fillet(body);
  fillet.Add(radius, edge);
  return port::built(fillet, name);
}

// The edge in the plane z = 0, off the box's walls, whose middle lies at the
// smallest y times `side`; null where there is none.
TopoDS_Edge floor_edge(const TopoDS_Shape& body, double side) {
  TopoDS_Edge best;
  double      least = 0.0;
  for (TopExp_Explorer ex(body, TopAbs_EDGE); ex.More(); ex.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(ex.Current());
    if (BRep_Tool::Degenerated(edge)) {
      continue;
    }
    const BRepAdaptor_Curve curve(edge);
    const auto              at = [&](double t) {
      return curve.Value(curve.FirstParameter() + t * (curve.LastParameter() - curve.FirstParameter()));
    };
    bool on = true;
    for (const double t : {0.05, 0.5, 0.95}) {
      const gp_Pnt p = at(t);
      on = on && std::abs(p.Z()) < 1e-4 && p.X() > -19.9 && std::abs(p.Y()) < 19.9;
    }
    if (on && (best.IsNull() || at(0.5).Y() * side < least)) {
      best  = edge;
      least = at(0.5).Y() * side;
    }
  }
  return best;
}

// The second fillet on `body`, both rims rounded: the plane's convex chain
// (the boss's, y < 0), then its concave one.
void check_floor(const TopoDS_Shape& body, double radius, double want) {
  const TopoDS_Edge convex = floor_edge(body, 1.0);
  CHECK(!convex.IsNull());
  if (convex.IsNull()) {
    return;
  }
  const TopoDS_Shape first = rounded(body, convex, radius, "the plane's convex chain");
  CHECK(port::valid(first));
  if (first.IsNull()) {
    return;
  }
  const TopoDS_Edge concave = floor_edge(first, -1.0);
  CHECK(!concave.IsNull());
  if (concave.IsNull()) {
    return;
  }
  const TopoDS_Shape second = rounded(first, concave, radius, "the plane's concave chain");
  CHECK(port::valid(second));
  if (second.IsNull()) {
    return;
  }
  const double volume = port::volume_of(second);
  std::printf("the plane's edges: volume %.3f, off %.2e\n", volume, volume - want);
  CHECK(std::abs(volume - want) < 0.02);
  CHECK(port::count_of(second, TopAbs_SHELL) == 1);
  CHECK(port::count_of(second, TopAbs_SOLID) == 1);
  // (The rounding's own end moved to the point: micrometres, no patch.)
  CHECK(port::max_tolerance(second) < 0.02);
}

// The second and the third fillet the other way round (mitcad#6797): the
// plane's concave chain first, started from each of its edges in turn, then
// the convex one on its result.
void check_floor_turned(const TopoDS_Shape& body, double radius, double want) {
  const TopoDS_Edge concave = floor_edge(body, -1.0);
  CHECK(!concave.IsNull());
  if (concave.IsNull()) {
    return;
  }
  std::vector<TopoDS_Edge> chain;
  {
    BRepFilletAPI_MakeFillet whole(body);
    whole.Add(radius, concave);
    for (int i = 1; whole.NbContours() == 1 && i <= whole.NbEdges(1); i++) {
      chain.push_back(whole.Edge(1, i));
    }
  }
  CHECK(!chain.empty());
  for (const TopoDS_Edge& start : chain) {
    const TopoDS_Shape first = rounded(body, start, radius, "the plane's concave chain, before the convex one");
    CHECK(port::valid(first));
    if (first.IsNull()) {
      continue;
    }
    const TopoDS_Edge convex = floor_edge(first, 1.0);
    CHECK(!convex.IsNull());
    if (convex.IsNull()) {
      continue;
    }
    const TopoDS_Shape second = rounded(first, convex, radius, "the plane's convex chain, after the concave one");
    CHECK(port::valid(second));
    if (second.IsNull()) {
      continue;
    }
    const double volume = port::volume_of(second);
    std::printf("the plane's edges, the concave chain first: volume %.3f, off %.2e, tolerance %.4f\n", volume,
                volume - want, port::max_tolerance(second));
    CHECK(std::abs(volume - want) < 0.02);
    CHECK(port::count_of(second, TopAbs_SHELL) == 1);
    CHECK(port::count_of(second, TopAbs_SOLID) == 1);
    CHECK(port::max_tolerance(second) < 0.02);
  }
}

// The images of `shape`, a face, edge or vertex of the fillet's body, and the
// faces generated from it, among `faces`, the result's.
void tick(BRepFilletAPI_MakeFillet& fillet, const TopoDS_Shape& shape,
          NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>& faces) {
  for (NCollection_List<TopoDS_Shape>::Iterator it(fillet.Generated(shape)); it.More(); it.Next()) {
    faces.Remove(it.Value());
  }
  if (shape.ShapeType() != TopAbs_FACE) {
    return;
  }
  bool any = false;
  for (NCollection_List<TopoDS_Shape>::Iterator it(fillet.Modified(shape)); it.More(); it.Next()) {
    any = true;
    faces.Remove(it.Value());
  }
  if (!any && !fillet.IsDeleted(shape)) {
    CHECK(faces.Contains(shape));
    faces.Remove(shape);
  }
}

// Both of the plane's chains in one fillet (mitcad#6855), the convex or the
// concave one added first: the volume of the convex one first and the concave
// one in the next fillet, and a history that tells where every face is from.
void check_floor_at_once(const TopoDS_Shape& body, double radius, double want, int taken) {
  const TopoDS_Edge convex  = floor_edge(body, 1.0);
  const TopoDS_Edge concave = floor_edge(body, -1.0);
  CHECK(!convex.IsNull() && !concave.IsNull());
  if (convex.IsNull() || concave.IsNull()) {
    return;
  }
  // (Left to the caller, the pair is reported as overlapping, as before the
  // patch.)
  {
    BRepFilletAPI_MakeFillet reported(body);
    reported.BuildTipChains(false);
    reported.Add(radius, convex);
    reported.Add(radius, concave);
    CHECK(port::built(reported, "both of the plane's chains, the pair left to the caller").IsNull());
    CHECK(reported.Failure() == ChFi3d_Builder::Failure_Overlap);
  }
  double volumes[2] = {0.0, 0.0};
  for (const int turned : {0, 1}) {
    BRepFilletAPI_MakeFillet fillet(body);
    fillet.Add(radius, turned == 0 ? convex : concave);
    fillet.Add(radius, turned == 0 ? concave : convex);
    CHECK(fillet.NbContours() == 2);
    std::vector<TopoDS_Edge> asked;
    for (int ic = 1; ic <= fillet.NbContours(); ic++) {
      for (int ie = 1; ie <= fillet.NbEdges(ic); ie++) {
        asked.push_back(fillet.Edge(ic, ie));
      }
    }
    const TopoDS_Shape made = port::built(fillet, "both of the plane's chains");
    CHECK(port::valid(made));
    if (made.IsNull()) {
      continue;
    }
    volumes[turned] = port::volume_of(made);
    std::printf("the plane's edges in one fillet, the %s chain added first: volume %.3f, off %.2e, tolerance %.4f\n",
                turned == 0 ? "convex" : "concave", volumes[turned], volumes[turned] - want, port::max_tolerance(made));
    CHECK(std::abs(volumes[turned] - want) < 0.02);
    CHECK(port::count_of(made, TopAbs_SHELL) == 1);
    CHECK(port::count_of(made, TopAbs_SOLID) == 1);
    CHECK(port::max_tolerance(made) < 0.02);
    CHECK(!fillet.Generated(convex).IsEmpty());
    CHECK(!fillet.Generated(concave).IsEmpty());
    // (One rounding along several edges of a contour is told from each. With
    // two radii the concave chain's edge at the tip, 0.27 mm of the ball's,
    // goes under the convex chain's rounding: none runs along it.)
    int untold = 0;
    for (const TopoDS_Edge& edge : asked) {
      if (fillet.Generated(edge).IsEmpty()) {
        untold++;
        CHECK(fillet.IsDeleted(edge));
      }
    }
    CHECK(untold == taken);
    NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> faces;
    for (TopExp_Explorer ex(made, TopAbs_FACE); ex.More(); ex.Next()) {
      faces.Add(ex.Current());
    }
    NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> given;
    TopExp::MapShapes(body, given);
    for (int i = 1; i <= given.Extent(); i++) {
      if (given(i).ShapeType() == TopAbs_FACE || given(i).ShapeType() == TopAbs_EDGE ||
          given(i).ShapeType() == TopAbs_VERTEX) {
        tick(fillet, given(i), faces);
      }
    }
    CHECK(faces.IsEmpty());
  }
  CHECK(std::abs(volumes[0] - volumes[1]) < 1e-4);
}

void check_case(const Case& c) {
  const Bodies body = bodies_of(c);
  CHECK(port::valid(body.crossed));
  const std::vector<TopoDS_Edge> convex  = rims(body.crossed, body.centre, c.wall, 1.0);
  const std::vector<TopoDS_Edge> concave = rims(body.crossed, body.centre, c.side, -1.0);
  const std::vector<TopoDS_Edge> along1  = rims(body.pocket, body.centre, c.wall, 0.0);
  const std::vector<TopoDS_Edge> along2  = rims(body.boss, body.centre, c.side, 0.0);
  CHECK(convex.size() == 1 && concave.size() == 1 && along1.size() == 1 && along2.size() == 1);
  if (convex.size() != 1 || concave.size() != 1 || along1.size() != 1 || along2.size() != 1) {
    return;
  }
  // What each rounding takes away above the plane and adds below it.
  const TopoDS_Shape alone1 = rounded(body.pocket, along1.front(), c.convex, "the pocket's rim alone");
  const TopoDS_Shape alone2 = rounded(body.boss, along2.front(), c.concave, "the boss's rim alone");
  if (alone1.IsNull() || alone2.IsNull()) {
    return;
  }
  const TopoDS_Shape above = BRepPrimAPI_MakeBox(gp_Pnt(-80, -80, 0), gp_Pnt(80, 80, 80)).Shape();
  const TopoDS_Shape below = BRepPrimAPI_MakeBox(gp_Pnt(-80, -80, -80), gp_Pnt(80, 80, 0)).Shape();
  const TopoDS_Shape taken = BRepAlgoAPI_Common(BRepAlgoAPI_Cut(body.pocket, alone1).Shape(), above).Shape();
  const TopoDS_Shape added = BRepAlgoAPI_Common(BRepAlgoAPI_Cut(alone2, body.boss).Shape(), below).Shape();
  const double       want  = port::volume_of(body.crossed) - port::volume_of(taken) + port::volume_of(added);
  const int          faces = port::count_of(body.crossed, TopAbs_FACE);
  for (const bool turned : {false, true}) {
    BRepFilletAPI_MakeFillet fillet(body.crossed);
    if (turned) {
      fillet.Add(c.concave, concave.front());
    }
    fillet.Add(c.convex, convex.front());
    if (!turned) {
      fillet.Add(c.concave, concave.front());
    }
    const TopoDS_Shape made = port::built(fillet, c.name);
    CHECK(port::valid(made));
    if (made.IsNull()) {
      continue;
    }
    const double off = port::volume_of(made) - want;
    std::printf("%s, edges %s: %d faces, volume off %.2e\n", c.name, turned ? "turned" : "as they are",
                port::count_of(made, TopAbs_FACE), off);
    CHECK(std::abs(off) < 0.02);
    // (One face for each rounding, no patch between them.)
    CHECK(port::count_of(made, TopAbs_FACE) == faces + 2);
    CHECK(port::count_of(made, TopAbs_SHELL) == 1);
    if (c.floor) {
      check_floor(made, c.convex, c.floor_volume);
      // (Once: both ways round the rims' fillet gives the same body.)
      if (!turned) {
        check_floor_turned(made, c.convex, c.turned_volume);
        check_floor_at_once(made, c.convex, c.floor_volume, c.taken);
      }
    }
  }
}

const Case kCases[] = {{"upright walls", 0.0, -0.5, 0.0, 0.0, 4.0, 4.0, true, 74276.28, 74276.37, 0},
                       {"one wall leaning", 0.1, -0.5, 0.3, 0.0, 4.0, 4.0, true, 72021.01, 72021.07, 0},
                       {"two radii", 0.1, -0.6, 0.25, -0.35, 3.0, 5.0, true, 71706.37, 71706.42, 1}};

void test_two_roundings_on_a_ball_end_on_a_plane() {
  for (const Case& c : kCases) {
    check_case(c);
  }
}

} // namespace

MITCAD_PORT_TEST("6450", test_two_roundings_on_a_ball_end_on_a_plane);
