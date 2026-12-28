// SPDX-License-Identifier: MIT
// Port patch 4726: the searches of OCCT's mesher on a long, thin face
// (mitcad#4726, GitHub mitcad/Mitcad#1629: a screw 800 mm long whose thread
// is five helical B-spline faces of about 160 turns). Three changes, each
// only of speed:
//  - BRepMesh_Delaun::initCirclesTool: the grid of circumcircles has cells
//    about as long as wide, not a fifth of the face's length (5 x 5 cells
//    for a parameter box of 3 x 785);
//  - BRepMesh_CircleTool: a circle is bound to the cells of the box of its
//    part within the face's box, and one that would still cover more than
//    64 cells (a triangle on the hull of the points inserted so far, with a
//    vertex of the super mesh) is kept apart and tested for every point;
//  - CSLib_Class2d::SiDans: a polygon of 64 points or more indexes its
//    segments by bands of V, and a point is tested against the segments of
//    its band, which hold every segment that can change the answer.
// On the reporter's thread face at the view's settings for it, OCCT's
// meshing took 1.3 s and 0.34 s with the patch (86 million circles
// inspected, 3 million); at 12 and 15 degrees 84 s and 4.6 s. The meshes
// are the same (nodes, triangles and largest deviation of every face of
// the design).
//
// Test: none for its time (app.view_thread_reported bounds the reported
// design's time to a shaded view). These tests check what must not change:
// the classifier's answers on large polygons against the polygon tested
// whole (the algorithm before the patch, written out here), the circles
// found for points against all circles tested one by one, with huge and
// deleted circles among them, and a long helical strip meshed whole.

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <cstdio>
#include <set>
#include <utility>
#include <vector>

#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepMesh_CircleTool.hxx>
#include <BRepMesh_IncrementalMesh.hxx>
#include <BRep_Tool.hxx>
#include <CSLib_Class2d.hxx>
#include <GeomAPI_PointsToBSplineSurface.hxx>
#include <Geom_BSplineSurface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_IncAllocator.hxx>
#include <Poly_Triangulation.hxx>
#include <Precision.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Ax2d.hxx>
#include <gp_Circ2d.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>

#include "port_test.hpp"

namespace {

// A small linear congruential generator: the same points on every machine.
struct Random {
  std::uint64_t state = 0x4726u;
  double next() {
    state = state * 6364136223846793005ull + 1442695040888963407ull;
    return static_cast<double>(state >> 11) / 9007199254740992.0;
  }
};

// CSLib_Class2d::SiDans before the patch, on the same normalized polygon:
// every segment for the point and for its four corners at the tolerance.
class WholePolygon {
public:
  WholePolygon(const NCollection_Array1<gp_Pnt2d>& points, double tolU, double tolV, double uMin, double vMin,
               double uMax, double vMax)
      : m_uMin(uMin), m_vMin(vMin), m_uMax(uMax), m_vMax(vMax) {
    const double du = uMax - uMin;
    const double dv = vMax - vMin;
    for (int i = points.Lower(); i <= points.Upper(); ++i) {
      m_x.push_back((points(i).X() - uMin) / du);
      m_y.push_back((points(i).Y() - vMin) / dv);
    }
    m_x.push_back(m_x.front());
    m_y.push_back(m_y.front());
    m_tolU = tolU / du;
    m_tolV = tolV / dv;
  }

