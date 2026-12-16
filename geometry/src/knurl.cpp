// SPDX-License-Identifier: MIT
#include "mitcad/geometry/knurl.hpp"

#include <algorithm>
#include <chrono>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <limits>
#include <map>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <unordered_map>
#include <utility>
#include <vector>

#include <BRepAdaptor_Curve.hxx>
#include <BRepAdaptor_Surface.hxx>
#include <BRepAlgoAPI_Cut.hxx>
#include <BRepBndLib.hxx>
#include <BRepBuilderAPI_MakeEdge.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepBuilderAPI_Transform.hxx>
#include <BRepExtrema_DistShapeShape.hxx>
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
#include <NCollection_Map.hxx>
#include <Precision.hxx>
#include <TopAbs.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Compound.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Iterator.hxx>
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
// The tolerance of the knurled surface's edges (mm): far above the flanks'
// approximation and the curves built on them (1e-6), far below its
// smallest edges (1e-4); its corners twice that.
constexpr double kKnurlEdge = 1.0e-5;
constexpr double kKnurlCorner = 2.0e-5;
// Corners of the developed band closer than this (mm) are one.
constexpr double kSameCorner = 1.0e-7;
// How far beyond the knurl's top (mm) a flat face at an end of the band
// keeps its other edges for the knurled surface's rim to be set into it.
constexpr double kClearOfTeeth = 1.0e-4;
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
// band_found=0.4 pieces=<n> skin_built=... faces=<n> rims=... total=..."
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

// Each corner of a piece that lies inside a side of another piece, of this
// column or of the next one round the axis (2 alpha away), made a corner of
// that side too: each face then meets its neighbours along whole edges
// (a flat between sunken points runs along the sides of two flanks).
void conform(std::vector<Piece>& pieces, const Band& band) {
  const double two = 2.0 * band.alpha;
  const double R = band.radius;
  std::vector<gp_XY> points;
  for (const Piece& piece : pieces) {
    for (const gp_XY& p : piece.corners) {
      points.push_back(p);
      points.emplace_back(p.X() + two, p.Y());
      points.emplace_back(p.X() - two, p.Y());
    }
  }
  for (Piece& piece : pieces) {
    std::vector<gp_XY> corners;
    const std::size_t n = piece.corners.size();
    for (std::size_t i = 0; i < n; ++i) {
      const gp_XY& p = piece.corners[i];
      const gp_XY& q = piece.corners[(i + 1) % n];
      corners.push_back(p);
      // In mm on the developed face.
      const double dx = (q.X() - p.X()) * R;
      const double dy = q.Y() - p.Y();
      const double length = std::hypot(dx, dy);
      std::vector<std::pair<double, gp_XY>> inside;
      for (const gp_XY& s : points) {
        const double ex = (s.X() - p.X()) * R;
        const double ey = s.Y() - p.Y();
        const double along = (ex * dx + ey * dy) / length;
        if (along < kSameCorner || along > length - kSameCorner ||
            std::abs(ex * dy - ey * dx) / length > kSameCorner) {
          continue;
        }
        inside.emplace_back(along, s);
      }
      std::sort(inside.begin(), inside.end(), [](const auto& a, const auto& b) { return a.first < b.first; });
      double last = 0.0;
      for (const auto& [along, s] : inside) {
        if (along - last > kSameCorner) {
          corners.push_back(s);
          last = along;
        }
      }
    }
    piece.corners = std::move(corners);
  }
}

// The knurled surface of a band: its faces, normals out of the material,
// sharing their edges, and its rims at both ends of the band.
struct Skin {
  std::vector<TopoDS_Face> faces;
  // The rims at the band's low and high ends in order round the axis, each
  // edge the other way round from the skin's (as the flat face beside the
  // skin along the rim runs it).
  TopoDS_Wire low;
  TopoDS_Wire high;
};

