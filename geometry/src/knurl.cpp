// SPDX-License-Identifier: MIT
#include "mitcad/geometry/knurl.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_MakeVertex.hxx>
#include <BRepBuilderAPI_Sewing.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepLib.hxx>
#include <BRepPrimAPI_MakeCylinder.hxx>
#include <BRepTools.hxx>
#include <BRep_Builder.hxx>
#include <BRep_Tool.hxx>
#include <Bnd_Box.hxx>
#include <GeomAPI_Interpolate.hxx>
#include <GeomAbs_CurveType.hxx>
#include <GeomAbs_Shape.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Geom2d_Line.hxx>
#include <Geom_BSplineCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_CylindricalSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <NCollection_HArray1.hxx>
#include <Precision.hxx>
#include <ShapeAnalysis_FreeBounds.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shell.hxx>
#include <TopoDS_Solid.hxx>
#include <TopoDS_Vertex.hxx>
#include <TopoDS_Wire.hxx>
#include <gp_Ax1.hxx>
#include <gp_Ax2.hxx>
#include <gp_Ax3.hxx>
#include <gp_Circ.hxx>
#include <gp_Cylinder.hxx>
#include <gp_Dir.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pln.hxx>
#include <gp_Pnt.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>
#include <gp_Vec.hxx>
#include <gp_XY.hxx>

#include "mitcad/geometry/boolean.hpp"
#include "mitcad/geometry/naming.hpp"
#include "mitcad/geometry/query.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

constexpr double kKnurlPi = 3.14159265358979323846;
// How near a flank keeps to its screw surface (mm): the rails it is ruled
// between are interpolated at steps of theta fine enough for this.
constexpr double kFlankExact = 1.0e-7;
// The tolerance the faces of the knurled surface are sewn with (mm): far
// above the flanks' approximation, far below its smallest edges.
constexpr double kKnurlSewing = 1.0e-5;
// The most a face of a diagonal knurl turns about the axis (radians): the
// band is cut across the axis into slabs so that no face winds round its
// cylinder.
constexpr double kMostTurn = kKnurlPi / 2.0;

// A face of the knurled surface over the band's developed coordinates
// (theta about the axis from the frame's X axis, z along the axis from the
// band's low end): on the face's own cylinder (`flat`, a tooth's top), or
// at the radius g0 + gt theta + gz z (a flank). Its corners run against the
// clock in (theta, z).
struct Piece {
  bool flat = false;
  double g0 = 0.0;
  double gt = 0.0;
  double gz = 0.0;
  std::vector<gp_XY> corners;
};

// A set of grooves: psi = theta + k z + c stays the same along each groove;
// the roots lie at psi = 2 alpha j.
struct Family {
  double k = 0.0;
  double c = 0.0;
};

// One face's band.
struct Band {
  // On the axis at the band's low end, Z along the axis, X the reference.
  gp_Ax3 frame;
  double radius = 0.0;
  double depth = 0.0;
  double length = 0.0;
  // The turn about the axis per length along a groove (tan(angle) / radius).
  double tau = 0.0;
  // Half the grooves' spacing about the axis, and half a groove's width
  // about the axis at the face.
  double alpha = 0.0;
  double half = 0.0;
  KnurlForm form = KnurlForm::Straight;
};

bool crossed(KnurlForm form) { return form == KnurlForm::CrossedRaised || form == KnurlForm::CrossedSunken; }

// Whether MITCAD_TRACE_KNURL is set (mitcad#4861).
bool tracing_knurl() {
  static const bool on = [] {
#ifdef _WIN32
    char* value = nullptr;
    std::size_t length = 0;
    if (_dupenv_s(&value, &length, "MITCAD_TRACE_KNURL") != 0 || value == nullptr) {
      return false;
    }
    const bool set = value[0] != '\0';
    std::free(value);
    return set;
#else
    const char* value = std::getenv("MITCAD_TRACE_KNURL");
    return value != nullptr && value[0] != '\0';
#endif
  }();
  return on;
}

// The phases of one face's knurl with MITCAD_TRACE_KNURL set (mitcad#4861):
// one line on standard error when the face is done (or has failed), each
// phase with the milliseconds since the one before, "knurl trace:
// band_found=0.4 pieces=<n> faces_built=... columns_sewn=... total=..."
// (docs/performance.md, "Knurls against a modelled thread").
class KnurlTrace {
public:
  KnurlTrace() : m_start(std::chrono::steady_clock::now()), m_last(m_start) {}
  KnurlTrace(const KnurlTrace&) = delete;
  KnurlTrace& operator=(const KnurlTrace&) = delete;
  ~KnurlTrace() {
    if (tracing_knurl()) {
      std::fprintf(stderr, "knurl trace:%s total=%s\n", m_line.c_str(), since(m_start).c_str());
    }
  }

  void mark(const char* phase) {
    if (tracing_knurl()) {
      m_line += ' ' + std::string(phase) + '=' + since(m_last);
      m_last = std::chrono::steady_clock::now();
    }
  }

