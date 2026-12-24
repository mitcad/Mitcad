// SPDX-License-Identifier: MIT
// Port patch 6132: an open edge that lies whole within the vertex at both
// its ends stays in the outline of a face the boolean splits
// (BOPAlgo_WireSplitter), and a wire with such an edge is explored to its
// end whichever edge it lists first (BRepTools_WireExplorer).
//
// The face, built from scratch on a plane and on a cylinder: a rectangle
// 60 x 30 whose corner (0, 0) has an edge 0.002 long along the bottom, from
// the corner's vertex (tolerance 0.003) to the same vertex, as a closed chain
// of roundings leaves where it comes back to its start. The edge leads on to
// the bottom edge's start, lies folded back on the bottom edge, or is
// folded the other way round. The boolean's face builder gets the face's
// edges alone, with a notch's section from the top, with a closed section
// inside the face (a window) and with a section from the corner itself, in
// every order: every piece is there and every edge of the outline is used
// once. Before, the splitter took the short edge for a loop of its own and
// the outline went on without it.
//
// The body of the reported case: a block with walls leaning in by 10
// degrees, a drafted pocket with rounded corners and its whole floor
// rounded, cut on each side by a half-round notch, a touching half cylinder
// and a window. Before, the cuts through the wall where the floor's
// roundings close left nothing of the body.
//
// Such an edge is left out of every face (BOPAlgo_Builder) where it lies
// inside one, or where a face it bounds has no width left: tools with a face
// in the wall's own plane (the wall swept, a larger block), a box whose side
// makes the strip's two long edges one, and the wedge of port test 3818, its
// strips and two of its roundings removed.

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <vector>

#include <BOPAlgo_BuilderFace.hxx>
#include <BOPAlgo_RemoveFeatures.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Common.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepAlgoAPI_Fuse.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepLib.hxx>
#include <BRepLib_MakeEdge.hxx>
#include <BRepOffsetAPI_DraftAngle.hxx>
#include <BRepPrimAPI_MakeBox.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepPrimAPI_MakePrism.hxx>
#include <BRepTools_History.hxx>
#include <BRepTools_WireExplorer.hxx>
#include <BRep_Builder.hxx>
#include <Bnd_Box.hxx>
#include <GC_MakeSegment.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_Circle.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Plane.hxx>
#include <IntTools_Context.hxx>
#include <Message_ProgressRange.hxx>
#include <Message_ProgressScope.hxx>
#include <NCollection_List.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_Vec2d.hxx>

#include "port_test.hpp"