// The knurled surface of a band, built without sewing (mitcad#4950): the
// first column of teeth's faces on surfaces of their own, the other columns
// the same surfaces and curves placed by turns about the axis. Each edge
// between two faces is made once and used by both, the edges between two
// columns too: a corner on a column's right-hand side is the next column's
// corner on its left-hand side, 2 alpha back in that column's coordinates.
Skin knurled_skin(const Band& band, KnurlTrace& trace) {
  std::vector<Piece> pieces = column(band, crossing_shift(band));
  if (pieces.empty()) {
    throw std::runtime_error("the knurl has no faces");
  }
  conform(pieces, band);
  trace.count("pieces", pieces.size());
  const double R = band.radius;
  const double two = 2.0 * band.alpha;
  const int teeth = static_cast<int>(std::lround(kKnurlPi / band.alpha));
  const auto same = [R](const gp_XY& a, const gp_XY& b) {
    return std::abs(a.X() - b.X()) * R + std::abs(a.Y() - b.Y()) < kSameCorner;
  };

  // The first column's corners, each once, and each piece's corners by them.
  std::vector<gp_XY> corners;
  std::vector<std::vector<int>> at(pieces.size());
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    for (const gp_XY& p : pieces[i].corners) {
      int found = -1;
      for (std::size_t v = 0; v < corners.size() && found < 0; ++v) {
        if (same(corners[v], p)) {
          found = static_cast<int>(v);
        }
      }
      if (found < 0) {
        found = static_cast<int>(corners.size());
        corners.push_back(p);
      }
      at[i].push_back(found);
    }
  }
  const int count = static_cast<int>(corners.size());
  // Of a corner on the column's right-hand side, the next column's corner
  // it is; -1 for the others.
  std::vector<int> next(corners.size(), -1);
  for (int v = 0; v < count; ++v) {
    const gp_XY back(corners[static_cast<std::size_t>(v)].X() - two, corners[static_cast<std::size_t>(v)].Y());
    for (int w = 0; w < count && next[static_cast<std::size_t>(v)] < 0; ++w) {
      if (same(corners[static_cast<std::size_t>(w)], back)) {
        next[static_cast<std::size_t>(v)] = w;
      }
    }
  }
  // The number round the whole band of corner v of column c.
  const auto global = [&](int c, int v) {
    const int partner = next[static_cast<std::size_t>(v)];
    return partner >= 0 ? ((c + 1) % teeth) * count + partner : c * count + v;
  };

  // The first column's sides, each once: from its first corner to its
  // second as the piece it was first met on runs it.
  struct Side {
    int from = 0;
    int to = 0;
    std::size_t piece = 0;
  };
  std::vector<Side> sides;
  std::map<std::pair<int, int>, int> side_at;
  std::vector<std::vector<int>> sides_of(pieces.size());
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    const std::size_t n = at[i].size();
    for (std::size_t k = 0; k < n; ++k) {
      const int a = at[i][k];
      const int b = at[i][(k + 1) % n];
      const auto added = side_at.emplace(std::make_pair(std::min(a, b), std::max(a, b)), static_cast<int>(sides.size()));
      if (added.second) {
        sides.push_back({a, b, i});
      }
      sides_of[i].push_back(added.first->second);
    }
  }
  // Of a side on the column's right-hand side, the next column's side it
  // is; -1 for the others.
  std::vector<int> next_side(sides.size(), -1);
  for (std::size_t s = 0; s < sides.size(); ++s) {
    const int a = next[static_cast<std::size_t>(sides[s].from)];
    const int b = next[static_cast<std::size_t>(sides[s].to)];
    if (a >= 0 && b >= 0) {
      const auto found = side_at.find(std::make_pair(std::min(a, b), std::max(a, b)));
      if (found != side_at.end()) {
        next_side[s] = found->second;
      }
    }
  }

  // Each piece's surface and where its corners lie in the surface's
  // parameters (theta, z): a flat on the cylinder itself, from its first
  // period on.
  std::vector<occ::handle<Geom_Surface>> surfaces(pieces.size());
  std::vector<double> period(pieces.size(), 0.0);
  for (std::size_t i = 0; i < pieces.size(); ++i) {
    const Piece& piece = pieces[i];
    double theta0 = std::numeric_limits<double>::infinity();
    double theta1 = -theta0;
    double z0 = theta0;
    double z1 = -theta0;
    for (const gp_XY& p : piece.corners) {
      theta0 = std::min(theta0, p.X());
      theta1 = std::max(theta1, p.X());
      z0 = std::min(z0, p.Y());
      z1 = std::max(z1, p.Y());
    }
    if (piece.flat) {
      period[i] = std::floor(theta0 / (2.0 * kKnurlPi)) * 2.0 * kKnurlPi;
      surfaces[i] = new Geom_CylindricalSurface(band.frame, R);
    } else {
      if (!(z1 - z0 > 1.0e-9) || !(theta1 - theta0 > 1.0e-12)) {
        throw std::runtime_error("a flank of the knurl has no width");
      }
      surfaces[i] = flank_surface(piece, band, theta0, theta1, z0, z1);
    }
  }
  const auto uv = [&](std::size_t i, int v) {
    const gp_XY& p = corners[static_cast<std::size_t>(v)];
    return gp_Pnt2d(p.X() - period[i], p.Y());
  };
  const auto radius_at = [&](std::size_t i, int v) {
    const Piece& piece = pieces[i];
    const gp_XY& p = corners[static_cast<std::size_t>(v)];
    return piece.flat ? R : piece.g0 + piece.gt * p.X() + piece.gz * p.Y();
  };

  BRep_Builder builder;
  // The first column's curve of a side, on the surface of the piece it was
  // first met on, in the parameter of its line from its first corner.
  std::vector<occ::handle<Geom_Curve>> curves(sides.size());
  std::vector<double> lengths(sides.size(), 0.0);
  const auto curve_of = [&](std::size_t s) -> const occ::handle<Geom_Curve>& {
    if (curves[s].IsNull()) {
      const Side& side = sides[s];
      const gp_Pnt2d from = uv(side.piece, side.from);
      const gp_Pnt2d to = uv(side.piece, side.to);
      lengths[s] = from.Distance(to);
      TopoDS_Edge edge;
      builder.MakeEdge(edge);
      const occ::handle<Geom2d_Curve> line = new Geom2d_Line(from, gp_Dir2d(to.XY() - from.XY()));
      builder.UpdateEdge(edge, line, surfaces[side.piece], TopLoc_Location(), kKnurlEdge);
      builder.Range(edge, 0.0, lengths[s]);
      TopLoc_Location location;
      double first = 0.0;
      double last = 0.0;
      if (BRepLib::BuildCurve3d(edge, 1.0e-6, GeomAbs_C1, 14, 30)) {
        curves[s] = BRep_Tool::Curve(edge, location, first, last);
      }
      if (curves[s].IsNull() || !location.IsIdentity()) {
        throw std::runtime_error("an edge of the knurl could not be built");
      }
    }
    return curves[s];
  };

  // Each column's turn about the axis.
  std::vector<TopLoc_Location> turns(static_cast<std::size_t>(teeth));
  const gp_Ax1 axis(band.frame.Location(), band.frame.Direction());
  for (int c = 1; c < teeth; ++c) {
    gp_Trsf turn;
    turn.SetRotation(axis, two * c);
    turns[static_cast<std::size_t>(c)] = TopLoc_Location(turn);
  }
  std::vector<TopoDS_Vertex> vertices(static_cast<std::size_t>(teeth) * corners.size());
  const auto vertex = [&](int c, int v, std::size_t piece) {
    TopoDS_Vertex& made = vertices[static_cast<std::size_t>(global(c, v))];
    if (made.IsNull()) {
      const gp_XY& p = corners[static_cast<std::size_t>(v)];
      builder.MakeVertex(made, surface_point(band.frame, radius_at(piece, v), p.X() + two * c, p.Y()), kKnurlCorner);
    }
    return made;
  };
  // An edge made: from its first corner to its second (numbers round the
  // band), the faces that run it and how many of them run it that way, and
  // whether it lies on a rim.
  struct Made {
    TopoDS_Edge edge;
    int from = 0;
    int to = 0;
    int runs = 0;
    int forward = 0;
    bool rim = false;
  };
  std::vector<Made> edges;
  std::unordered_map<std::int64_t, std::size_t> edge_at;
  // How the skin runs an edge of a rim.
  struct RimRun {
    std::size_t edge = 0;
    bool forward = true;
    int from = 0;
    int to = 0;
  };
  std::vector<RimRun> rims[2];
  const auto at_level = [&](int v, double z) { return std::abs(corners[static_cast<std::size_t>(v)].Y() - z) < kSameCorner; };
  const std::int64_t all = static_cast<std::int64_t>(teeth) * count;

  Skin skin;
  skin.faces.reserve(static_cast<std::size_t>(teeth) * pieces.size());
  for (int c = 0; c < teeth; ++c) {
    const TopLoc_Location& turn = turns[static_cast<std::size_t>(c)];
    for (std::size_t i = 0; i < pieces.size(); ++i) {
      TopoDS_Face face;
      builder.MakeFace(face, surfaces[i], turn, Precision::Confusion());
      TopoDS_Wire wire;
      builder.MakeWire(wire);
      const std::size_t n = at[i].size();
      for (std::size_t k = 0; k < n; ++k) {
        const int a = at[i][k];
        const int b = at[i][(k + 1) % n];
        const int ga = global(c, a);
        const int gb = global(c, b);
        const std::int64_t key = std::min(ga, gb) * all + std::max(ga, gb);
        auto found = edge_at.find(key);
        if (found == edge_at.end()) {
          // The first column's side it is, turned to its column (a side on
          // the right-hand side is made as the next column's).
          std::size_t s = static_cast<std::size_t>(sides_of[i][k]);
          int sc = c;
          if (next_side[s] >= 0) {
            s = static_cast<std::size_t>(next_side[s]);
            sc = (c + 1) % teeth;
          }
          const Side& side = sides[s];
          Made made;
          builder.MakeEdge(made.edge, curve_of(s), turns[static_cast<std::size_t>(sc)], kKnurlEdge);
          builder.Range(made.edge, 0.0, lengths[s]);
          builder.Add(made.edge, vertex(sc, side.from, side.piece).Oriented(TopAbs_FORWARD));
          builder.Add(made.edge, vertex(sc, side.to, side.piece).Oriented(TopAbs_REVERSED));
          made.from = global(sc, side.from);
          made.to = global(sc, side.to);
          made.rim = (at_level(a, 0.0) && at_level(b, 0.0)) || (at_level(a, band.length) && at_level(b, band.length));
          found = edge_at.emplace(key, edges.size()).first;
          edges.push_back(made);
        }
        Made& made = edges[found->second];
        const bool forward = made.from == ga && made.to == gb;
        if (!forward && !(made.from == gb && made.to == ga)) {
          throw std::runtime_error("the knurl's faces do not close into one surface");
        }
        // The face's curve of the edge: its side's line in the face's
        // parameters, from the edge's first corner.
        const gp_Pnt2d start = uv(i, forward ? a : b);
        const gp_Pnt2d end = uv(i, forward ? b : a);
        const occ::handle<Geom2d_Curve> line = new Geom2d_Line(start, gp_Dir2d(end.XY() - start.XY()));
        builder.UpdateEdge(made.edge, line, surfaces[i], turn, kKnurlEdge);
        builder.Add(wire, forward ? TopoDS_Shape(made.edge) : made.edge.Reversed());
        ++made.runs;
        made.forward += forward ? 1 : 0;
        if (made.rim) {
          rims[at_level(a, 0.0) ? 0 : 1].push_back({found->second, forward, ga, gb});
        }
      }
      wire.Closed(true);
      builder.Add(face, wire);
      skin.faces.push_back(face);
    }
  }
  // Closed but for the rims: every other edge run once each way.
  for (const Made& made : edges) {
    if (made.rim ? made.runs != 1 : (made.runs != 2 || made.forward != 1)) {
      throw std::runtime_error("the knurl's faces do not close into one surface");
    }
  }
  trace.mark("skin_built");
  trace.count("faces", skin.faces.size());

  // Whether the faces face out of the material: a face's normal against
  // the radius.
  bool outward = true;
  {
    const TopoDS_Face& sample = skin.faces.front();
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
    gp_Vec radial(band.frame.Location(), p);
    radial -= gp_Vec(band.frame.Direction()) * radial.Dot(gp_Vec(band.frame.Direction()));
    outward = du.Crossed(dv).Dot(radial) > 0.0;
  }

  // A rim: its edges the other way round from the skin's runs, each from
  // where the skin's run ends to where it starts, in order.
  const auto rim_wire = [&](const std::vector<RimRun>& runs) {
    std::unordered_map<int, std::size_t> ending;
    for (std::size_t r = 0; r < runs.size(); ++r) {
      if (!ending.emplace(runs[r].to, r).second) {
        throw std::runtime_error("the knurl's surface does not end in one rim at each end of its band");
      }
    }
    TopoDS_Wire wire;
    builder.MakeWire(wire);
    std::vector<bool> taken(runs.size(), false);
    std::size_t r = 0;
    for (std::size_t n = 0; n < runs.size(); ++n) {
      const auto found = ending.find(runs[r].from);
      if (taken[r] || found == ending.end()) {
        throw std::runtime_error("the knurl's surface does not end in one rim at each end of its band");
      }
      taken[r] = true;
      const TopoDS_Edge& edge = edges[runs[r].edge].edge;
      builder.Add(wire, runs[r].forward ? edge.Reversed() : TopoDS_Shape(edge));
      r = found->second;
    }
    if (runs.empty() || r != 0) {
      throw std::runtime_error("the knurl's surface does not end in one rim at each end of its band");
    }
    wire.Closed(true);
    return wire;
  };
  skin.low = rim_wire(rims[0]);
  skin.high = rim_wire(rims[1]);
  if (!outward) {
    for (TopoDS_Face& face : skin.faces) {
      face.Reverse();
    }
    skin.low.Reverse();
    skin.high.Reverse();
  }
  trace.mark("rims");
  return skin;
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