  void count(const char* what, std::size_t n) {
    if (tracing_knurl()) {
      m_line += ' ' + std::string(what) + '=' + std::to_string(n);
    }
  }

private:
  static std::string since(std::chrono::steady_clock::time_point from) {
    char text[32];
    std::snprintf(text, sizeof text, "%.1f",
                  std::chrono::duration<double, std::milli>(std::chrono::steady_clock::now() - from).count());
    return text;
  }

  std::chrono::steady_clock::time_point m_start;
  std::chrono::steady_clock::time_point m_last;
  std::string m_line;
};

// The direction a knurl's first groove lies in: the X axis projected
// across the axis (Y for axes near X), as a thread's angle is measured.
gp_Dir reference_direction(const gp_Dir& along) {
  const gp_Vec x = std::abs(along.X()) > 0.9 ? gp_Vec(0, 1, 0) : gp_Vec(1, 0, 0);
  return gp_Dir(x - gp_Vec(along) * x.Dot(gp_Vec(along)));
}

// Twice the signed area of a polygon (positive against the clock).
double twice_area(const std::vector<gp_XY>& corners) {
  double sum = 0.0;
  const std::size_t n = corners.size();
  for (std::size_t i = 0; i < n; ++i) {
    const gp_XY& p = corners[i];
    const gp_XY& q = corners[(i + 1) % n];
    sum += p.X() * q.Y() - q.X() * p.Y();
  }
  return sum;
}

// The polygon on one side of z = `level`: at or above it with `above`, else
// at or below it.
std::vector<gp_XY> clipped(const std::vector<gp_XY>& corners, double level, bool above) {
  std::vector<gp_XY> kept;
  const std::size_t n = corners.size();
  for (std::size_t i = 0; i < n; ++i) {
    const gp_XY& p = corners[i];
    const gp_XY& q = corners[(i + 1) % n];
    const double fp = above ? level - p.Y() : p.Y() - level;
    const double fq = above ? level - q.Y() : q.Y() - level;
    if (fp <= 0.0) {
      kept.push_back(p);
    }
    if ((fp < 0.0 && fq > 0.0) || (fp > 0.0 && fq < 0.0)) {
      kept.push_back(p + (q - p) * (fp / (fp - fq)));
    }
  }
  return kept;
}

// Adds the piece cut to the band (0 <= z <= length), its corners that fall
// together made one; a piece of nothing is left out.
void add_piece(std::vector<Piece>& pieces, Piece piece, const Band& band) {
  const std::vector<gp_XY> inside =
      clipped(clipped(piece.corners, 0.0, true), band.length, false);
  // (Corners closer than this, in mm on the developed face, are one.)
  const auto apart = [&](const gp_XY& a, const gp_XY& b) {
    return std::hypot((a.X() - b.X()) * band.radius, a.Y() - b.Y()) > 1.0e-7;
  };
  std::vector<gp_XY> corners;
  for (const gp_XY& p : inside) {
    if (corners.empty() || apart(corners.back(), p)) {
      corners.push_back(p);
    }
  }
  while (corners.size() > 1 && !apart(corners.front(), corners.back())) {
    corners.pop_back();
  }
  if (corners.size() < 3) {
    return;
  }
  const double area = twice_area(corners) / 2.0;
  if (std::abs(area) * band.radius < 1.0e-10) {
    return;
  }
  if (area < 0.0) {
    std::reverse(corners.begin(), corners.end());
  }
  piece.corners = std::move(corners);
  pieces.push_back(std::move(piece));
}

// Where the band's ends lie against the corners of a crossed knurl's
// cells (mitcad#4614: no slivers): the shift along the axis of the cells
// that keeps every corner furthest from both ends of the band. The corners'
// heights repeat every alpha / tau.
double crossing_shift(const Band& band) {
  if (!crossed(band.form)) {
    return 0.0;
  }
  const double a = band.half;
  const double two = 2.0 * band.alpha;
  const double period = band.alpha / band.tau;
  const double offsets[] = {-a, 0.0, a, two - a, two};
  std::vector<double> levels;
  for (const double p : offsets) {
    for (const double q : offsets) {
      levels.push_back((q - p) / (2.0 * band.tau));
    }
  }
  double best = 0.0;
  double widest = -1.0;
  constexpr int kTries = 720;
  for (int i = 0; i < kTries; ++i) {
    const double shift = period * i / kTries;
    double gap = std::numeric_limits<double>::infinity();
    for (const double level : levels) {
      for (const double end : {0.0, band.length}) {
        const double x = shift + level - end;
        gap = std::min(gap, std::abs(x - period * std::round(x / period)));
      }
    }
    if (gap > widest + 1.0e-12) {
      widest = gap;
      best = shift;
    }
  }
  return best;
}