namespace {

constexpr double kLength = 60.0;
constexpr double kHeight = 30.0;
// The short edge and the tolerance of the vertex at both its ends.
constexpr double kShort = 0.002;
constexpr double kVertexTolerance = 0.003;
constexpr double kCylinderRadius = 40.0;

// Where the short edge runs, the outline going round counterclockwise.
enum class Hairline {
  Between,      // from the left edge's end to the bottom edge's start
  FoldedOut,    // out along the bottom edge, which starts at the corner
  FoldedBack,   // back to the corner along the bottom edge
};

// What cuts the face.
enum class Section { None, Notch, Window, FromTheCorner };

struct Given {
  TopoDS_Face face;
  TopoDS_Wire wire;
  std::vector<TopoDS_Shape> outline;
  std::vector<TopoDS_Shape> sections; // each once, forward
};

struct Point {
  TopoDS_Vertex vertex;
  gp_Pnt2d at; // in millimetres along the face
};

class Maker {
public:
  explicit Maker(bool cylinder) : cylinder_(cylinder) {
    if (cylinder) {
      surface_ = new Geom_CylindricalSurface(gp_Ax3(), kCylinderRadius);
    } else {
      surface_ = new Geom_Plane(gp_Ax3());
    }
  }
  const occ::handle<Geom_Surface>& surface() const { return surface_; }
  gp_Pnt2d uv(const gp_Pnt2d& at) const {
    return cylinder_ ? gp_Pnt2d(at.X() / kCylinderRadius, at.Y()) : at;
  }
  Point point(double x, double y, double tolerance = 1e-7) const {
    const gp_Pnt2d at(x, y);
    const gp_Pnt2d on = uv(at);
    TopoDS_Vertex vertex;
    BRep_Builder().MakeVertex(vertex, surface_->Value(on.X(), on.Y()), tolerance);
    return {vertex, at};
  }
  TopoDS_Edge edge(const Point& a, const Point& b) const {
    const gp_Vec2d along(uv(a.at), uv(b.at));
    const occ::handle<Geom2d_Curve> line(new Geom2d_Line(uv(a.at), gp_Dir2d(along)));
    BRepLib_MakeEdge maker(line, surface_, a.vertex, b.vertex, 0.0, along.Magnitude());
    CHECK(maker.IsDone());
    if (!maker.IsDone()) {
      return TopoDS_Edge();
    }
    const TopoDS_Edge made = maker.Edge();
    BRepLib::BuildCurves3d(made);
    return made;
  }

private:
  bool cylinder_;
  occ::handle<Geom_Surface> surface_;
};

Given outlined(bool cylinder, Hairline hairline, Section section) {
  const Maker make(cylinder);
  const Point corner = make.point(0.0, 0.0, kVertexTolerance);
  const Point out{corner.vertex, gp_Pnt2d(kShort, 0.0)};
  const Point right = make.point(kLength, 0.0);
  const Point top_right = make.point(kLength, kHeight);
  const Point top_left = make.point(0.0, kHeight);
  const Point& start = hairline == Hairline::FoldedBack ? out : corner;
  const Point& end = hairline == Hairline::FoldedBack ? corner : out;
  const Point& bottom = hairline == Hairline::Between ? out : corner;

  Given given;
  given.outline.push_back(make.edge(bottom, right));
  if (section == Section::FromTheCorner) {
    const Point middle = make.point(kLength, 0.5 * kHeight);
    given.outline.push_back(make.edge(right, middle));
    given.outline.push_back(make.edge(middle, top_right));
    given.sections.push_back(make.edge(corner, middle));
  } else {
    given.outline.push_back(make.edge(right, top_right));
  }
  if (section == Section::Notch) {
    const Point a = make.point(35.0, kHeight);
    const Point b = make.point(35.0, 20.0);
    const Point c = make.point(25.0, 20.0);
    const Point d = make.point(25.0, kHeight);
    given.outline.push_back(make.edge(top_right, a));
    given.outline.push_back(make.edge(a, d));
    given.outline.push_back(make.edge(d, top_left));
    given.sections = {make.edge(a, b), make.edge(b, c), make.edge(c, d)};
  } else {
    given.outline.push_back(make.edge(top_right, top_left));
  }
  if (section == Section::Window) {
    const Point a = make.point(25.0, 10.0);
    const Point b = make.point(35.0, 10.0);
    const Point c = make.point(35.0, 20.0);
    const Point d = make.point(25.0, 20.0);
    given.sections = {make.edge(a, b), make.edge(b, c), make.edge(c, d), make.edge(d, a)};
  }
  given.outline.push_back(make.edge(top_left, corner));
  given.outline.push_back(make.edge(start, end));

  BRep_Builder builder;
  builder.MakeWire(given.wire);
  for (const TopoDS_Shape& edge : given.outline) {
    builder.Add(given.wire, edge);
  }
  given.wire.Closed(true);
  builder.MakeFace(given.face, make.surface(), 1e-7);
  builder.Add(given.face, given.wire);
  return given;
}

int times_used(const TopoDS_Shape& edge, const NCollection_List<TopoDS_Shape>& faces) {
  int count = 0;
  for (NCollection_List<TopoDS_Shape>::Iterator f(faces); f.More(); f.Next()) {
    for (TopExp_Explorer e(f.Value(), TopAbs_EDGE); e.More(); e.Next()) {
      count += e.Current().IsSame(edge) ? 1 : 0;
    }
  }
  return count;
}

// The face builder on the outline and the sections (in both orientations),
// each edge first once.
void check_split(bool cylinder, Hairline hairline, Section section) {
  const Given given = outlined(cylinder, hairline, section);
  std::vector<TopoDS_Shape> edges = given.outline;
  for (const TopoDS_Shape& edge : given.sections) {
    edges.push_back(edge.Oriented(TopAbs_FORWARD));
    edges.push_back(edge.Oriented(TopAbs_REVERSED));
  }
  const int pieces = section == Section::None ? 1 : 2;
  int wrong = 0;
  for (std::size_t first = 0; first < edges.size(); ++first) {
    NCollection_List<TopoDS_Shape> list;
    for (std::size_t k = 0; k < edges.size(); ++k) {
      list.Append(edges[(first + k) % edges.size()]);
    }
    BOPAlgo_BuilderFace builder;
    builder.SetFace(given.face);
    builder.SetShapes(list);
    const occ::handle<IntTools_Context> context = new IntTools_Context;
    builder.SetContext(context);
    builder.Perform();
    double area = 0.0;
    for (NCollection_List<TopoDS_Shape>::Iterator it(builder.Areas()); it.More(); it.Next()) {
      area += port::area_of(it.Value());
    }
    int lost = 0;
    for (const TopoDS_Shape& edge : given.outline) {
      lost += times_used(edge, builder.Areas()) == 1 ? 0 : 1;
    }
    for (const TopoDS_Shape& edge : given.sections) {
      lost += times_used(edge, builder.Areas()) == 2 ? 0 : 1;
    }
    // (The short edge's step on the outline is at most 0.002 x 30.)
    const bool right = !builder.HasErrors() && builder.Areas().Extent() == pieces && lost == 0 &&
                       std::abs(area - kLength * kHeight) <= 0.1;
    if (!right) {
      std::fprintf(stderr, "  %s, hairline %d, section %d, edge %zu first: %d faces of %d, area %.6f, %d edges not used as they should be\n",
                   cylinder ? "cylinder" : "plane", static_cast<int>(hairline), static_cast<int>(section), first,
                   builder.Areas().Extent(), pieces, area, lost);
      ++wrong;
    }
  }
  CHECK(wrong == 0);
}

void check_splits(Section section) {
  for (const bool cylinder : {false, true}) {
    for (const Hairline hairline : {Hairline::Between, Hairline::FoldedOut, Hairline::FoldedBack}) {
      check_split(cylinder, hairline, section);
    }
  }
}

void test_outline_with_a_hairline_rebuilt() { check_splits(Section::None); }
void test_outline_with_a_hairline_cut_by_a_notch() { check_splits(Section::Notch); }
void test_outline_with_a_hairline_cut_by_a_window() { check_splits(Section::Window); }
void test_outline_cut_from_the_hairlines_own_vertex() { check_splits(Section::FromTheCorner); }

// The wire explorer visits every edge, whichever the wire lists first, the
// face forward and reversed.
void test_wire_with_a_hairline_explored_whole() {
  for (const bool cylinder : {false, true}) {
    for (const Hairline hairline : {Hairline::Between, Hairline::FoldedOut, Hairline::FoldedBack}) {
      const Given given = outlined(cylinder, hairline, Section::None);
      const std::size_t n = given.outline.size();
      for (std::size_t first = 0; first < n; ++first) {
        BRep_Builder builder;
        TopoDS_Wire wire;
        builder.MakeWire(wire);
        for (std::size_t k = 0; k < n; ++k) {
          builder.Add(wire, given.outline[(first + k) % n]);
        }
        for (const TopAbs_Orientation orientation : {TopAbs_FORWARD, TopAbs_REVERSED}) {
          std::size_t visited = 0;
          const TopoDS_Face face = TopoDS::Face(given.face.Oriented(orientation));
          const TopoDS_Wire way = TopoDS::Wire(wire.Oriented(orientation));
          for (BRepTools_WireExplorer it(way, face); it.More(); it.Next()) {
            ++visited;
          }
          if (visited != n) {
            std::fprintf(stderr, "  hairline %d, edge %zu first: %zu of %zu edges explored\n",
                         static_cast<int>(hairline), first, visited, n);
          }
          CHECK(visited == n);
        }
      }
    }
  }
}

// `solid` with its planar side walls (those that stand upright and whose
// middle `keep` takes) leaning by `angle` about the level `z`.
template <typename Keep>
TopoDS_Shape leaning(const TopoDS_Shape& solid, double angle, double z, const Keep& keep) {
  BRepOffsetAPI_DraftAngle draft(solid);
  for (TopExp_Explorer f(solid, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    const BRepAdaptor_Surface surface(face);
    if (surface.GetType() != GeomAbs_Plane || std::abs(surface.Plane().Axis().Direction().Z()) > 0.5) {
      continue;
    }
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    if (keep(props.CentreOfMass())) {
      draft.Add(face, gp_Dir(0, 0, 1), angle, gp_Pln(gp_Pnt(0, 0, z), gp_Dir(0, 0, 1)));
    }
  }
  draft.Build();
  CHECK(draft.IsDone());
  return draft.IsDone() ? draft.Shape() : TopoDS_Shape();
}

// The edges from the corner of a square of half-side `low` at the level z0
// to that of half-side `high` at z1.
std::vector<TopoDS_Edge> corner_edges(const TopoDS_Shape& body, double low, double high, double z0, double z1) {
  const double half = 0.5 * (low + high);
  return port::edges_where(body, [=](const gp_Pnt& m) {
    return std::abs(m.Z() - 0.5 * (z0 + z1)) < 1e-6 && std::abs(std::abs(m.X()) - half) < 1e-6 &&
           std::abs(std::abs(m.Y()) - half) < 1e-6;
  });
}

// The reported body before its notch: a block 120 x 120 x 50 with its walls
// leaning in by 10 degrees and its upright edges rounded with 19.4; a
// pocket 70 x 70 at its floor (z = 13), its walls leaning out by 10
// degrees, its upright edges rounded with 10 and the tangent chain round
// its floor, from the edge at +y, with 5.
TopoDS_Shape pocketed_block() {
  const double lean = 10.0 * test::kPi / 180.0;
  const double tangent = std::tan(lean);
  const auto all = [](const gp_Pnt&) { return true; };
  const auto inner = [](const gp_Pnt& m) { return std::max(std::abs(m.X()), std::abs(m.Y())) < 45.0; };

  const TopoDS_Shape block = BRepPrimAPI_MakeBox(gp_Pnt(-60, -60, 0), gp_Pnt(60, 60, 50)).Shape();
  TopoDS_Shape outer = leaning(block, lean, 0.0, all);
  if (!outer.IsNull() && port::volume_of(outer) > port::volume_of(block)) {
    outer = leaning(block, -lean, 0.0, all);
  }
  CHECK(!outer.IsNull());
  if (outer.IsNull()) {
    return outer;
  }
  outer = port::rounded(outer, corner_edges(outer, 60.0, 60.0 - 50.0 * tangent, 0.0, 50.0), 19.4);
  if (outer.IsNull()) {
    return outer;
  }
  const TopoDS_Shape pocket = BRepPrimAPI_MakeBox(gp_Pnt(-35, -35, 13), gp_Pnt(35, 35, 50)).Shape();
  const TopoDS_Shape straight = BRepAlgoAPI_Cut(outer, pocket).Shape();
  TopoDS_Shape body = leaning(straight, lean, 13.0, inner);
  if (!body.IsNull() && port::volume_of(body) > port::volume_of(straight)) {
    body = leaning(straight, -lean, 13.0, inner);
  }
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return body;
  }
  body = port::rounded(body, corner_edges(body, 35.0, 35.0 + 37.0 * tangent, 13.0, 50.0), 10.0);
  if (body.IsNull()) {
    return body;
  }
  return port::rounded(body, port::edges_where(body, [](const gp_Pnt& m) {
                         return std::abs(m.Z() - 13.0) < 1e-6 && std::abs(m.X()) < 1e-6 && std::abs(m.Y() - 35.0) < 1e-6;
                       }),
                       5.0);
}

TopoDS_Shape turned(const TopoDS_Shape& shape, double degrees) {
  gp_Trsf turn;
  turn.SetRotation(gp_Ax1(gp::Origin(), gp::DZ()), degrees * test::kPi / 180.0);
  return BRepBuilderAPI_Transform(shape, turn, true).Shape();
}

// The volume `tool` takes from `body`; -1 where the cut leaves no one valid
// solid.
double taken(const TopoDS_Shape& body, const TopoDS_Shape& tool, TopoDS_Shape* left = nullptr) {
  BRepAlgoAPI_Cut cut;
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(body);
  tools.Append(tool);
  cut.SetArguments(objects);
  cut.SetTools(tools);
  cut.SetNonDestructive(true);
  cut.SetRunParallel(true);
  cut.SetCheckInverted(false);
  cut.Build();
  if (!cut.IsDone() || port::count_of(cut.Shape(), TopAbs_SOLID) != 1 || !port::valid(cut.Shape())) {
    return -1.0;
  }
  // (Measured before `left` is set: it may be `body` itself.)
  const double volume = port::volume_of(body) - port::volume_of(cut.Shape());
  if (left != nullptr) {
    *left = cut.Shape();
  }
  return volume;
}

void test_pocket_walls_cut_where_the_floors_roundings_close() {
  const TopoDS_Shape body = pocketed_block();
  CHECK(!body.IsNull() && port::valid(body));
  if (body.IsNull()) {
    return;
  }
  // (The design's case has edges within their vertex; were the fillet to
  // close its chain without them, the faces above still test the patch.)
  int hairlines = 0;
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all;
  TopExp::MapShapes(body, TopAbs_EDGE, all);
  for (int i = 1; i <= all.Extent(); ++i) {
    GProp_GProps props;
    BRepGProp::LinearProperties(all(i), props);
    hairlines += props.Mass() < 0.01 ? 1 : 0;
  }
  std::printf("the pocketed block: %d faces, %d edges shorter than 0.01\n", port::count_of(body, TopAbs_FACE), hairlines);

  // A cylinder of radius 5 from the middle out through the wall at -y, its
  // axis on the top face; its upper half, which only touches the top; and a
  // bar through the wall below the top.
  const TopoDS_Shape round = BRepPrimAPI_MakeCylinder(gp_Ax2(gp_Pnt(0, 0, 50), gp_Dir(0, -1, 0)), 5.0, 90.0).Shape();
  const TopoDS_Shape above = BRepAlgoAPI_Cut(round, BRepPrimAPI_MakeBox(gp_Pnt(-10, -100, 40), gp_Pnt(10, 10, 50)).Shape()).Shape();
  const TopoDS_Shape bar = BRepPrimAPI_MakeBox(gp_Pnt(-2, -70, 20), gp_Pnt(2, -30, 30)).Shape();
  const double notch = taken(body, round);
  const double window = taken(body, bar);
  CHECK(notch > 350.0 && notch < 450.0);
  CHECK(window > 700.0 && window < 780.0);
  TopoDS_Shape notched = body;
  for (const double angle : {0.0, 90.0, 180.0, 270.0}) {
    const double a = taken(body, turned(round, angle));
    const double b = taken(body, turned(above, angle));
    const double c = taken(body, turned(bar, angle));
    const double d = taken(notched, turned(round, angle), &notched);
    std::printf("the wall at %3.0f: notch %.6f, touched %.6f, window %.6f, notch after the others %.6f\n", angle, a, b, c, d);
    CHECK(std::abs(a - notch) <= 1e-3);
    CHECK(std::abs(b) <= 1e-3);
    CHECK(std::abs(c - window) <= 1e-3);
    CHECK(std::abs(d - notch) <= 1e-3);
  }
  CHECK(port::valid(notched));
}

// The volume `operation` (common, fuse or cut) leaves of `body` and `tool`; -1
// where it leaves no one valid solid.
template <typename Operation>
double left_by(const TopoDS_Shape& body, const TopoDS_Shape& tool) {
  Operation operation;
  NCollection_List<TopoDS_Shape> objects, tools;
  objects.Append(body);
  tools.Append(tool);
  operation.SetArguments(objects);
  operation.SetTools(tools);
  operation.SetNonDestructive(true);
  operation.SetRunParallel(true);
  operation.SetCheckInverted(false);
  operation.Build();
  if (!operation.IsDone() || port::count_of(operation.Shape(), TopAbs_SOLID) != 1 || !port::valid(operation.Shape())) {
    return -1.0;
  }
  return port::volume_of(operation.Shape());
}

// The pocket's wall at y = `side` x (35 to 41.5), the pocket's middle at 0.
TopoDS_Face pocket_wall(const TopoDS_Shape& body, double side) {
  const double y = 35.0 + 18.5 * std::tan(10.0 * test::kPi / 180.0);
  for (TopExp_Explorer f(body, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    GProp_GProps props;
    BRepGProp::SurfaceProperties(face, props);
    const gp_Pnt middle = props.CentreOfMass();
    if (std::abs(middle.X()) < 1e-3 && std::abs(middle.Y() - side * y) < 1.0 && middle.Z() > 25.0) {
      return face;
    }
  }
  return TopoDS_Face();
}

// Tools with a face in the plane of the wall whose outline has the hairline
// edge (at +y), and the same at the wall opposite, which has none: the
// wall's own face swept 3 along its normal, into the pocket and into the
// block (the hairline edge sweeps a strip of its width, a seam its long
// side), and a block 80 x 60 x 3 on the wall's plane. Swept into the pocket
// the tool only touches the body, into the block it lies inside.
void test_tools_flush_on_the_wall_with_a_hairline() {
  const TopoDS_Shape body = pocketed_block();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  const double whole = port::volume_of(body);
  const double lean = 10.0 * test::kPi / 180.0;
  for (const double side : {-1.0, 1.0}) {
    const TopoDS_Face wall = pocket_wall(body, side);
    CHECK(!wall.IsNull());
    if (wall.IsNull()) {
      continue;
    }
    // Into the block, across the wall.
    const gp_Dir across(0.0, side * std::cos(lean), -std::sin(lean));
    const gp_Pln plane(gp_Ax3(gp_Pnt(0.0, side * 35.0, 13.0), across, gp::DX()));
    const TopoDS_Face big = BRepBuilderAPI_MakeFace(plane, -40.0, 40.0, -30.0, 30.0).Face();
    for (const double way : {-1.0, 1.0}) {
      const gp_Vec sweep = gp_Vec(across) * (3.0 * way);
      const TopoDS_Shape swept = BRepPrimAPI_MakePrism(wall, sweep).Shape();
      const double tool = port::volume_of(swept);
      const double fused = left_by<BRepAlgoAPI_Fuse>(body, swept);
      const double cut = left_by<BRepAlgoAPI_Cut>(body, swept);
      std::printf("the wall at %2.0f swept %2.0f: %.6f, the block %.6f, fused %.6f, cut %.6f\n", side, way, tool, whole,
                  fused, cut);
      CHECK(tool > 5000.0);
      CHECK(std::abs(fused - (way < 0.0 ? whole + tool : whole)) <= 1e-2);
      CHECK(std::abs(cut - (way < 0.0 ? whole : whole - tool)) <= 1e-2);

      const TopoDS_Shape slab = BRepPrimAPI_MakePrism(big, sweep).Shape();
      const double both = left_by<BRepAlgoAPI_Common>(body, slab);
      const double together = left_by<BRepAlgoAPI_Fuse>(body, slab);
      const double less = left_by<BRepAlgoAPI_Cut>(body, slab);
      std::printf("  a slab on its plane: common %.6f, fused %.6f, cut %.6f\n", both, together, less);
      CHECK(both > 4000.0 && both < 14400.0);
      CHECK(std::abs(together - (whole + 14400.0 - both)) <= 1e-2);
      CHECK(std::abs(less - (whole - both)) <= 1e-2);
    }
  }
}

// A box with a side along the strip's two long edges, which become one: the
// strip has no width left, its short edges leave the wall and the floor with
// it. The body cut by the same box turned half round takes the same.
void test_box_side_along_the_strip() {
  const TopoDS_Shape body = pocketed_block();
  CHECK(!body.IsNull());
  if (body.IsNull()) {
    return;
  }
  for (const double x : {-25.8805, -25.880463, -25.879}) {
    const TopoDS_Shape box = BRepPrimAPI_MakeBox(gp_Pnt(x, 20.0, 10.0), 8.0, 30.0, 20.0).Shape();
    const double here = taken(body, box);
    const double opposite = taken(body, turned(box, 180.0));
    std::printf("a box's side at x = %.6f: %.6f, opposite %.6f\n", x, here, opposite);
    CHECK(here > 2500.0 && here < 2700.0);
    CHECK(std::abs(here - opposite) <= 1e-2);
  }
}

// The wedge of radius R, its sides at +-30 degrees from the apex at the
// origin, its corners rounded with c, from z = 0 to 2c.
TopoDS_Shape wedge(double R, double c) {
  const double t = std::sqrt((R - c) * (R - c) - c * c);
  const double c30 = std::cos(test::kPi / 6.0);
  const double cx = t * c30 + c * 0.5;
  const double cy = t * 0.5 - c * c30;
  const double phi = std::atan2(cy, cx);
  const double deg = test::kPi / 180.0;
  const double at = c * c30 / 0.5;
  const auto arc = [](double x, double y, double r, double from, double to) {
    const occ::handle<Geom_Circle> circle = new Geom_Circle(gp_Ax2(gp_Pnt(x, y, 0), gp::DZ(), gp::DX()), r);
    return BRepBuilderAPI_MakeEdge(circle, from, to).Edge();
  };
  const auto segment = [](const gp_Pnt& a, const gp_Pnt& b) {
    return BRepBuilderAPI_MakeEdge(GC_MakeSegment(a, b).Value()).Edge();
  };
  BRepBuilderAPI_MakeWire wire;
  wire.Add(segment(gp_Pnt(at * c30, -at * 0.5, 0), gp_Pnt(t * c30, -t * 0.5, 0)));
  wire.Add(arc(cx, -cy, c, -120.0 * deg, -phi));
  wire.Add(arc(0, 0, R, -phi, phi));
  wire.Add(arc(cx, cy, c, phi, 120.0 * deg));
  wire.Add(segment(gp_Pnt(t * c30, t * 0.5, 0), gp_Pnt(at * c30, at * 0.5, 0)));
  wire.Add(arc(2.0 * c, 0, c, 120.0 * deg, 240.0 * deg));
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(wire.Wire(), true).Face();
  return BRepPrimAPI_MakePrism(face, gp_Vec(0, 0, 2.0 * c)).Shape();
}

// The faces of the rounded wedge the test removes: the strips (less than 1
// high and not flat in z) and the straight roundings of radius r (cylinders
// of that radius), the strip along the outer arc (it alone reaches x = R)
// before the others.
NCollection_List<TopoDS_Shape> strips_and_roundings_of(const TopoDS_Shape& shape, double R, double r) {
  NCollection_List<TopoDS_Shape> faces;
  for (TopExp_Explorer ex(shape, TopAbs_FACE); ex.More(); ex.Next()) {
    Bnd_Box box;
    BRepBndLib::AddOptimal(ex.Current(), box, false, false);
    double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
    box.Get(x0, y0, z0, x1, y1, z1);
    const BRepAdaptor_Surface surface(TopoDS::Face(ex.Current()));
    if (z1 - z0 > 1.0e-6 && z1 - z0 < 1.0) {
      if (x1 > R - 1.0) {
        faces.Prepend(ex.Current());
      } else {
        faces.Append(ex.Current());
      }
    } else if (surface.GetType() == GeomAbs_Cylinder && std::abs(surface.Cylinder().Radius() - r) < 1.0e-9) {
      faces.Append(ex.Current());
    }
  }
  return faces;
}

// The defeaturing without its last step, the merge of the result's faces
// that lie on one surface: the booleans' result as they leave it.
class RemovalWithoutMerge final : public BOPAlgo_RemoveFeatures {
public:
  void Perform(const Message_ProgressRange& range = Message_ProgressRange()) override {
    Message_ProgressScope scope(range, nullptr, 2);
    myHistory = new BRepTools_History();
    CheckData();
    if (!HasErrors()) {
      PrepareFeatures(scope.Next());
    }
    if (!HasErrors()) {
      RemoveFeatures(scope.Next());
    }
    if (!HasErrors()) {
      PostTreat();
    }
  }
};

// Six strips 0.01 high between the wedge's two rims' roundings are removed,
// with the bottom's two straight roundings: the faces beside them, extended,
// are trimmed by a general fuse in which a hairline edge bounds one face, or
// two, and lies inside others, which are split without it. All are split
// without it then: a face that kept it would have an edge no other shares,
// and the removal would be refused (it was, with the first half of the patch
// alone). The top's roundings of 10 run on to the bottom plane, tangent to
// it: 14.3 less volume, 0.043 (what a rounding of 10 takes from an edge more
// than one of 9.99) along the outline's 333.
// The removal depends on the order its faces are given in, with this patch
// and without it: with the strips in the shape's order it is refused either
// way. With the outer arc's strip first it goes through without the patch
// too, so a refusal here is the patch's.
void test_hairline_inside_other_faces_left_out_of_every_outline() {
  constexpr double kR = 120.0;
  const TopoDS_Shape body = wedge(kR, 10.0);
  const auto at_height = [](double z) {
    return [z](const gp_Pnt& p) { return std::abs(p.Z() - z) < 1.0e-6; };
  };
  const TopoDS_Shape top = port::rounded(body, port::edges_where(body, at_height(20.0)), 10.0);
  CHECK(!top.IsNull());
  if (top.IsNull()) {
    return;
  }
  const TopoDS_Shape both = port::rounded(top, port::edges_where(top, at_height(0.0)), 9.99);
  CHECK(!both.IsNull());
  if (both.IsNull()) {
    return;
  }
  const NCollection_List<TopoDS_Shape> faces = strips_and_roundings_of(both, kR, 9.99);
  CHECK(faces.Extent() == 8);
  RemovalWithoutMerge removal;
  removal.SetShape(both);
  removal.AddFacesToRemove(faces);
  removal.SetRunParallel(false);
  try {
    OCC_CATCH_SIGNALS
    removal.Perform();
  } catch (const Standard_Failure& failure) {
    std::fprintf(stderr, "the removal threw: %s\n", failure.what());
    CHECK(false);
    return;
  }
  CHECK(!removal.HasErrors() && !removal.Shape().IsNull());
  if (removal.HasErrors() || removal.Shape().IsNull()) {
    return;
  }
  const double less = port::volume_of(both) - port::volume_of(removal.Shape());
  std::printf("the strips and roundings removed: %.3f less volume, %d faces, warnings %d\n", less,
              port::count_of(removal.Shape(), TopAbs_FACE), removal.HasWarnings() ? 1 : 0);
  // (A removal that gives up keeps the body as it was, with a warning.)
  CHECK(less > 13.0 && less < 15.0);
  CHECK(port::count_of(removal.Shape(), TopAbs_SOLID) == 1);
  CHECK(port::valid(removal.Shape()));
}

} // namespace

MITCAD_PORT_TEST("6132", test_outline_with_a_hairline_rebuilt);
MITCAD_PORT_TEST("6132", test_outline_with_a_hairline_cut_by_a_notch);
MITCAD_PORT_TEST("6132", test_outline_with_a_hairline_cut_by_a_window);
MITCAD_PORT_TEST("6132", test_outline_cut_from_the_hairlines_own_vertex);
MITCAD_PORT_TEST("6132", test_wire_with_a_hairline_explored_whole);
MITCAD_PORT_TEST("6132", test_pocket_walls_cut_where_the_floors_roundings_close);
MITCAD_PORT_TEST("6132", test_tools_flush_on_the_wall_with_a_hairline);
MITCAD_PORT_TEST("6132", test_box_side_along_the_strip);
MITCAD_PORT_TEST("6132", test_hairline_inside_other_faces_left_out_of_every_outline);