// The knurled band of a face alone, the ring between the radius `core` and
// the knurled skin closed by flat ends: the panel's preview, and the tool
// the glued join puts into the body. With `named` its faces are named
// after `face` (the glued join carries the names into the body).
ShapePtr band_solid(const Band& band, double core, const Skin& skin, bool named, const std::string& feature,
                    const std::string& face) {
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
  // The skin's rims run against the clock seen from each end's normal, out
  // of the material: the ends' outer edges.
  const TopoDS_Face low_end = band_end(skin.low, low_circle, band.frame.Location(), up.Reversed(),
                                       band.frame.XDirection());
  const TopoDS_Face high_end = band_end(skin.high, high_circle, top, up, band.frame.XDirection());

  // Oriented as built: the skin's faces and the ends face out of the
  // material, the core's side faces the axis (out of the ring).
  BRep_Builder builder;
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> names;
  const std::string knurl = face_name(feature, "knurl", face);
  for (std::size_t k = 0; k < skin.faces.size(); ++k) {
    builder.Add(shell, skin.faces[k]);
    if (named) {
      names.push_back({skin.faces[k], {knurl + '#' + std::to_string(k)}});
    }
  }
  builder.Add(shell, low_end);
  builder.Add(shell, high_end);
  builder.Add(shell, side.Reversed());
  if (named) {
    names.push_back({low_end, {face_name(feature, "knurl_cap_low", face)}});
    names.push_back({high_end, {face_name(feature, "knurl_cap_high", face)}});
    names.push_back({side, {face_name(feature, "knurl_core", face)}});
  }
  shell.Closed(true);
  TopoDS_Solid solid;
  builder.MakeSolid(solid);
  builder.Add(solid, shell);
  return std::make_shared<Shape>(solid, names);
}