  int classify(const gp_Pnt2d& point) const {
    const double tolU = m_tolU * (m_uMax - m_uMin);
    const double tolV = m_tolV * (m_vMax - m_vMin);
    if (point.X() < m_uMin - tolU || point.X() > m_uMax + tolU || point.Y() < m_vMin - tolV ||
        point.Y() > m_vMax + tolV) {
      return -1;
    }
    const double x = (point.X() - m_uMin) / (m_uMax - m_uMin);
    const double y = (point.Y() - m_vMin) / (m_vMax - m_vMin);
    const int result = on_or_in(x, y);
    if (result == 0) {
      return 0;
    }
    if (m_tolU > 0.0 || m_tolV > 0.0) {
      const bool inside = result == 1;
      if (inside != in(x - m_tolU, y - m_tolV) || inside != in(x + m_tolU, y - m_tolV) ||
          inside != in(x - m_tolU, y + m_tolV) || inside != in(x + m_tolU, y + m_tolV)) {
        return 0;
      }
    }
    return result;
  }

private:
  bool in(double px, double py) const {
    int crossings = 0;
    for (std::size_t i = 0; i + 1 < m_x.size(); ++i) {
      const double prevDx = m_x[i] - px;
      const double prevDy = m_y[i] - py;
      const double currDx = m_x[i + 1] - px;
      const double currDy = m_y[i + 1] - py;
      if ((currDy < 0.0) != (prevDy < 0.0)) {
        if (prevDx > 0.0 && currDx > 0.0) {
          ++crossings;
        } else if (prevDx > 0.0 || currDx > 0.0) {
          if (prevDx - prevDy * (currDx - prevDx) / (currDy - prevDy) > 0.0) {
            ++crossings;
          }
        }
      }
    }
    return (crossings & 1) != 0;
  }

  int on_or_in(double px, double py) const {
    int crossings = 0;
    for (std::size_t i = 0; i + 1 < m_x.size(); ++i) {
      const double currDx = m_x[i + 1] - px;
      const double currDy = m_y[i + 1] - py;
      if (currDx < m_tolU && currDx > -m_tolU && currDy < m_tolV && currDy > -m_tolV) {
        return 0;
      }
      const double edgeDx = m_x[i + 1] - m_x[i];
      if ((m_x[i] - px) * currDx < 0.0 && std::abs(edgeDx) > Precision::PConfusion()) {
        const double interpY = m_y[i + 1] - (m_y[i + 1] - m_y[i]) / edgeDx * currDx;
        if (interpY - py >= -m_tolV && interpY - py <= m_tolV) {
          return 0;
        }
      }
      const double prevDx = m_x[i] - px;
      const double prevDy = m_y[i] - py;
      if ((currDy < 0.0) != (prevDy < 0.0)) {
        if (prevDx > 0.0 && currDx > 0.0) {
          ++crossings;
        } else if (prevDx > 0.0 || currDx > 0.0) {
          if (prevDx - prevDy * (currDx - prevDx) / (currDy - prevDy) > 0.0) {
            ++crossings;
          }
        }
      }
    }
    return (crossings & 1) != 0 ? 1 : -1;
  }