// The pieces of one column of teeth along the grooves (the others are it
// turned about the axis by multiples of 2 alpha): for a straight or
// diagonal knurl one spacing of the grooves across the band, for a crossed
// one the cells between two roots of the right-hand set.
std::vector<Piece> column(const Band& band, double shift) {
  const double R = band.radius;
  const double h = band.depth;
  const double a = band.half;
  const double two = 2.0 * band.alpha;
  const double tau = band.tau;
  const double length = band.length;
  std::vector<Piece> pieces;
  // A flank of a groove of `family` whose root lies at psi = `root`:
  // rising to the face away from it on the side `side` (+1 or -1).
  const auto flank = [&](const Family& family, double root, double side) {
    Piece piece;
    piece.gt = side * h / a;
    piece.gz = piece.gt * family.k;
    piece.g0 = R - h + piece.gt * (family.c - root);
    return piece;
  };
  const auto flat = [] {
    Piece piece;
    piece.flat = true;
    return piece;
  };
  if (!crossed(band.form)) {
    Family family;
    family.k = band.form == KnurlForm::DiagonalRight ? -tau : band.form == KnurlForm::DiagonalLeft ? tau : 0.0;
    const int slabs = std::max(1, static_cast<int>(std::ceil(std::abs(family.k) * length / kMostTurn)));
    for (int s = 0; s < slabs; ++s) {
      const double z0 = length * s / slabs;
      const double z1 = length * (s + 1) / slabs;
      const auto strip = [&](Piece piece, double p1, double p2) {
        piece.corners = {gp_XY(p1 - family.k * z0, z0), gp_XY(p2 - family.k * z0, z0),
                         gp_XY(p2 - family.k * z1, z1), gp_XY(p1 - family.k * z1, z1)};
        add_piece(pieces, std::move(piece), band);
      };
      strip(flank(family, 0.0, 1.0), 0.0, a);
      strip(flat(), a, two - a);
      strip(flank(family, two, -1.0), two - a, two);
    }
    return pieces;
  }
  // The right-hand set (A) and the left-hand one (B), their crossings
  // moved `shift` along the axis.
  Family right;
  right.k = -tau;
  right.c = tau * shift;
  Family left;
  left.k = tau;
  left.c = -tau * shift;
  // A cell given in (psi A, psi B).
  const auto cell = [&](Piece piece, std::initializer_list<gp_XY> corners) {
    for (const gp_XY& q : corners) {
      piece.corners.push_back(gp_XY((q.X() + q.Y()) / 2.0, shift + (q.Y() - q.X()) / (2.0 * tau)));
    }
    add_piece(pieces, std::move(piece), band);
  };
  const int first = static_cast<int>(std::floor((-a - 2.0 * tau * shift) / two)) - 2;
  const int last = static_cast<int>(std::ceil((two + 2.0 * tau * (length - shift)) / two)) + 2;
  for (int j = first; j <= last; ++j) {
    const double b0 = two * j;
    const double b1 = b0 + two;
    if (band.form == KnurlForm::CrossedRaised) {
      // A pyramid between the roots A 0 and 2 alpha, B b0 and b1: four
      // flanks round a flat top.
      cell(flank(right, 0.0, 1.0), {gp_XY(0, b0), gp_XY(a, b0 + a), gp_XY(a, b1 - a), gp_XY(0, b1)});
      cell(flank(right, two, -1.0), {gp_XY(two, b0), gp_XY(two, b1), gp_XY(two - a, b1 - a), gp_XY(two - a, b0 + a)});
      cell(flank(left, b0, 1.0), {gp_XY(0, b0), gp_XY(two, b0), gp_XY(two - a, b0 + a), gp_XY(a, b0 + a)});
      cell(flank(left, b1, -1.0), {gp_XY(two, b1), gp_XY(0, b1), gp_XY(a, b1 - a), gp_XY(two - a, b1 - a)});
      cell(flat(), {gp_XY(a, b0 + a), gp_XY(two - a, b0 + a), gp_XY(two - a, b1 - a), gp_XY(a, b1 - a)});
    } else {
      // A pocket where the roots A 0 and B b0 cross: four flanks down to
      // its point; the teeth's tops round it.
      cell(flank(right, 0.0, -1.0), {gp_XY(-a, b0 - a), gp_XY(0, b0), gp_XY(-a, b0 + a)});
      cell(flank(right, 0.0, 1.0), {gp_XY(a, b0 - a), gp_XY(a, b0 + a), gp_XY(0, b0)});
      cell(flank(left, b0, -1.0), {gp_XY(-a, b0 - a), gp_XY(a, b0 - a), gp_XY(0, b0)});
      cell(flank(left, b0, 1.0), {gp_XY(a, b0 + a), gp_XY(-a, b0 + a), gp_XY(0, b0)});
      cell(flat(), {gp_XY(-a, b0 + a), gp_XY(a, b0 + a), gp_XY(a, b1 - a), gp_XY(-a, b1 - a)});
      cell(flat(), {gp_XY(a, b0 - a), gp_XY(two - a, b0 - a), gp_XY(two - a, b1 - a), gp_XY(a, b1 - a)});
    }
  }
  return pieces;
}

// A point of the knurled surface at radius g.
gp_Pnt surface_point(const gp_Ax3& frame, double g, double theta, double z) {
  return frame.Location().Translated(gp_Vec(frame.XDirection()) * (g * std::cos(theta)) +
                                     gp_Vec(frame.YDirection()) * (g * std::sin(theta)) +
                                     gp_Vec(frame.Direction()) * z);
}

