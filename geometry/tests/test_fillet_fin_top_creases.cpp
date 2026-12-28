// SPDX-License-Identifier: MIT
// A fin's top chamfered and rounded across slight creases of its profile
// (mitcad#1341), with OCCT's chamfer and fillet alone, on the case
// `fin-top-chamfer-rounding` of MITCAD_GEOMETRY_CASES: a reported design's
// fin, 1 thick, whose top runs as arcs and spline stretches meeting at
// creases of one or two degrees.
//
// - `before-chamfer.brep`, the design's stored body before the top's
//   chamfer, and `chamfer-edges.txt`, the indices of the top's two chains
//   (TopExp order; the second number marks the chain on the other side):
//   chamfered by 0.263 at 45 degrees, each chamfer face is one that OCCT's
//   history gives a contour edge, also those of the parts that the narrow
//   end face's cut makes (the port's patch 1302).
// - `body.brep`, that body chamfered, and `edges.txt`, the indices of the
//   top's edges the design rounds: rounded with 0.2 the fillet builds, its
//   result closed (every edge on two faces), and the design's stored body
//   after the rounding, `after.brep`, lies on the result within 0.01 mm
//   round the fin's top. Without the port's patch 1300 the walk after the
//   arc's torus rolled on the top's crease, convex though OCCT took it for
//   concave, and failed; without 1301 a walk stopped a few micrometres
//   short of the next torus and its piece left the result open.
// - The same rounding at the top's six transitions from an arc to a
//   stretch (mitcad#1349): the crease between the root's chamfer and the
//   piece of the arc's chamfer beside it is concave by about 5 degrees,
//   which OCCT takes for tangent. The result has the stored body's faces,
//   the arc's torus and the stretch's rounding each cut by that piece,
//   which grows round their ends, and about each transition the result and
//   the stored body lie on each other within 0.001 mm. Without the port's
//   patches 1350 to 1352 the ball rolled on the crease: 14 faces more, the
//   stored body 0.013 mm off the result.
// - The same rounding at the fin's end (mitcad#1345), whose end face, an
//   extrusion of a profile's spline stretch, goes on from the top's arc
//   tangentially and falls away from it. Each side's rounding ends at the
//   vertex where the top's arc, its chamfer and the end face meet; the
//   stored body runs each side's torus on past that vertex, cut by the end
//   face up to where it meets the chamfer's edge with the end face: within
//   the box of `fin-end.txt` (of the case `fin-end-rounding`) the result
//   lies on the stored body within 0.002 mm. Without the port's patch 1310
//   one side's torus ended at the vertex and a corner closed it, 0.013 off
//   the stored body.
//
// OCCT's own solids cannot model the fin's spline profile with its
// creases, so the case is the reported body.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <sstream>
#include <cstdlib>
#include <fstream>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepClass_FaceClassifier.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
#include <BRepFilletAPI_MakeChamfer.hxx>
#include <BRepFilletAPI_MakeFillet.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <NCollection_IndexedDataMap.hxx>
#include <NCollection_IndexedMap.hxx>
#include <NCollection_List.hxx>
#include <NCollection_Map.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>

#include "check.hpp"
#include "bundled_test.hpp"