// How near the band's axis a shape comes (mm).
double nearest_to_axis(const TopoDS_Shape& shape, const Band& band) {
  const gp_Vec up(band.frame.Direction());
  const double reach = band.length + band.radius + 1.0;
  const TopoDS_Edge axis = BRepBuilderAPI_MakeEdge(band.frame.Location().Translated(up * -reach),
                                                   band.frame.Location().Translated(up * (band.length + reach)))
                               .Edge();
  BRepExtrema_DistShapeShape distance(shape, axis);
  return distance.IsDone() ? distance.Value() : 0.0;
}

using ShapeSet = NCollection_Map<TopoDS_Shape, TopTools_ShapeMapHasher>;

// The knurled body built at once (mitcad#4950): `piece`, the cut's piece
// at the band, without its faces on the core's cylinder, its flat face at
// each end of the band with the skin's rim in the place of the core's
// circle, and the skin. The rims are the edges the skin and those faces
// share, so nothing is glued, merged or checked again. The faces keep
// their names; the skin's are knurl(<face>)#<k>.
//
// None when the band's ends do not meet the piece that way: when the
// core's circle at an end is not the edge of one flat face across the axis,
// or the face looks into the band and its other edges come within reach
// of the knurl's top (the face's cylinder going on past the band: the
// teeth's tops would meet it along its edge). The glued join builds those.
std::optional<ShapePtr> knurled_piece(const Shape& piece, const Band& band, double core, const Skin& skin,
                                      const std::string& knurl) {
  TopoDS_Shape solid;
  int solids = 0;
  for (TopExp_Explorer s(piece.occt(), TopAbs_SOLID); s.More(); s.Next()) {
    solid = s.Current();
    ++solids;
  }
  if (solids != 1) {
    return std::nullopt;
  }
  const gp_Dir up = band.frame.Direction();
  const gp_Ax1 axis(band.frame.Location(), up);
  const double slack = 1.0e-6 * std::max(1.0, band.length);
  const auto height_in_band = [&](const TopoDS_Shape& shape) {
    for (TopExp_Explorer v(shape, TopAbs_VERTEX); v.More(); v.Next()) {
      const double h = height_of(band.frame, BRep_Tool::Pnt(TopoDS::Vertex(v.Current())));
      if (h < -slack || h > band.length + slack) {
        return false;
      }
    }
    return true;
  };

  // The faces on the core's cylinder, their edges and the shell they lie in.
  ShapeSet core_faces;
  ShapeSet core_edges;
  TopoDS_Shape outer;
  std::vector<TopoDS_Shape> shells;
  for (TopoDS_Iterator s(solid); s.More(); s.Next()) {
    if (s.Value().ShapeType() != TopAbs_SHELL) {
      return std::nullopt;
    }
    shells.push_back(s.Value());
    for (TopExp_Explorer f(s.Value(), TopAbs_FACE); f.More(); f.Next()) {
      const TopoDS_Face& face = TopoDS::Face(f.Current());
      const BRepAdaptor_Surface surface(face, false);
      if (surface.GetType() != GeomAbs_Cylinder ||
          std::abs(surface.Cylinder().Radius() - core) > 1.0e-6 * std::max(1.0, core) ||
          !surface.Cylinder().Axis().IsCoaxial(axis, 1.0e-9, 1.0e-6) || !height_in_band(face)) {
        continue;
      }
      if (!outer.IsNull() && !outer.IsSame(s.Value())) {
        return std::nullopt;
      }
      outer = s.Value();
      core_faces.Add(face);
      for (TopExp_Explorer e(face, TopAbs_EDGE); e.More(); e.Next()) {
        core_edges.Add(e.Current());
      }
    }
  }
  if (outer.IsNull()) {
    return std::nullopt;
  }

  // The flat faces across the axis at the band's low and high ends that the
  // core's circles bound.
  TopoDS_Face ends[2];
  for (TopExp_Explorer f(outer, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Face& face = TopoDS::Face(f.Current());
    if (core_faces.Contains(face)) {
      continue;
    }
    bool bounded = false;
    for (TopExp_Explorer e(face, TopAbs_EDGE); e.More() && !bounded; e.Next()) {
      bounded = core_edges.Contains(e.Current());
    }
    if (!bounded) {
      continue;
    }
    const BRepAdaptor_Surface surface(face, false);
    if (surface.GetType() != GeomAbs_Plane || !surface.Plane().Axis().Direction().IsParallel(up, 1.0e-9)) {
      return std::nullopt;
    }
    const double h = height_of(band.frame, surface.Plane().Location());
    const int end = std::abs(h) <= slack ? 0 : std::abs(h - band.length) <= slack ? 1 : -1;
    if (end < 0 || !ends[end].IsNull()) {
      return std::nullopt;
    }
    ends[end] = face;
  }
  if (ends[0].IsNull() || ends[1].IsNull()) {
    return std::nullopt;
  }

  // Each end face with the skin's rim for the core's circle. A face that
  // looks into the band (the body goes on past it) keeps the rim as a hole
  // and must keep its other edges clear of the teeth; one that looks away
  // (the body ends with the band) has the rim round it. The rim runs the
  // way the skin's material asks, which is the core's circle's way in both.
  BRep_Builder builder;
  TopoDS_Face renewed[2];
  for (int end = 0; end < 2; ++end) {
    const TopoDS_Face& face = ends[end];
    const BRepAdaptor_Surface surface(face, false);
    gp_Dir normal = surface.Plane().Axis().Direction();
    if (face.Orientation() == TopAbs_REVERSED) {
      normal.Reverse();
    }
    const bool into_band = (normal.Dot(up) > 0.0) == (end == 0);
    renewed[end] = TopoDS::Face(face.EmptyCopied());
    int circles = 0;
    for (TopoDS_Iterator w(face); w.More(); w.Next()) {
      const TopoDS_Shape& wire = w.Value();
      if (wire.ShapeType() != TopAbs_WIRE) {
        return std::nullopt;
      }
      int on_core = 0;
      int others = 0;
      for (TopExp_Explorer e(wire, TopAbs_EDGE); e.More(); e.Next()) {
        if (core_edges.Contains(e.Current())) {
          ++on_core;
        } else {
          ++others;
        }
      }
      if (on_core > 0 && others > 0) {
        return std::nullopt;
      }
      if (on_core > 0) {
        ++circles;
        continue;
      }
      if (into_band && !(nearest_to_axis(wire, band) > band.radius + kClearOfTeeth)) {
        return std::nullopt;
      }
      builder.Add(renewed[end], wire);
    }
    if (circles != 1) {
      return std::nullopt;
    }
    builder.Add(renewed[end], end == 0 ? skin.low : skin.high);
  }

  // The new outer shell, the piece's other shells (voids) as they were.
  TopoDS_Shell shell;
  builder.MakeShell(shell);
  std::vector<Shape::NamedFace> names;
  for (TopExp_Explorer f(outer, TopAbs_FACE); f.More(); f.Next()) {
    const TopoDS_Shape& face = f.Current();
    if (core_faces.Contains(face)) {
      continue;
    }
    TopoDS_Shape kept = face;
    for (int end = 0; end < 2; ++end) {
      if (face.IsSame(ends[end])) {
        kept = renewed[end];
      }
    }
    builder.Add(shell, kept);
    const NameList& face_names = piece.names_of_face(face);
    if (!face_names.empty()) {
      names.push_back({kept, face_names});
    }
  }
  for (std::size_t k = 0; k < skin.faces.size(); ++k) {
    builder.Add(shell, skin.faces[k]);
    names.push_back({skin.faces[k], {knurl + '#' + std::to_string(k)}});
  }
  shell.Closed(true);
  TopoDS_Solid made;
  builder.MakeSolid(made);
  builder.Add(made, shell);
  for (const TopoDS_Shape& other : shells) {
    if (other.IsSame(outer)) {
      continue;
    }
    builder.Add(made, other);
    for (TopExp_Explorer f(other, TopAbs_FACE); f.More(); f.Next()) {
      const NameList& face_names = piece.names_of_face(f.Current());
      if (!face_names.empty()) {
        names.push_back({f.Current(), face_names});
      }
    }
  }
  return std::make_shared<Shape>(made, names);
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
      const Skin skin = knurled_skin(band, trace);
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
      // The cut's pieces at the band (the knurled surface's reach).
      Bnd_Box reach;
      BRepBndLib::Add(BRepPrimAPI_MakeCylinder(gp_Ax2(band.frame.Location(), band.frame.Direction(),
                                                      band.frame.XDirection()),
                                               band.radius, band.length)
                          .Shape(),
                      reach);
      reach.Enlarge(1.0e-4);
      std::vector<ShapePtr> parts;
      std::vector<ShapePtr> touching;
      for (const BooleanPiece& piece : cut.pieces) {
        Bnd_Box box;
        BRepBndLib::Add(piece.shape->occt(), box);
        (box.IsOut(reach) ? parts : touching).push_back(piece.shape);
      }
      if (touching.empty()) {
        throw std::runtime_error("the knurled band does not touch the body");
      }
      // The knurled body built at once where the band's ends meet flat
      // faces (mitcad#4950); else the knurled band glued in the ring's
      // place.
      std::optional<ShapePtr> direct;
      if (touching.size() == 1) {
        direct = knurled_piece(*touching.front(), band, core, skin, face_name(spec.feature, "knurl", asked.face));
      }
      ShapePtr knurled;
      if (direct) {
        trace.mark("assembled");
        parts.push_back(*direct);
        knurled = band_solid(band, core, skin, false, spec.feature, asked.face);
        trace.mark("band");
      } else {
        knurled = band_solid(band, core, skin, true, spec.feature, asked.face);
        trace.mark("band");
        // Measured once on the band (query.cpp's mass_properties keeps it):
        // the glued join's check of the volumes added up finds it there
        // instead of integrating the band's thousands of faces again
        // (mitcad#4861).
        if (!(volume(*knurled) > 0.0)) {
          throw std::runtime_error("the knurl's band does not close into a solid");
        }
        trace.mark("band_volume");
        ShapePtr joined = knurled;
        for (const ShapePtr& piece : touching) {
          // The band lies in the ring the cut emptied (its volume checked
          // above): the two hold no material in common, so the join need
          // not search for any (mitcad#4861); the volumes must still add up.
          const std::optional<BooleanResult> join = glued_join(*piece, *joined, true);
          if (!join || join->pieces.size() != 1) {
            throw std::runtime_error(face_error(asked.face, "the knurled band could not be joined to the body",
                                                "the knurled band of face " + asked.face +
                                                    " could not be joined to the body"));
          }
          joined = join->pieces.front().shape;
        }
        trace.mark("joined");
        parts.push_back(joined);
      }
      current = whole(parts);
      bands.push_back(knurled);
      trace.mark("whole");
    }
    return Knurled{current, whole(bands)};
  });
}

} // namespace mitcad::geometry