// The surface of a flank over theta0..theta1 and z0..z1 in its own
// parameters (u = theta, v = z): at fixed theta its radius is linear in z,
// so it is ruled between its curves at z0 and z1, each interpolated
// through the same thetas.
occ::handle<Geom_Surface> flank_surface(const Piece& piece, const Band& band, double theta0, double theta1,
                                        double z0, double z1) {
  // The fourth derivative of g cos(theta) is at most about 5 R (g's slope
  // in theta is about R): a cubic interpolation's error 5/384 step^4 of it.
  const double step = std::clamp(std::pow(kFlankExact * 384.0 / (25.0 * band.radius), 0.25), 0.001, 0.05);
  const int points = std::max(4, static_cast<int>(std::ceil((theta1 - theta0) / step)) + 1);
  const auto rail = [&](double z) {
    occ::handle<NCollection_HArray1<gp_Pnt>> values = new NCollection_HArray1<gp_Pnt>(1, points);
    occ::handle<NCollection_HArray1<double>> params = new NCollection_HArray1<double>(1, points);
    for (int i = 0; i < points; ++i) {
      const double theta = i + 1 == points ? theta1 : theta0 + (theta1 - theta0) * i / (points - 1);
      const double g = piece.g0 + piece.gt * theta + piece.gz * z;
      values->SetValue(i + 1, surface_point(band.frame, g, theta, z));
      params->SetValue(i + 1, theta);
    }
    GeomAPI_Interpolate interpolate(values, params, false, 1.0e-12);
    interpolate.Perform();
    if (!interpolate.IsDone()) {
      throw std::runtime_error("a flank of the knurl could not be built");
    }
    return interpolate.Curve();
  };
  const occ::handle<Geom_BSplineCurve> low = rail(z0);
  const occ::handle<Geom_BSplineCurve> high = rail(z1);
  if (low->NbPoles() != high->NbPoles() || low->NbKnots() != high->NbKnots()) {
    throw std::runtime_error("a flank of the knurl could not be built");
  }
  const int nu = low->NbPoles();
  NCollection_Array2<gp_Pnt> poles(1, nu, 1, 2);
  for (int i = 1; i <= nu; ++i) {
    poles.SetValue(i, 1, low->Pole(i));
    poles.SetValue(i, 2, high->Pole(i));
  }
  NCollection_Array1<double> vknots(1, 2);
  vknots.SetValue(1, z0);
  vknots.SetValue(2, z1);
  NCollection_Array1<int> vmults(1, 2);
  vmults.SetValue(1, 2);
  vmults.SetValue(2, 2);
  return new Geom_BSplineSurface(poles, low->Knots(), vknots, low->Multiplicities(), vmults, low->Degree(), 1);
}

// The face of a piece: its corners joined by straight lines in its
// surface's parameters (theta, z), the face's normal out of the material.
TopoDS_Face piece_face(const Piece& piece, const Band& band) {
  std::vector<gp_XY> corners = piece.corners;
  double theta0 = std::numeric_limits<double>::infinity();
  double theta1 = -theta0;
  double z0 = theta0;
  double z1 = -theta0;
  for (const gp_XY& p : corners) {
    theta0 = std::min(theta0, p.X());
    theta1 = std::max(theta1, p.X());
    z0 = std::min(z0, p.Y());
    z1 = std::max(z1, p.Y());
  }
  occ::handle<Geom_Surface> surface;
  if (piece.flat) {
    // On the cylinder itself: its parameters are (theta, z), its first
    // period from the face's start.
    const double turns = std::floor(theta0 / (2.0 * kKnurlPi));
    for (gp_XY& p : corners) {
      p.SetX(p.X() - turns * 2.0 * kKnurlPi);
    }
    surface = new Geom_CylindricalSurface(band.frame, band.radius);
  } else {
    if (!(z1 - z0 > 1.0e-9) || !(theta1 - theta0 > 1.0e-12)) {
      throw std::runtime_error("a flank of the knurl has no width");
    }
    surface = flank_surface(piece, band, theta0, theta1, z0, z1);
  }
  BRep_Builder builder;
  const std::size_t n = corners.size();
  std::vector<TopoDS_Vertex> vertices;
  vertices.reserve(n);
  for (const gp_XY& p : corners) {
    vertices.push_back(BRepBuilderAPI_MakeVertex(surface->Value(p.X(), p.Y())).Vertex());
  }
  TopoDS_Wire wire;
  builder.MakeWire(wire);
  for (std::size_t i = 0; i < n; ++i) {
    const gp_XY& from = corners[i];
    const gp_XY along = corners[(i + 1) % n] - from;
    const occ::handle<Geom2d_Line> line = new Geom2d_Line(gp_Pnt2d(from), gp_Dir2d(along));
    BRepBuilderAPI_MakeEdge edge(line, surface, vertices[i], vertices[(i + 1) % n], 0.0, along.Modulus());
    if (!edge.IsDone()) {
      throw std::runtime_error("an edge of the knurl could not be built");
    }
    builder.Add(wire, edge.Edge());
  }
  wire.Closed(true);
  TopoDS_Face face;
  builder.MakeFace(face, surface, Precision::Confusion());
  builder.Add(face, wire);
  BRepLib::BuildCurves3d(face, 1.0e-6, GeomAbs_C1, 14, 30);
  return face;
}

