// SPDX-License-Identifier: MIT
// Port patch 8050 (mitcad#8050): two roundings that meet on a long line are
// joined on it.
//
// A bar of 4 x 10 swept round an axis, its crest at 20 from it, its ends on
// planes through the axis; both edges of the crest rounded with the radius of
// the ball that touches the crest and both flanks. The two roundings meet on
// the crest's middle line, which the kernel puts on the second one's surface.
// Its general projection follows a line by 61 points, whatever the length, and
// gave nothing at six turns: the roundings were not joined and then found to
// intersect. Without the patch 0.75 and 1.5 turns are built all the same.
//
// test_crest_of_a_helix_consumed_by_two_roundings: 0.75, 1.5 and 6 turns. One
// valid solid, the crest gone, a face for each rounding, and the volume of the
// ball's section swept round.

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <string>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakePolygon.hxx>
#include <BRepBuilderAPI_MakeWire.hxx>
#include <BRepCheck_Result.hxx>
#include <BRepCheck_Status.hxx>
#include <BRepLib.hxx>
#include <BRepOffsetAPI_MakePipeShell.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <GeomAPI_ProjectPointOnCurve.hxx>
#include <Geom_Curve.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Surface.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp.hxx>
#include <gp_Ax3.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Lin2d.hxx>
#include <gp_Pnt2d.hxx>

#include "port_test.hpp"
#include "traced_walk.hpp"