namespace test {
namespace {

// 45 degrees.
constexpr double kQuarterTurnHalf = 0.78539816339744831;

using ShapeIndex = NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher>;
using EdgeFaces  = NCollection_IndexedDataMap<TopoDS_Shape, NCollection_List<TopoDS_Shape>, TopTools_ShapeMapHasher>;

std::string geometry_cases() {
#ifdef _MSC_VER
  char*       value  = nullptr;
  std::size_t length = 0;
  std::string out;
  if (_dupenv_s(&value, &length, "MITCAD_GEOMETRY_CASES") == 0 && value != nullptr) {
    out = value;
    std::free(value);
  }
  return out;
#else
  const char* value = std::getenv("MITCAD_GEOMETRY_CASES");
  return value != nullptr ? std::string(value) : std::string();
#endif
}

TopoDS_Shape read(const std::string& path) {
  TopoDS_Shape shape;
  BRep_Builder builder;
  BRepTools::Read(shape, path.c_str(), builder);
  return shape;
}

// The lines of a list: an index and, optionally, a mark.
std::vector<std::pair<int, int>> read_indices(const std::string& path) {
  std::vector<std::pair<int, int>> out;
  std::ifstream                    in(path);
  std::string                      line;
  while (std::getline(in, line)) {
    std::istringstream fields(line);
    int                index = -1, mark = 0;
    if (fields >> index && index >= 0) {
      fields >> mark;
      out.emplace_back(index, mark);
    }
  }
  return out;
}

// Whether every edge of the shape lies on two faces (a closed shell).
bool closed(const TopoDS_Shape& shape) {
  EdgeFaces map;
  TopExp::MapShapesAndAncestors(shape, TopAbs_EDGE, TopAbs_FACE, map);
  for (int i = 1; i <= map.Extent(); ++i) {
    if (!BRep_Tool::Degenerated(TopoDS::Edge(map.FindKey(i))) && map(i).Extent() != 2) {
      return false;
    }
  }
  return true;
}

// The faces of a shape whose box meets the box about the fin's top.
TopoDS_Compound top_faces(const TopoDS_Shape& shape, const Bnd_Box& region) {
  TopoDS_Compound out;
  BRep_Builder    builder;
  builder.MakeCompound(out);
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    Bnd_Box box;
    BRepBndLib::Add(f.Current(), box);
    if (!box.IsOut(region)) {
      builder.Add(out, f.Current());
    }
  }
  return out;
}

// A box from a line of six numbers (its corners), void when there is none.
Bnd_Box read_box(const std::string& path) {
  Bnd_Box       box;
  std::ifstream in(path);
  double        x0 = 0., y0 = 0., z0 = 0., x1 = 0., y1 = 0., z1 = 0.;
  if (in >> x0 >> y0 >> z0 >> x1 >> y1 >> z1) {
    box.Update(x0, y0, z0, x1, y1, z1);
  }
  return box;
}

// The farthest of points inside the faces of `from` within the region from
// the faces of `to` about it: `steps` + 1 points each way of a face, a
// `margin` of its parameters off its borders.
double farthest(const TopoDS_Shape& from,
                const TopoDS_Shape& to,
                const Bnd_Box&      region,
                int                 steps  = 6,
                double              margin = 0.05) {
  Bnd_Box wider = region;
  wider.Enlarge(1.);
  const TopoDS_Compound target = top_faces(to, wider);
  double                worst  = 0.;
  for (TopExp_Explorer f(top_faces(from, region), TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face face = TopoDS::Face(f.Current());
    double            u0 = 0., u1 = 0., v0 = 0., v1 = 0.;
    BRepTools::UVBounds(face, u0, u1, v0, v1);
    const BRepAdaptor_Surface s(face);
    for (int i = 0; i <= steps; ++i) {
      for (int j = 0; j <= steps; ++j) {
        const double u = u0 + (u1 - u0) * (margin + (1. - 2. * margin) * i / steps);
        const double v = v0 + (v1 - v0) * (margin + (1. - 2. * margin) * j / steps);
        if (BRepClass_FaceClassifier(face, gp_Pnt2d(u, v), 1e-7).State() != TopAbs_IN) {
          continue;
        }
        const gp_Pnt p = s.Value(u, v);
        if (region.IsOut(p)) {
          continue;
        }
        BRepExtrema_DistShapeShape d(BRepBuilderAPI_MakeVertex(p).Vertex(), target);
        if (d.IsDone()) {
          worst = std::max(worst, d.Value());
        }
      }
    }
  }
  return worst;
}

// The top's edges in `list` rounded with 0.2 as MitCad's dressup calls the
// fillet: chains stopped at turns, carried across notches. `region` gets
// the edges' box. Null where the fillet fails.
TopoDS_Shape round_top(const TopoDS_Shape& body, const std::vector<std::pair<int, int>>& list, Bnd_Box& region) {
  ShapeIndex edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  BRepFilletAPI_MakeFillet                               fillet(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (const auto& item : list) {
    selected.Add(edges(item.first + 1));
  }
  fillet.StopChainsAtTurns(selected);
  for (const auto& item : list) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(item.first + 1));
    BRepBndLib::Add(edge, region);
    if (fillet.Contour(edge) == 0) {
      fillet.Add(0.2, edge);
    }
  }
  fillet.CarryChainsAcrossNotches();
  fillet.Build();
  if (!fillet.IsDone()) {
    std::printf("the rounding failed: %d faulty contours\n", fillet.NbFaultyContours());
    return TopoDS_Shape();
  }
  return fillet.Shape();
}

int face_count(const TopoDS_Shape& shape) {
  ShapeIndex faces;
  TopExp::MapShapes(shape, TopAbs_FACE, faces);
  return faces.Extent();
}

void test_chamfer_faces_are_generated_by_their_edges() {
  const std::string cases = geometry_cases();
  if (cases.empty()) {
    std::printf("test_chamfer_faces_are_generated_by_their_edges: skipped (MITCAD_GEOMETRY_CASES is not set)\n");
    return;
  }
  const std::string  dir  = cases + "/fin-top-chamfer-rounding/";
  const TopoDS_Shape body = read(dir + "before-chamfer.brep");
  const auto         list = read_indices(dir + "chamfer-edges.txt");
  CHECK(!body.IsNull() && list.size() == 8);
  if (body.IsNull() || list.size() != 8) {
    return;
  }
  ShapeIndex edges;
  TopExp::MapShapes(body, TopAbs_EDGE, edges);
  EdgeFaces edge_faces;
  TopExp::MapShapesAndAncestors(body, TopAbs_EDGE, TopAbs_FACE, edge_faces);
  BRepFilletAPI_MakeChamfer                              chamfer(body);
  NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher> selected;
  for (const auto& item : list) {
    selected.Add(edges(item.first + 1));
  }
  chamfer.StopChainsAtTurns(selected);
  for (const auto& item : list) {
    const TopoDS_Edge& edge = TopoDS::Edge(edges(item.first + 1));
    if (chamfer.Contour(edge) == 0) {
      // (At 45 degrees either face measures the same chamfer.)
      chamfer.AddDA(0.263, kQuarterTurnHalf, edge, TopoDS::Face(edge_faces.FindFromKey(edge).First()));
    }
  }
  chamfer.Build();
  CHECK(chamfer.IsDone());
  if (!chamfer.IsDone()) {
    return;
  }
  ShapeIndex made;
  for (int ic = 1; ic <= chamfer.NbContours(); ++ic) {
    for (int ie = 1; ie <= chamfer.NbEdges(ic); ++ie) {
      for (const TopoDS_Shape& image : chamfer.Generated(chamfer.Edge(ic, ie))) {
        if (image.ShapeType() == TopAbs_FACE) {
          made.Add(image);
        }
      }
    }
  }
  // The chamfer's faces: those of the result that are no faces of the body
  // and no modified ones.
  ShapeIndex old;
  TopExp::MapShapes(body, TopAbs_FACE, old);
  int new_faces = 0, missing = 0;
  ShapeIndex faces;
  TopExp::MapShapes(chamfer.Shape(), TopAbs_FACE, faces);
  for (int f = 1; f <= faces.Extent(); ++f) {
    if (old.Contains(faces(f))) {
      continue;
    }
    bool modified = false;
    for (int k = 1; k <= old.Extent() && !modified; ++k) {
      for (const TopoDS_Shape& image : chamfer.Modified(old(k))) {
        modified = modified || image.IsSame(faces(f));
      }
    }
    if (modified) {
      continue;
    }
    ++new_faces;
    if (!made.Contains(faces(f))) {
      ++missing;
    }
  }
  std::printf("chamfer: %d new faces, %d not generated by a contour edge\n", new_faces, missing);
  CHECK(new_faces == 10);
  CHECK(missing == 0);
}

// The top of `body.brep` rounded, with the stored body after it and the
// rounded edges' box; `result` null where a file or the rounding is missing.
struct RoundedTop {
  TopoDS_Shape after;
  TopoDS_Shape result;
  Bnd_Box      region;
};

RoundedTop make_rounded_top(const std::string& cases) {
  RoundedTop         made;
  const std::string  dir  = cases + "/fin-top-chamfer-rounding/";
  const TopoDS_Shape body = read(dir + "body.brep");
  const auto         list = read_indices(dir + "edges.txt");
  made.after              = read(dir + "after.brep");
  CHECK(!body.IsNull() && !made.after.IsNull() && list.size() == 12);
  if (!body.IsNull() && !made.after.IsNull() && list.size() == 12) {
    made.result = round_top(body, list, made.region);
    CHECK(!made.result.IsNull() && closed(made.result));
  }
  return made;
}

// The rounded top, made once for the tests that measure it at different
// places; null, with a line that the test is skipped, where
// MITCAD_GEOMETRY_CASES is not set, and after a failed check where it could
// not be made.
const RoundedTop* rounded_top(const char* test) {
  const std::string cases = geometry_cases();
  if (cases.empty()) {
    std::printf("%s: skipped (MITCAD_GEOMETRY_CASES is not set)\n", test);
    return nullptr;
  }
  static const RoundedTop made = make_rounded_top(cases);
  CHECK(!made.result.IsNull());
  return made.result.IsNull() ? nullptr : &made;
}

void test_rounding_across_the_creases() {
  const RoundedTop* made = rounded_top("test_rounding_across_the_creases");
  if (made == nullptr) {
    return;
  }
  // The stored body on the result round the fin's top (the rounded edges'
  // box, above the root's roundings).
  double x0 = 0., y0 = 0., z0 = 0., x1 = 0., y1 = 0., z1 = 0.;
  made->region.Get(x0, y0, z0, x1, y1, z1);
  Bnd_Box top;
  top.Update(x0, y0, std::max(z0, z1 - 20.), x1, y1, z1);
  const double back = farthest(made->after, made->result, top);
  std::printf("the stored body on the result within %.6f mm\n", back);
  CHECK(back <= 0.01);
}

void test_transitions_cut_by_their_pieces() {
  const RoundedTop* made = rounded_top("test_transitions_cut_by_their_pieces");
  if (made == nullptr) {
    return;
  }
  const TopoDS_Shape& after  = made->after;
  const TopoDS_Shape& result = made->result;
  // One face at each transition, the piece of the chamfer grown round the
  // roundings' ends: the stored body's faces.
  const int faces = face_count(result), stored = face_count(after);
  std::printf("the rounding: %d faces, the stored body %d\n", faces, stored);
  CHECK(faces == stored);
  // The fin's six transitions from an arc to a stretch (three a side, at
  // the same heights), each both ways within 0.001 mm.
  const double boxes[3][4] = {{-24.5, -22., 180., 184.}, {-20., -18., 189., 192.}, {-7.5, -5.5, 198., 200.}};
  for (const auto& b : boxes) {
    Bnd_Box box;
    box.Update(-0.8, b[0], b[2], 0.8, b[1], b[3]);
    const double out  = farthest(result, after, box);
    const double back = farthest(after, result, box);
    std::printf("transitions at y %.1f..%.1f: the result on the stored body within %.6f mm, the stored body on it "
                "within %.6f mm\n",
                b[0],
                b[1],
                out,
                back);
    CHECK(out <= 0.001);
    CHECK(back <= 0.001);
  }
}

void test_top_rounding_runs_past_the_fin_end() {
  const RoundedTop* made = rounded_top("test_top_rounding_runs_past_the_fin_end");
  if (made == nullptr) {
    return;
  }
  const Bnd_Box end = read_box(geometry_cases() + "/fin-end-rounding/fin-end.txt");
  CHECK(!end.IsVoid());
  if (end.IsVoid()) {
    return;
  }
  // The result on the stored body about the fin's end, and back.
  const double out  = farthest(made->result, made->after, end, 8, 0.02);
  const double back = farthest(made->after, made->result, end, 8, 0.02);
  std::printf("about the fin's end: the result on the stored body within %.6f mm, the stored body on it within "
              "%.6f mm\n",
              out,
              back);
  CHECK(out <= 0.002);
  CHECK(back <= 0.002);
}

} // namespace
} // namespace test

MITCAD_BUNDLED_TEST(fillet_fin_top_creases) {
  test::guarded("test_chamfer_faces_are_generated_by_their_edges", test::test_chamfer_faces_are_generated_by_their_edges);
  test::guarded("test_rounding_across_the_creases", test::test_rounding_across_the_creases);
  test::guarded("test_transitions_cut_by_their_pieces", test::test_transitions_cut_by_their_pieces);
  test::guarded("test_top_rounding_runs_past_the_fin_end", test::test_top_rounding_runs_past_the_fin_end);
  if (test::failures == 0) {
    std::puts("test_fillet_fin_top_creases: all checks passed");
  }
  return test::failures == 0 ? 0 : 1;
}