// The one shell the shapes sew into.
TopoDS_Shell sewn(const std::vector<TopoDS_Shape>& parts) {
  BRepBuilderAPI_Sewing sewing(kKnurlSewing);
  for (const TopoDS_Shape& part : parts) {
    sewing.Add(part);
  }
  sewing.Perform();
  TopoDS_Shell shell;
  int shells = 0;
  for (TopExp_Explorer e(sewing.SewedShape(), TopAbs_SHELL); e.More(); e.Next()) {
    shell = TopoDS::Shell(e.Current());
    ++shells;
  }
  if (shells != 1) {
    throw std::runtime_error("the knurl's faces do not close into one surface");
  }
  return shell;
}

// How far along the frame's axis a point lies.
double height_of(const gp_Ax3& frame, const gp_Pnt& p) {
  return gp_Vec(frame.Location(), p).Dot(gp_Vec(frame.Direction()));
}

// A planar end of the knurled band: inside its rim, `normal` out of the
// material, with the core's circle as its hole.
TopoDS_Face band_end(const TopoDS_Wire& rim, const TopoDS_Edge& circle, const gp_Pnt& at, const gp_Dir& normal,
                     const gp_Dir& x) {
  BRepBuilderAPI_MakeFace maker(gp_Pln(gp_Ax3(at, normal, x)), rim, true);
  if (!maker.IsDone()) {
    throw std::runtime_error("an end of the knurl could not be closed");
  }
  // The hole runs with the clock seen from the normal's side.
  const BRepAdaptor_Curve curve(circle);
  gp_Pnt p;
  gp_Vec tangent;
  curve.D1(curve.FirstParameter(), p, tangent);
  const gp_Vec radial(curve.Circle().Location(), p);
  const bool against_clock = (radial.Crossed(tangent).Dot(gp_Vec(normal)) > 0.0) == (circle.Orientation() != TopAbs_REVERSED);
  BRep_Builder builder;
  TopoDS_Wire hole;
  builder.MakeWire(hole);
  builder.Add(hole, against_clock ? circle.Reversed() : TopoDS_Shape(circle));
  hole.Closed(true);
  maker.Add(hole);
  if (!maker.IsDone()) {
    throw std::runtime_error("an end of the knurl could not be closed");
  }
  return maker.Face();
}