namespace {

constexpr double kInner = 10.0;
constexpr double kCrest = 20.0;
constexpr double kWide = 4.0;
constexpr double kPitch = 74.5 / 6.0;
constexpr double kRise = kPitch / (2.0 * test::kPi); // along the axis, a radian

TopoDS_Shape bar(double turns) {
  BRepBuilderAPI_MakePolygon profile;
  profile.Add(gp_Pnt(kInner, 0, -kWide));
  profile.Add(gp_Pnt(kCrest, 0, -kWide));
  profile.Add(gp_Pnt(kCrest, 0, 0));
  profile.Add(gp_Pnt(kInner, 0, 0));
  profile.Close();
  const occ::handle<Geom_CylindricalSurface> cylinder = new Geom_CylindricalSurface(gp_Ax3(gp::XOY()), kCrest);
  const double length = turns * std::hypot(2.0 * test::kPi, kPitch);
  const occ::handle<Geom2d_TrimmedCurve> line = new Geom2d_TrimmedCurve(
      new Geom2d_Line(gp_Lin2d(gp_Pnt2d(0, 0), gp_Dir2d(2.0 * test::kPi, kPitch))), 0, length);
  TopoDS_Edge helix = BRepBuilderAPI_MakeEdge(line, cylinder).Edge();
  BRepLib::BuildCurves3d(helix, 1.0e-6);
  BRepOffsetAPI_MakePipeShell pipe(BRepBuilderAPI_MakeWire(helix).Wire());
  pipe.SetMode(gp_Dir(0, 0, 1));
  pipe.SetTolerance(1.0e-6, 1.0e-6, 1.0e-2);
  pipe.SetMaxSegments(400);
  pipe.Add(profile.Wire());
  pipe.Build();
  if (!pipe.IsDone() || !pipe.MakeSolid()) {
    return TopoDS_Shape();
  }
  return pipe.Shape();
}

// The crest's two long edges.
std::vector<TopoDS_Edge> crest_edges(const TopoDS_Shape& body) {
  std::vector<TopoDS_Edge> crest;
  for (const TopoDS_Edge& edge : port::edges_where(body, [](const gp_Pnt&) { return true; })) {
    const BRepAdaptor_Curve curve(edge);
    bool on = true;
    double low = 1.0e100, high = -1.0e100;
    for (int k = 0; k <= 8; ++k) {
      const gp_Pnt p = curve.Value(curve.FirstParameter() + (curve.LastParameter() - curve.FirstParameter()) * k / 8.0);
      on = on && std::abs(std::hypot(p.X(), p.Y()) - kCrest) < 1.0e-4;
      low = std::min(low, p.Z());
      high = std::max(high, p.Z());
    }
    if (on && high - low > 0.5 * kPitch) {
      crest.push_back(edge);
    }
  }
  return crest;
}

// Whether a face lies on the crest's cylinder.
bool has_crest_face(const TopoDS_Shape& shape) {
  for (TopExp_Explorer f(shape, TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    bool on = true;
    for (int i = 0; i <= 4; ++i) {
      for (int j = 0; j <= 4; ++j) {
        const gp_Pnt p =
            surface.Value(surface.FirstUParameter() + (surface.LastUParameter() - surface.FirstUParameter()) * i / 4.0,
                          surface.FirstVParameter() + (surface.LastVParameter() - surface.FirstVParameter()) * j / 4.0);
        on = on && std::abs(std::hypot(p.X(), p.Y()) - kCrest) < 1.0e-3;
      }
    }
    if (on) {
      return true;
    }
  }
  return false;
}

// The radius of the ball that touches the crest and both flanks, each flank the
// screw of a line across the axis.
double ball() {
  const auto to_flank = [](double at) {
    double best = 1.0e9;
    for (int i = -4000; i <= 4000; ++i) {
      const double t = 1.0e-5 * i;
      best = std::min(best, std::hypot(kRise * t + kWide / 2.0, at * std::sin(t)));
    }
    return best;
  };
  double low = 1.0, high = kWide / 2.0;
  for (int i = 0; i < 40; ++i) {
    const double r = (low + high) / 2.0;
    (to_flank(kCrest - r) > r ? low : high) = r;
  }
  return (low + high) / 2.0;
}

// What the roundings take: at each distance from the axis the rounding's half
// width in a plane through it, from the ball's circles that pass there.
double taken(double r, double turns) {
  const double at = kCrest - r;
  constexpr int kSteps = 4000;
  double sum = 0.0;
  for (int i = 0; i < kSteps; ++i) {
    const double s = (i + 0.5) / kSteps;
    const double out = at + r * (1.0 - s * s);
    double half = 0.0;
    for (int k = -400; k <= 400; ++k) {
      const double t = 1.0e-3 * k;
      const double left = r * r - out * out - at * at + 2.0 * out * at * std::cos(t);
      if (left >= 0.0) {
        half = std::max(half, kRise * t + std::sqrt(left));
      }
    }
    sum += (kWide - 2.0 * std::min(half, kWide / 2.0)) * out * 2.0 * r * s / kSteps;
  }
  return sum * 2.0 * test::kPi * turns;
}

// Printed when the rounding fails: each contour's pieces and contact lines on
// the crest, and how far the ends of one lie from the other's line, by a
// projection and to its nearer end.
void print_contacts(BRepFilletAPI_MakeFillet& fillet) {
  std::vector<occ::handle<Geom_Curve>> lines;
  for (int c = 1; c <= fillet.NbContours(); ++c) {
    const int pieces = fillet.NbComputedSurfaces(c);
    std::fprintf(stderr, "contour %d: state %d, %d pieces\n", c, static_cast<int>(fillet.StripeStatus(c)), pieces);
    for (int s = 1; s <= pieces; ++s) {
      const occ::handle<Geom_Surface> surface = fillet.ComputedSurface(c, s);
      if (surface.IsNull()) {
        continue;
      }
      double u0 = 0, u1 = 0, v0 = 0, v1 = 0;
      surface->Bounds(u0, u1, v0, v1);
      for (int border = 0; border < 4; ++border) {
        const occ::handle<Geom_Curve> line =
            border < 2 ? surface->UIso(border == 0 ? u0 : u1) : surface->VIso(border == 2 ? v0 : v1);
        const double first = line->FirstParameter(), last = line->LastParameter();
        double off = 0.0;
        for (int i = 0; i <= 200; ++i) {
          const gp_Pnt p = line->Value(first + (last - first) * i / 200.0);
          off = std::max(off, std::abs(std::hypot(p.X(), p.Y()) - kCrest));
        }
        if (off < 0.05) {
          const gp_Pnt a = line->Value(first), b = line->Value(last);
          std::fprintf(stderr, "  contact on the crest within %.2g: (%.6f %.6f %.6f) to (%.6f %.6f %.6f)\n", off, a.X(),
                       a.Y(), a.Z(), b.X(), b.Y(), b.Z());
          lines.push_back(line);
        }
      }
    }
  }
  if (lines.size() != 2) {
    return;
  }
  for (std::size_t k = 0; k < 2; ++k) {
    const occ::handle<Geom_Curve>& from = lines[k];
    const occ::handle<Geom_Curve>& onto = lines[1 - k];
    const gp_Pnt first = onto->Value(onto->FirstParameter()), last = onto->Value(onto->LastParameter());
    for (int i = 0; i <= 4; ++i) {
      const gp_Pnt p =
          from->Value(from->FirstParameter() + (from->LastParameter() - from->FirstParameter()) * i / 4.0);
      const GeomAPI_ProjectPointOnCurve foot(p, onto);
      std::fprintf(stderr, "  line %d at %d/4: nearest foot %.3g, nearer end %.3g\n", static_cast<int>(k) + 1, i,
                   foot.NbPoints() > 0 ? foot.LowerDistance() : -1.0, std::min(p.Distance(first), p.Distance(last)));
    }
  }
}

// Printed when the solid is not valid: each part's faults, on itself and in
// what it lies in, and each face's edges with their ends and tolerances. Gives
// the first few faults: the part's kind, its status and what it lies in.
std::string print_faults(const TopoDS_Shape& shape) {
  std::string first;
  if (shape.IsNull()) {
    return first;
  }
  const BRepCheck_Analyzer analyzer(shape);
  const TopAbs_ShapeEnum kinds[6] = {TopAbs_VERTEX, TopAbs_EDGE, TopAbs_WIRE, TopAbs_FACE, TopAbs_SHELL, TopAbs_SOLID};
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> all[6];
  int printed = 0;
  const auto print = [&](int kind, int number, BRepCheck_Status status, const std::string& in) {
    if (status == BRepCheck_NoError) {
      return;
    }
    std::fprintf(stderr, "  fault: kind %d #%d status %d%s\n", kind, number, static_cast<int>(status), in.c_str());
    if (printed < 4) {
      first += " " + std::to_string(kind) + ":" + std::to_string(static_cast<int>(status)) + in;
    }
    ++printed;
  };
  for (int k = 0; k < 6; ++k) {
    TopExp::MapShapes(shape, kinds[k], all[k]);
    for (int i = 1; i <= all[k].Extent() && printed < 40; ++i) {
      const occ::handle<BRepCheck_Result>& result = analyzer.Result(all[k](i));
      if (result.IsNull()) {
        continue;
      }
      for (const BRepCheck_Status status : result->Status()) {
        print(static_cast<int>(kinds[k]), i, status, "");
      }
      for (result->InitContextIterator(); result->MoreShapeInContext(); result->NextShapeInContext()) {
        for (const BRepCheck_Status status : result->StatusOnShape()) {
          print(static_cast<int>(kinds[k]), i, status,
                " in " + std::to_string(static_cast<int>(result->ContextualShape().ShapeType())));
        }
      }
    }
  }
  for (int f = 1; f <= all[3].Extent(); ++f) {
    const TopoDS_Face& face = TopoDS::Face(all[3](f));
    std::fprintf(stderr, "  face #%d: surface %d, tolerance %.2g\n", f,
                 static_cast<int>(BRepAdaptor_Surface(face, false).GetType()), BRep_Tool::Tolerance(face));
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
      const TopoDS_Edge& edge = TopoDS::Edge(e.Current());
      const TopoDS_Vertex from = TopExp::FirstVertex(edge, true), to = TopExp::LastVertex(edge, true);
      if (BRep_Tool::Degenerated(edge) || from.IsNull() || to.IsNull()) {
        continue;
      }
      const gp_Pnt a = BRep_Tool::Pnt(from), b = BRep_Tool::Pnt(to);
      std::fprintf(stderr, "    edge #%d: v%d (%.5f %.5f %.5f) to v%d (%.5f %.5f %.5f), tolerance %.2g\n",
                   all[1].FindIndex(edge), all[0].FindIndex(from), a.X(), a.Y(), a.Z(), all[0].FindIndex(to), b.X(),
                   b.Y(), b.Z(), BRep_Tool::Tolerance(edge));
    }
  }
  return first;
}

void test_crest_of_a_helix_consumed_by_two_roundings() {
  const double r = ball();
  for (const double turns : {0.75, 1.5, 6.0}) {
    const TopoDS_Shape body = bar(turns);
    CHECK(port::valid(body));
    const std::vector<TopoDS_Edge> crest = crest_edges(body);
    CHECK(crest.size() == 2);
    if (crest.size() != 2) {
      continue;
    }
    BRepFilletAPI_MakeFillet fillet(body);
    for (const TopoDS_Edge& edge : crest) {
      fillet.Add(r, edge);
    }
    TopoDS_Shape made;
    const std::string trace = port::traced_walk([&] { made = port::built(fillet, "fillet"); });
    const bool valid = port::valid(made);
    std::fprintf(stderr, "%g turns, radius %.9f: built %d, valid %d\n", turns, r, made.IsNull() ? 0 : 1, valid ? 1 : 0);
    CHECK(valid);
    if (!valid) {
      // (The build's own message is the trace's end.)
      std::fprintf(stderr, "%s\n", trace.size() > 6000 ? trace.substr(trace.size() - 6000).c_str() : trace.c_str());
      const std::string faults = print_faults(made);
      // (One line with what matters: a report quotes 300 characters of a failed check, not the rest.)
      std::string how = made.IsNull() ? "not built, " : "built, faults" + faults + ", ";
      try {
        how += "failure " + std::to_string(static_cast<int>(fillet.Failure())) + ", " +
               std::to_string(fillet.NbFaultyVertices()) + " faulty corners";
        if (fillet.NbFaultyVertices() > 0) {
          how += std::string(" (") + fillet.FailedCornerMessage(1).ToCString() + ")";
        }
        for (int c = 1; c <= fillet.NbContours(); ++c) {
          how += "; contour " + std::to_string(c) + ": state " +
                 std::to_string(static_cast<int>(fillet.StripeStatus(c))) + ", " +
                 std::to_string(fillet.NbComputedSurfaces(c)) + " pieces";
        }
      } catch (const Standard_Failure& failure) {
        how += std::string("; not read: ") + failure.what();
      }
      std::fprintf(stderr, "check failed: %g turns: %s\n", turns, how.c_str());
      // (The kernel's own account of joining the two, a line of it each.)
      for (std::size_t at = trace.find("fillet ride pair:"); at != std::string::npos;
           at = trace.find("fillet ride pair:", at + 1)) {
        const std::string line = trace.substr(at, trace.find('\n', at) - at);
        std::fprintf(stderr, "check failed: %g turns: %s\n", turns, line.c_str());
      }
      try {
        print_contacts(fillet);
      } catch (const Standard_Failure& failure) {
        std::fprintf(stderr, "  contacts not read: %s\n", failure.what());
      }
      continue;
    }
    const double removed = port::volume_of(body) - port::volume_of(made);
    std::fprintf(stderr, "  %d faces, %.6f removed, %.6f calculated, widest %.3g\n", port::count_of(made, TopAbs_FACE),
                 removed, taken(r, turns), port::max_tolerance(made));
    CHECK(port::count_of(made, TopAbs_SOLID) == 1);
    CHECK(port::count_of(made, TopAbs_FACE) == port::count_of(body, TopAbs_FACE) + 1);
    CHECK(!has_crest_face(made));
    CHECK_NEAR_TOL(removed, taken(r, turns), 3.0e-3 * std::max(1.0, turns));
  }
}

} // namespace

MITCAD_PORT_TEST("8050", test_crest_of_a_helix_consumed_by_two_roundings);