  std::vector<double> m_x;
  std::vector<double> m_y;
  double m_tolU = 0.0;
  double m_tolV = 0.0;
  double m_uMin;
  double m_vMin;
  double m_uMax;
  double m_vMax;
};

struct Bounds {
  double uMin, vMin, uMax, vMax;
};

Bounds bounds_of(const NCollection_Array1<gp_Pnt2d>& polygon) {
  Bounds b{polygon.First().X(), polygon.First().Y(), polygon.First().X(), polygon.First().Y()};
  for (int i = polygon.Lower(); i <= polygon.Upper(); ++i) {
    b.uMin = std::min(b.uMin, polygon(i).X());
    b.uMax = std::max(b.uMax, polygon(i).X());
    b.vMin = std::min(b.vMin, polygon(i).Y());
    b.vMax = std::max(b.vMax, polygon(i).Y());
  }
  return b;
}

// The bands of V the patch cuts a polygon's height into, half as many as its
// points.
int bands_of(const NCollection_Array1<gp_Pnt2d>& polygon) {
  return polygon.Length() / 2;
}

// Whether the patch indexes the polygon's segments by the bands: each is
// entered in every band its height, widened by the tolerance, reaches into,
// and where that makes more than 8 entries a segment the polygon is tested
// whole, as before the patch.
bool indexed(const NCollection_Array1<gp_Pnt2d>& polygon, double tol) {
  const Bounds bounds = bounds_of(polygon);
  const double dv = bounds.vMax - bounds.vMin;
  const int bands = bands_of(polygon);
  const double reach = tol / dv + 1e-9;
  const auto band = [bands](double v) {
    return std::min(bands - 1, std::max(0, static_cast<int>(std::floor(v * bands))));
  };
  long long entries = 0;
  for (int i = polygon.Lower(); i <= polygon.Upper(); ++i) {
    const double v1 = (polygon(i).Y() - bounds.vMin) / dv;
    const double v2 = (polygon(i == polygon.Upper() ? polygon.Lower() : i + 1).Y() - bounds.vMin) / dv;
    entries += band(std::max(v1, v2) + reach) - band(std::min(v1, v2) - reach) + 1;
  }
  std::printf("a polygon of %d points: %lld entries in %d bands\n", polygon.Length(), entries, bands);
  return entries <= 8LL * polygon.Length();
}

// The classifier and the whole polygon agree on `points` around `polygon`.
int disagreements(const NCollection_Array1<gp_Pnt2d>& polygon, const std::vector<gp_Pnt2d>& points, double tol) {
  const Bounds b = bounds_of(polygon);
  const CSLib_Class2d classifier(polygon, tol, tol, b.uMin, b.vMin, b.uMax, b.vMax);
  const WholePolygon whole(polygon, tol, tol, b.uMin, b.vMin, b.uMax, b.vMax);
  int wrong = 0;
  int inside = 0;
  int on = 0;
  for (const gp_Pnt2d& point : points) {
    const int expected = whole.classify(point);
    const int got = static_cast<int>(classifier.SiDans(point));
    inside += expected == 1 ? 1 : 0;
    on += expected == 0 ? 1 : 0;
    if (got != expected) {
      if (wrong < 5) {
        std::fprintf(stderr, "point (%.9g, %.9g): %d, the whole polygon %d\n", point.X(), point.Y(), got, expected);
      }
      ++wrong;
    }
  }
  std::printf("%zu points: %d inside, %d on the boundary, %d disagree\n", points.size(), inside, on, wrong);
  return wrong;
}

// Points around a polygon: random ones over its box and a little beyond,
// its vertices, the middles of its segments, and points a fraction of the
// tolerance and a few tolerances off them; and points on the borders of the
// bands and a tolerance to either side, some at random, some by the
// polygon's sides.
std::vector<gp_Pnt2d> probe_points(const NCollection_Array1<gp_Pnt2d>& polygon, double tol, Random& random) {
  const Bounds box = bounds_of(polygon);
  std::vector<gp_Pnt2d> points;
  const double du = box.uMax - box.uMin;
  const double dv = box.vMax - box.vMin;
  for (int k = 0; k < 20000; ++k) {
    points.emplace_back(box.uMin - 0.05 * du + 1.1 * du * random.next(),
                        box.vMin - 0.05 * dv + 1.1 * dv * random.next());
  }
  const int bands = bands_of(polygon);
  for (int k = 0; k <= bands; ++k) {
    const double border = box.vMin + dv * k / bands;
    for (const double off : {-tol, 0.0, tol}) {
      points.emplace_back(box.uMin + du * random.next(), border + off);
      points.emplace_back(box.uMin + 0.02 * du * random.next(), border + off);
      points.emplace_back(box.uMax - 0.02 * du * random.next(), border + off);
    }
  }
  for (int i = polygon.Lower(); i <= polygon.Upper(); ++i) {
    const gp_Pnt2d& a = polygon(i);
    const gp_Pnt2d& b = polygon(i == polygon.Upper() ? polygon.Lower() : i + 1);
    const gp_Pnt2d middle(0.5 * (a.X() + b.X()), 0.5 * (a.Y() + b.Y()));
    for (const double off : {0.0, 0.5 * tol, 3.0 * tol}) {
      points.emplace_back(a.X() + off, a.Y() - off);
      points.emplace_back(middle.X() - off, middle.Y() + off);
      points.emplace_back(middle.X() + off, middle.Y() + off);
    }
  }
  return points;
}

// A star of n points, its radius from 7 to 8 and 10 to 11 in turn.
NCollection_Array1<gp_Pnt2d> star_of(int n, Random& random) {
  NCollection_Array1<gp_Pnt2d> star(1, n);
  for (int i = 1; i <= n; ++i) {
    const double angle = 2.0 * test::kPi * (i - 1) / n;
    const double radius = (i % 2 == 0 ? 10.0 : 7.0) + random.next();
    star(i) = gp_Pnt2d(radius * std::cos(angle), radius * std::sin(angle));
  }
  return star;
}

// A star of 100 points, whose segments cross several bands each (some 560
// entries, 800 allowed), and a long thin zigzag strip of 600 (a thread
// face's boundary in its parameters: two long sides of small steps, joined
// at its ends; 1 198 entries, 4 800 allowed): the classifier answers from its
// bands as the whole polygon does, inside, outside and on the boundary. A star
// of 3 000 points has too many entries (some 392 000, 24 000 allowed): the
// patch tests it whole, and some 500 points show its answers unchanged.
void test_classifier_answers_as_the_whole_polygon() {
  Random random;
  {
    const NCollection_Array1<gp_Pnt2d> star = star_of(100, random);
    const double tol = 1e-3;
    CHECK(indexed(star, tol));
    CHECK(disagreements(star, probe_points(star, tol, random), tol) == 0);
  }
  {
    const NCollection_Array1<gp_Pnt2d> star = star_of(3000, random);
    const double tol = 1e-3;
    CHECK(!indexed(star, tol));
    const std::vector<gp_Pnt2d> all = probe_points(star, tol, random);
    std::vector<gp_Pnt2d> some;
    for (std::size_t i = 0; i < all.size(); i += all.size() / 500) {
      some.push_back(all[i]);
    }
    CHECK(disagreements(star, some, tol) == 0);
  }
  {
    const int side = 300;
    NCollection_Array1<gp_Pnt2d> strip(1, 2 * side);
    for (int i = 0; i < side; ++i) {
      const double v = 785.0 * i / (side - 1);
      strip(i + 1) = gp_Pnt2d(0.02 * std::sin(0.1 * i), v);
      strip(2 * side - i) = gp_Pnt2d(3.0 + 0.02 * std::cos(0.1 * i), v);
    }
    const double tol = 1e-5;
    CHECK(indexed(strip, tol));
    CHECK(disagreements(strip, probe_points(strip, tol, random), tol) == 0);
  }
}

// The circles a point is in, tested one by one as BRepMesh_CircleInspector
// tests them.
std::set<int> circles_holding(const std::vector<std::pair<gp_XY, double>>& circles, const std::vector<bool>& deleted,
                              const gp_XY& point) {
  std::set<int> holding;
  const double sqTolerance = Precision::PConfusion() * Precision::PConfusion();
  for (std::size_t i = 0; i < circles.size(); ++i) {
    if (deleted[i]) {
      continue;
    }
    const double dx = point.X() - circles[i].first.X();
    const double dy = point.Y() - circles[i].first.Y();
    if (dx * dx + dy * dy - circles[i].second * circles[i].second <= sqTolerance) {
      holding.insert(static_cast<int>(i) + 1);
    }
  }
  return holding;
}

// Over a long box of 3 x 785 cut into cells about as long as wide: circles
// of small triangles, and huge ones centred far outside that reach in along
// a side or across the whole box. The circles found for each point are
// those it is in, before and after some of them are deleted.
void test_circles_found_as_one_by_one() {
  const occ::handle<NCollection_IncAllocator> allocator = new NCollection_IncAllocator();
  BRepMesh_CircleTool tool(64, allocator);
  const gp_XY boxMin(0.0, 0.0);
  const gp_XY boxMax(3.0, 785.0);
  tool.SetMinMaxSize(boxMin, boxMax);
  tool.SetCellSize(0.6, 0.7);
  Random random;
  std::vector<std::pair<gp_XY, double>> circles;
  for (int k = 0; k < 3000; ++k) {
    const gp_XY centre(3.0 * random.next(), 785.0 * random.next());
    circles.emplace_back(centre, 0.05 + 2.0 * random.next());
  }
  for (int k = 0; k < 200; ++k) {
    // Far to one side, reaching a little into the box along it.
    const double v = 785.0 * random.next();
    const double radius = 1e5 * (1.0 + random.next());
    const double reach = 0.5 * random.next();
    const bool left = (k % 2) == 0;
    circles.emplace_back(gp_XY(left ? reach - radius : 3.0 - reach + radius, v), radius);
  }
  for (int k = 0; k < 20; ++k) {
    // Far beyond an end, covering the box whole or most of it.
    const double radius = 1e5 * (1.0 + random.next());
    circles.emplace_back(gp_XY(1.5, 785.0 * random.next() + radius - 100.0 * random.next()), radius);
  }
  for (std::size_t i = 0; i < circles.size(); ++i) {
    tool.Bind(static_cast<int>(i) + 1, gp_Circ2d(gp_Ax2d(gp_Pnt2d(circles[i].first), gp_Dir2d(1.0, 0.0)),
                                                 circles[i].second));
  }
  std::vector<bool> deleted(circles.size(), false);
  int wrong = 0;
  int found = 0;
  for (int round = 0; round < 2; ++round) {
    for (int k = 0; k < 4000; ++k) {
      const gp_XY point(3.0 * random.next(), 785.0 * random.next());
      const std::set<int> expected = circles_holding(circles, deleted, point);
      std::set<int> got;
      const IMeshData::ListOfInteger& list = tool.Select(point);
      for (IMeshData::ListOfInteger::Iterator it(list); it.More(); it.Next()) {
        got.insert(it.Value());
      }
      found += static_cast<int>(got.size());
      wrong += got == expected ? 0 : 1;
    }
    for (std::size_t i = 0; i < circles.size(); i += 3) {
      tool.Delete(static_cast<int>(i) + 1);
      deleted[i] = true;
    }
  }
  std::printf("circles found for 8 000 points: %d in all, %d points differ\n", found, wrong);
  CHECK(found > 0);
  CHECK(wrong == 0);
}

// A helical strip of 160 turns, 800 mm long (a thread's flank, radii 6 to
// 8 mm, pitch 5 mm), as a B-spline surface through a grid of its points:
// meshed at 0.5 mm and 30 degrees (about the view's angles for such a face,
// whose edges it cuts by their size), its triangulation covers it (its area
// within 1 % of the surface's).
void test_long_helical_strip_meshed_whole() {
  const int turns = 160;
  const int steps = turns * 12;
  NCollection_Array2<gp_Pnt> grid(1, 4, 1, steps + 1);
  for (int i = 1; i <= 4; ++i) {
    const double radius = 6.0 + 2.0 * (i - 1) / 3.0;
    for (int j = 1; j <= steps + 1; ++j) {
      const double angle = 2.0 * test::kPi * (j - 1) / 12.0;
      grid(i, j) = gp_Pnt(radius * std::cos(angle), radius * std::sin(angle), 5.0 * (j - 1) / 12.0 + 0.5 * (i - 1));
    }
  }
  GeomAPI_PointsToBSplineSurface fit;
  fit.Interpolate(grid);
  CHECK(fit.IsDone());
  if (!fit.IsDone()) {
    return;
  }
  const occ::handle<Geom_BSplineSurface> surface = fit.Surface();
  const TopoDS_Face face = BRepBuilderAPI_MakeFace(surface, Precision::Confusion()).Face();
  const double area = port::area_of(face);
  BRepMesh_IncrementalMesh mesh(face, 0.5, false, 30.0 * test::kPi / 180.0, false);
  TopLoc_Location location;
  const occ::handle<Poly_Triangulation> triangulation = BRep_Tool::Triangulation(face, location);
  CHECK(!triangulation.IsNull());
  if (triangulation.IsNull()) {
    return;
  }
  double meshed = 0.0;
  for (int t = 1; t <= triangulation->NbTriangles(); ++t) {
    int a = 0;
    int b = 0;
    int c = 0;
    triangulation->Triangle(t).Get(a, b, c);
    const gp_Pnt pa = triangulation->Node(a);
    meshed += 0.5 * gp_Vec(pa, triangulation->Node(b)).Crossed(gp_Vec(pa, triangulation->Node(c))).Magnitude();
  }
  std::printf("helical strip of %d turns: area %.1f mm2, meshed %.1f mm2 in %d triangles\n", turns, area, meshed,
              triangulation->NbTriangles());
  CHECK(area > 0.0);
  CHECK(std::abs(meshed - area) <= 0.01 * area);
}

} // namespace

MITCAD_PORT_TEST("4726", test_classifier_answers_as_the_whole_polygon);
MITCAD_PORT_TEST("4726", test_circles_found_as_one_by_one);
MITCAD_PORT_TEST("4726", test_long_helical_strip_meshed_whole);