// The knurled band of a face: the ring between the radius `core` and the
// knurled surface over the band, its faces named after `face`.
ShapePtr knurled_band(const Band& band, double core, const std::string& feature, const std::string& face,
                      KnurlTrace& trace) {
  const double shift = crossing_shift(band);
  const std::vector<Piece> pieces = column(band, shift);
  if (pieces.empty()) {
    throw std::runtime_error("the knurl has no faces");
  }
  trace.count("pieces", pieces.size());
  std::vector<TopoDS_Shape> faces;
  faces.reserve(pieces.size());
  for (const Piece& piece : pieces) {
    faces.push_back(piece_face(piece, band));
  }
  trace.mark("faces_built");
  // One column, then the column turned round the axis.
  const TopoDS_Shell first = sewn(faces);
  trace.mark("column_sewn");
  const int teeth = static_cast<int>(std::lround(kKnurlPi / band.alpha));
  const gp_Ax1 axis(band.frame.Location(), band.frame.Direction());
  std::vector<TopoDS_Shape> columns{first};
  for (int k = 1; k < teeth; ++k) {
    gp_Trsf turn;
    turn.SetRotation(axis, 2.0 * band.alpha * k);
    columns.push_back(BRepBuilderAPI_Transform(first, turn, true).Shape());
  }
  trace.mark("columns_turned");
  const TopoDS_Shell skin = teeth == 1 ? first : sewn(columns);
  trace.mark("columns_sewn");

  // The skin's rims at both ends of the band.
  ShapeAnalysis_FreeBounds bounds(skin, 10.0 * kKnurlSewing, false, false);
  std::vector<std::pair<double, TopoDS_Wire>> rims;
  for (TopExp_Explorer w(bounds.GetClosedWires(), TopAbs_WIRE); w.More(); w.Next()) {
    const TopoDS_Wire wire = TopoDS::Wire(w.Current());
    TopExp_Explorer v(wire, TopAbs_VERTEX);
    if (!v.More()) {
      continue;
    }
    rims.emplace_back(height_of(band.frame, BRep_Tool::Pnt(TopoDS::Vertex(v.Current()))), wire);
  }
  if (rims.size() != 2) {
    throw std::runtime_error("the knurl's surface does not end in one rim at each end of its band");
  }
  std::sort(rims.begin(), rims.end(), [](const auto& p, const auto& q) { return p.first < q.first; });
  trace.mark("rims");

  // The core's side and its circles at both ends.
  const gp_Ax2 placement(band.frame.Location(), band.frame.Direction(), band.frame.XDirection());
  const TopoDS_Shape cylinder = BRepPrimAPI_MakeCylinder(placement, core, band.length).Shape();
  TopoDS_Face side;
  for (TopExp_Explorer f(cylinder, TopAbs_FACE); f.More(); f.Next()) {
    if (BRepAdaptor_Surface(TopoDS::Face(f.Current())).GetType() == GeomAbs_Cylinder) {
      side = TopoDS::Face(f.Current());
    }
  }
  TopoDS_Edge low_circle;
  TopoDS_Edge high_circle;
  for (TopExp_Explorer e(side, TopAbs_EDGE); e.More(); e.Next()) {
    const TopoDS_Edge edge = TopoDS::Edge(e.Current());
    const BRepAdaptor_Curve curve(edge);
    if (curve.GetType() != GeomAbs_Circle) {
      continue;
    }
    if (height_of(band.frame, curve.Value(curve.FirstParameter())) < band.length / 2.0) {
      low_circle = edge;
    } else {
      high_circle = edge;
    }
  }
  if (side.IsNull() || low_circle.IsNull() || high_circle.IsNull()) {
    throw std::runtime_error("the knurl's core could not be built");
  }
  const gp_Dir up = band.frame.Direction();
  const gp_Pnt top = band.frame.Location().Translated(gp_Vec(up) * band.length);
  const TopoDS_Face low_end = band_end(rims.front().second, low_circle, band.frame.Location(), up.Reversed(),
                                       band.frame.XDirection());
  const TopoDS_Face high_end = band_end(rims.back().second, high_circle, top, up, band.frame.XDirection());
  trace.mark("ends");

  // Whether the skin's faces face out of the material: a face's normal
  // against the radius.
  bool outward = true;
  {
    TopExp_Explorer f(skin, TopAbs_FACE);
    const TopoDS_Face sample = TopoDS::Face(f.Current());
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(sample, u0, u1, v0, v1);
    const BRepAdaptor_Surface surface(sample, false);
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    surface.D1((u0 + u1) / 2.0, (v0 + v1) / 2.0, p, du, dv);
    gp_Vec normal = du.Crossed(dv);
    if (sample.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    gp_Vec radial(band.frame.Location(), p);
    radial -= gp_Vec(up) * radial.Dot(gp_Vec(up));
    outward = normal.Dot(radial) > 0.0;
  }

  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> named;
  const std::string knurl = face_name(feature, "knurl", face);
  int k = 0;
  for (TopExp_Explorer f(skin, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Shape oriented = outward ? f.Current() : f.Current().Reversed();
    builder.Add(shell, oriented);
    named.push_back({oriented, {knurl + '#' + std::to_string(k++)}});
  }
  builder.Add(shell, low_end);
  builder.Add(shell, high_end);
  // The core's side faces the axis: out of the ring.
  builder.Add(shell, side.Reversed());
  named.push_back({low_end, {face_name(feature, "knurl_cap_low", face)}});
  named.push_back({high_end, {face_name(feature, "knurl_cap_high", face)}});
  named.push_back({side, {face_name(feature, "knurl_core", face)}});
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  BRepLib::OrientClosedSolid(solid);
  trace.mark("oriented");
  trace.count("faces", named.size());
  ShapePtr made = std::make_shared<Shape>(solid, named);
  trace.mark("band_named");
  // Measured once on the band (query.cpp's mass_properties keeps it): the
  // glued join's check of the volumes added up and the preview's queries
  // find it there instead of integrating the band's thousands of faces
  // again (mitcad#4861: the integral took about a second each time).
  if (!(volume(*made) > 0.0)) {
    throw std::runtime_error("the knurl's band does not close into a solid");
  }
  trace.mark("band_volume");
  return made;
}

// The ring the band's material is cut out of the body with: between the
// radii `inner` and `outer` over the band, its ends named
// knurl_end_low/high(<face>), its sides knurl_core(<face>) and
// knurl_outside(<face>).
ShapePtr band_ring(const Band& band, double inner, double outer, const std::string& feature,
                   const std::string& face) {
  const gp_Ax2 placement(band.frame.Location(), band.frame.Direction(), band.frame.XDirection());
  BRepAlgoAPI_Cut cut(BRepPrimAPI_MakeCylinder(placement, outer, band.length).Shape(),
                      BRepPrimAPI_MakeCylinder(placement, inner, band.length).Shape());
  if (!cut.IsDone() || cut.HasErrors()) {
    throw std::runtime_error("the knurl's ring could not be built");
  }
  std::vector<Shape::NamedFace> named;
  for (TopExp_Explorer f(cut.Shape(), TopAbs_FACE); f.More(); f.Next()) {
    const BRepAdaptor_Surface surface(TopoDS::Face(f.Current()));
    std::string role;
    if (surface.GetType() == GeomAbs_Plane) {
      role = height_of(band.frame, surface.Plane().Location()) < band.length / 2.0 ? "knurl_end_low" : "knurl_end_high";
    } else {
      role = surface.Cylinder().Radius() < (inner + outer) / 2.0 ? "knurl_core" : "knurl_outside";
    }
    named.push_back({f.Current(), {face_name(feature, role, face)}});
  }
  return std::make_shared<Shape>(cut.Shape(), named);
}

// One shape of the parts, their faces' names kept.
ShapePtr whole(const std::vector<ShapePtr>& parts) {
  if (parts.size() == 1) {
    return parts.front();
  }
  BRep_Builder builder;
  TopoDS_Compound compound;
  builder.MakeCompound(compound);
  std::vector<Shape::NamedFace> named;
  for (const ShapePtr& part : parts) {
    builder.Add(compound, part->occt());
    for (int i = 0; i < part->face_count(); ++i) {
      if (!part->face_names(i).empty()) {
        named.push_back({part->face(i), part->face_names(i)});
      }
    }
  }
  return std::make_shared<Shape>(compound, named);
}

// The band of `face` on `body`: the face's cylinder, its extent along the
// axis and the part the spec asks for.
Band band_of(const Shape& body, const KnurlSpec& spec, const KnurlFace& asked) {
  const std::string& ref = asked.face;
  const std::vector<int> found = body.find_faces(ref);
  if (found.empty()) {
    throw std::invalid_argument(no_face_error(ref));
  }
  const TopoDS_Face first = body.face(found.front());
  const BRepAdaptor_Surface surface(first, false);
  if (surface.GetType() != GeomAbs_Cylinder) {
    throw std::invalid_argument(face_error(ref, "the face is not cylindrical: a knurl goes on the round side of a shaft",
                                           "face " + ref + " is not cylindrical"));
  }
  const gp_Cylinder cylinder = surface.Cylinder();
  const double radius = cylinder.Radius();
  const gp_Dir along = cylinder.Axis().Direction();
  const gp_Pnt base = cylinder.Location();
  // Out of the material: away from the axis.
  {
    double u0 = 0.0;
    double u1 = 0.0;
    double v0 = 0.0;
    double v1 = 0.0;
    BRepTools::UVBounds(first, u0, u1, v0, v1);
    gp_Pnt p;
    gp_Vec du;
    gp_Vec dv;
    surface.D1((u0 + u1) / 2.0, (v0 + v1) / 2.0, p, du, dv);
    gp_Vec normal = du.Crossed(dv);
    if (first.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    gp_Vec radial(base, p);
    radial -= gp_Vec(along) * radial.Dot(gp_Vec(along));
    if (normal.Dot(radial) < 0.0) {
      throw std::invalid_argument(face_error(ref, "the face is a hole's wall: a knurl goes on the outside of a shaft",
                                             "face " + ref + " is a hole's wall"));
    }
  }
  // The face's extent along the axis (all its pieces, on one cylinder).
  gp_Trsf local;
  local.SetTransformation(gp_Ax3(base, along));
  Bnd_Box box;
  for (const int i : found) {
    const TopoDS_Face piece = body.face(i);
    const BRepAdaptor_Surface other(piece, false);
    if (other.GetType() != GeomAbs_Cylinder || std::abs(other.Cylinder().Radius() - radius) > 1.0e-6 * std::max(1.0, radius) ||
        !other.Cylinder().Axis().IsCoaxial(cylinder.Axis(), 1.0e-9, 1.0e-6)) {
      throw std::invalid_argument(face_error(ref, "the face's pieces do not lie on one cylinder",
                                             "the pieces of face " + ref + " do not lie on one cylinder"));
    }
    BRepBndLib::AddOptimal(BRepBuilderAPI_Transform(piece, local, true).Shape(), box, false, false);
  }
  double x0 = 0.0;
  double y0 = 0.0;
  double z0 = 0.0;
  double x1 = 0.0;
  double y1 = 0.0;
  double z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  double low = z0;
  double high = z1;
  if (!spec.full_length) {
    if (spec.high_end) {
      high = z1 - spec.offset;
      low = high - spec.length;
    } else {
      low = z0 + spec.offset;
      high = low + spec.length;
    }
    const double slack = 1.0e-6 * std::max(1.0, z1 - z0);
    if (low < z0 - slack || high > z1 + slack) {
      throw std::invalid_argument(face_error(ref, "the knurl runs past the end of the face",
                                             "the knurl runs past an end of face " + ref));
    }
    low = std::max(low, z0);
    high = std::min(high, z1);
  }
  if (!(high - low > 1.0e-3)) {
    throw std::invalid_argument(face_error(ref, "the face is too short for a knurl", "face " + ref + " is too short for a knurl"));
  }

  Band band;
  band.frame = gp_Ax3(base.Translated(gp_Vec(along) * low), along, reference_direction(along));
  band.radius = radius;
  band.depth = asked.depth;
  band.length = high - low;
  band.form = spec.form;
  band.tau = spec.form == KnurlForm::Straight ? 0.0 : std::tan(spec.angle) / radius;
  band.alpha = kKnurlPi / asked.teeth;
  // Developed, a groove is a 90-degree V: as wide across as twice its
  // depth, which about the axis is 2 depth / cos(angle) along the face's
  // circumference.
  const double cosine = spec.form == KnurlForm::Straight ? 1.0 : std::cos(spec.angle);
  band.half = asked.depth / (radius * cosine);
  if (!(band.half < band.alpha * (1.0 - 1.0e-6))) {
    throw std::invalid_argument(face_error(ref, "the knurl's grooves are too deep for their spacing round the face",
                                           "the grooves of the knurl on face " + ref + " are too deep for " +
                                               std::to_string(asked.teeth) + " teeth"));
  }
  return band;
}

void check_spec(const KnurlSpec& spec) {
  if (spec.faces.empty()) {
    throw std::invalid_argument("no faces to knurl");
  }
  if (spec.form != KnurlForm::Straight &&
      !(std::isfinite(spec.angle) && spec.angle > 0.0 && spec.angle < kKnurlPi / 3.0)) {
    throw std::invalid_argument("the knurl's grooves must lie at an angle of more than 0 and less than 60 degrees "
                                "to the axis");
  }
  if (!spec.full_length) {
    detail::require_positive("knurl length", spec.length);
    if (!(std::isfinite(spec.offset) && spec.offset >= 0.0)) {
      throw std::invalid_argument("the knurl's offset must not be negative");
    }
  }
  for (const KnurlFace& face : spec.faces) {
    if (face.teeth < 3) {
      throw std::invalid_argument("a knurl needs at least 3 teeth round the face");
    }
    detail::require_positive("knurl depth", face.depth);
  }
}

} // namespace

Knurled knurl(const Shape& body, const KnurlSpec& spec) {
  detail::require_surfaces(body.occt(), "knurl");
  check_spec(spec);
  return detail::run("knurl", [&]() -> Knurled {
    ShapePtr current = std::make_shared<Shape>(body);
    std::vector<ShapePtr> bands;
    for (const KnurlFace& asked : spec.faces) {
      KnurlTrace trace;
      const Band band = band_of(*current, spec, asked);
      // The ring of material the band replaces: from under the grooves'
      // roots to beyond the face.
      const double core = band.radius - 1.5 * band.depth;
      if (!(core > 0.1 * band.radius)) {
        throw std::invalid_argument(face_error(asked.face, "the face is too thin for a knurl this deep",
                                               "face " + asked.face + " is too thin for the knurl"));
      }
      trace.mark("band_found");
      const ShapePtr knurled = knurled_band(band, core, spec.feature, asked.face, trace);
      const ShapePtr ring = band_ring(band, core, band.radius + std::max(band.depth, 0.5), spec.feature, asked.face);
      trace.mark("ring");
      const BooleanResult cut = boolean(BooleanOp::Cut, {current.get()}, *ring);
      trace.mark("ring_cut");
      double left = 0.0;
      for (const BooleanPiece& piece : cut.pieces) {
        left += detail::volume_of(piece.shape->occt());
      }
      const double before = detail::volume_of(current->occt());
      const double expected = kKnurlPi * (band.radius * band.radius - core * core) * band.length;
      if (cut.touched.empty() || !cut.touched.front() ||
          std::abs(before - left - expected) > 1.0e-5 * expected + 2.0e-6 * std::abs(before)) {
        throw std::invalid_argument(face_error(
            asked.face,
            "the material under the face is not whole all round the knurl: a flat, a hole or a wall thinner than "
            "the knurl is deep",
            "the material under face " + asked.face + " is not whole all round the knurl's band"));
      }
      trace.mark("ring_cut_checked");
      // The knurled band glued in the ring's place.
      Bnd_Box reach;
      BRepBndLib::Add(knurled->occt(), reach);
      reach.Enlarge(1.0e-4);
      ShapePtr joined = knurled;
      bool glued = false;
      std::vector<ShapePtr> parts;
      for (const BooleanPiece& piece : cut.pieces) {
        Bnd_Box box;
        BRepBndLib::Add(piece.shape->occt(), box);
        if (box.IsOut(reach)) {
          parts.push_back(piece.shape);
          continue;
        }
        // The band lies in the ring the cut emptied (its volume checked
        // above): the two hold no material in common, so the join need not
        // search for any (mitcad#4861); the volumes must still add up.
        const std::optional<BooleanResult> join = glued_join(*piece.shape, *joined, true);
        if (!join || join->pieces.size() != 1) {
          throw std::runtime_error(face_error(asked.face, "the knurled band could not be joined to the body",
                                              "the knurled band of face " + asked.face +
                                                  " could not be joined to the body"));
        }
        joined = join->pieces.front().shape;
        glued = true;
      }
      if (!glued) {
        throw std::runtime_error("the knurled band does not touch the body");
      }
      trace.mark("joined");
      parts.push_back(joined);
      current = whole(parts);
      bands.push_back(knurled);
      trace.mark("whole");
    }
    return Knurled{current, whole(bands)};
  });
}

} // namespace mitcad::geometry
