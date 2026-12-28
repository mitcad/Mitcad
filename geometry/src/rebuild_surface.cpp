// SPDX-License-Identifier: MIT
// Rebuild Surface (mitcad#6976, rebuild_surface.hpp): a B-spline face
// fitted again with fewer control points, or with a chosen degree and
// spans.
//
// The face is sampled over its surface's parameters, and the samples are
// fitted by a B-spline surface over the same parameters: least squares one
// way, then the other (the fit is linear, and the tensor product of the
// two ways' fits). Each way holds its first and last row of control points
// at the face's own ends and, for G1 and G2, the next one and two rows at
// its derivatives there, so that along an edge the new face has the
// position, the slope and the bending across it that the old one had, as
// closely as the other way's spans follow them. (OCCT's approximations of
// points and of surfaces, GeomAPI_PointsToBSplineSurface and
// GeomConvert_ApproxSurface, hold nothing at the edges and choose the
// spans themselves; the basis functions are OCCT's.)
//
// Nothing of that is taken on trust: a fit is kept only when the two faces
// themselves, compared between the samples too, lie within the tolerance
// of each other and agree along the edges as the continuity asks.
#include "mitcad/geometry/rebuild_surface.hpp"

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdio>
#include <limits>
#include <map>
#include <memory>
#include <optional>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

#include <BRepAdaptor_Surface.hxx>
#include <BRepBuilderAPI_MakeFace.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <BSplCLib.hxx>
#include <GeomAdaptor_Surface.hxx>
#include <GeomConvert.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_Array1.hxx>
#include <NCollection_Array2.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS_Face.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>
#include <math_Matrix.hxx>

#include "face_select.hpp"
#include "mitcad/geometry/cancel.hpp"
#include "mitcad/geometry/user_error.hpp"
#include "sheet_faces.hpp"
#include "util.hpp"

namespace mitcad::geometry {
namespace {

// The most control points one way that the automatic way looks for.
constexpr std::size_t kMostSought = 300;
// The most spans of a face one way that are each sampled.
constexpr std::size_t kMostCells = 1000;
// Steps one way in which two faces are compared: at least, and at most.
constexpr std::size_t kFewestSteps = 48;
constexpr std::size_t kMostSteps = 600;
// A crease of a face: its tangent across a knot turns by more (radians).
constexpr double kCrease = 1.0e-3;
// Two sides of a face closer than this all along are one (a seam), mm.
constexpr double kSeam = 1.0e-6;
// The derivatives at the two ends kept beside the samples of a way: the
// first and the second at its start, then at its end.
constexpr std::size_t kEndRows = 4;

// The model lists these texts too (KernelError::REBUILD_SURFACE_*), for the
// application's translations; they must stay the same.
const char* const kTrimmed = "this face is trimmed, and only a face bounded by the four sides of its own surface "
                             "can be rebuilt: pick another face";
const char* const kNoneWithin = "no face with fewer control points stays within the tolerance and keeps the edges: "
                                "use a larger tolerance or a lower Edge Continuity";
const char* const kChosenOff = "a face with this degree and these spans does not stay within the tolerance: use more "
                               "spans or a larger tolerance";
const char* const kChosenEdges = "a face with this degree and these spans does not keep its edges as Edge Continuity "
                                 "asks: use more spans, a higher degree or a lower Edge Continuity";

std::string number_text(double value) {
  char text[64];
  std::snprintf(text, sizeof text, "%.6g", value);
  return text;
}

// Vectors in rows and columns.
class Grid {
public:
  Grid(std::size_t rows, std::size_t cols) : m_rows(rows), m_cols(cols), m_values(rows * cols) {}

  std::size_t rows() const { return m_rows; }
  std::size_t cols() const { return m_cols; }
  gp_XYZ& at(std::size_t row, std::size_t col) { return m_values[row * m_cols + col]; }
  const gp_XYZ& at(std::size_t row, std::size_t col) const { return m_values[row * m_cols + col]; }

private:
  std::size_t m_rows;
  std::size_t m_cols;
  std::vector<gp_XYZ> m_values;
};

// One way of a B-spline surface over [0, 1]: its degree, its knots and
// their multiplicities (the ends degree + 1).
struct Way {
  int degree = 3;
  std::vector<double> knots;
  std::vector<int> mults;

  // The control points this way.
  std::size_t count() const {
    int sum = 0;
    for (const int mult : mults) {
      sum += mult;
    }
    return static_cast<std::size_t>(sum - degree - 1);
  }

  NCollection_Array1<double> flat() const {
    NCollection_Array1<double> sequence(1, static_cast<int>(count()) + degree + 1);
    int at = 1;
    for (std::size_t k = 0; k < knots.size(); ++k) {
      for (int m = 0; m < mults[k]; ++m) {
        sequence(at++) = knots[k];
      }
    }
    return sequence;
  }
};

// A way of `degree` with `spans` equal spans between the creases `breaks`
// (inner parameters, where the surface keeps its crease: the knots there
// have the multiplicity `degree`): each stretch between two gets the next
// span where its spans are the longest. Fewer spans than stretches: equal
// spans, without the creases.
Way way_of(int degree, int spans, const std::vector<double>& breaks) {
  std::vector<double> ends{0.0};
  if (static_cast<std::size_t>(spans) > breaks.size()) {
    ends.insert(ends.end(), breaks.begin(), breaks.end());
  }
  ends.push_back(1.0);
  const std::size_t stretches = ends.size() - 1;
  std::vector<int> parts(stretches, 1);
  for (int left = spans - static_cast<int>(stretches); left > 0; --left) {
    std::size_t longest = 0;
    double most = 0.0;
    for (std::size_t s = 0; s < stretches; ++s) {
      const double length = (ends[s + 1] - ends[s]) / parts[s];
      if (length > most * (1.0 + 1.0e-9)) {
        most = length;
        longest = s;
      }
    }
    ++parts[longest];
  }
  Way way;
  way.degree = degree;
  for (std::size_t s = 0; s < stretches; ++s) {
    for (int k = 0; k < parts[s]; ++k) {
      way.knots.push_back(k == 0 ? ends[s] : ends[s] + (ends[s + 1] - ends[s]) * k / parts[s]);
      way.mults.push_back(k > 0 ? 1 : s == 0 ? degree + 1 : degree);
    }
  }
  way.knots.push_back(1.0);
  way.mults.push_back(degree + 1);
  return way;
}

// The parameters along one way where the face is sampled, each with its
// share of the way.
struct Sites {
  std::vector<double> at;
  std::vector<double> weight;
  // Every span of the face has samples of its own.
  bool whole = true;
};

// Samples in every span between the `knots`, at least `per_span` in each and
// about `wanted` over the whole way.
Sites sites_of(std::vector<double> knots, int per_span, std::size_t wanted) {
  std::sort(knots.begin(), knots.end());
  std::vector<double> ends;
  for (const double knot : knots) {
    if (ends.empty() || knot - ends.back() > 1.0e-9) {
      ends.push_back(knot);
    }
  }
  ends.back() = 1.0;
  Sites sites;
  if (ends.size() - 1 > kMostCells) {
    sites.whole = false;
    std::vector<double> fewer;
    for (std::size_t k = 0; k < kMostCells; ++k) {
      fewer.push_back(ends[k * (ends.size() - 1) / kMostCells]);
    }
    fewer.push_back(1.0);
    ends = std::move(fewer);
  }
  const std::size_t cells = ends.size() - 1;
  const int least = cells > 300 ? 1 : cells > 100 ? 2 : per_span;
  for (std::size_t k = 0; k < cells; ++k) {
    const double length = ends[k + 1] - ends[k];
    const int steps = std::max(least, static_cast<int>(std::ceil(length * static_cast<double>(wanted))));
    for (int j = 0; j < steps; ++j) {
      sites.at.push_back(ends[k] + length * j / steps);
    }
  }
  sites.at.push_back(1.0);
  const std::size_t n = sites.at.size();
  for (std::size_t i = 0; i < n; ++i) {
    const double before = i == 0 ? 0.0 : sites.at[i] - sites.at[i - 1];
    const double after = i + 1 == n ? 0.0 : sites.at[i + 1] - sites.at[i];
    sites.weight.push_back(0.5 * (before + after));
  }
  return sites;
}

// The least squares fit one way, as a matrix: the control points of a
// curve in the way's basis from its samples and its end derivatives (the
// columns: the samples, then kEndRows). The first and the last control
// point are the curve's ends; `held` more at each end (fewer where there
// are not that many control points) give it the curve's first and second
// derivatives there.
class WayFit {
public:
  WayFit(const Way& way, const Sites& sites, int held)
      : m_way(way), m_count(way.count()), m_sites(sites.at.size()), m_columns(m_sites + kEndRows),
        m_rows(m_count * m_columns, 0.0) {
    m_done = build(sites, std::min({held, static_cast<int>(m_count / 2) - 1, way.degree}));
  }

  // False where the samples do not decide every control point.
  bool done() const { return m_done; }
  const Way& way() const { return m_way; }
  std::size_t count() const { return m_count; }

  // The control points from data in rows by the samples of this way.
  Grid fit_rows(const Grid& data) const {
    Grid poles(m_count, data.cols());
    for (std::size_t p = 0; p < m_count; ++p) {
      for (std::size_t k = 0; k < m_columns; ++k) {
        const double share = m_rows[p * m_columns + k];
        if (share != 0.0) {
          for (std::size_t j = 0; j < data.cols(); ++j) {
            poles.at(p, j) += data.at(k, j) * share;
          }
        }
      }
    }
    return poles;
  }

  // The same for data in columns by the samples of this way.
  Grid fit_columns(const Grid& data) const {
    Grid poles(data.rows(), m_count);
    for (std::size_t i = 0; i < data.rows(); ++i) {
      for (std::size_t p = 0; p < m_count; ++p) {
        gp_XYZ sum(0.0, 0.0, 0.0);
        for (std::size_t k = 0; k < m_columns; ++k) {
          sum += data.at(i, k) * m_rows[p * m_columns + k];
        }
        poles.at(i, p) = sum;
      }
    }
    return poles;
  }

  // The fit at the samples, from its control points in rows.
  Grid values_rows(const Grid& poles) const {
    Grid values(m_sites, poles.cols());
    const std::size_t width = static_cast<std::size_t>(m_way.degree) + 1;
    for (std::size_t i = 0; i < m_sites; ++i) {
      for (std::size_t k = 0; k < width; ++k) {
        const double share = m_basis[i * width + k];
        for (std::size_t j = 0; j < poles.cols(); ++j) {
          values.at(i, j) += poles.at(m_first[i] + k, j) * share;
        }
      }
    }
    return values;
  }

  // The same from control points in columns.
  Grid values_columns(const Grid& poles) const {
    Grid values(poles.rows(), m_sites);
    const std::size_t width = static_cast<std::size_t>(m_way.degree) + 1;
    for (std::size_t j = 0; j < poles.rows(); ++j) {
      for (std::size_t i = 0; i < m_sites; ++i) {
        gp_XYZ sum(0.0, 0.0, 0.0);
        for (std::size_t k = 0; k < width; ++k) {
          sum += poles.at(j, m_first[i] + k) * m_basis[i * width + k];
        }
        values.at(j, i) = sum;
      }
    }
    return values;
  }

private:
  double& row(std::size_t pole, std::size_t column) { return m_rows[pole * m_columns + column]; }

  bool build(const Sites& sites, int held) {
    const int degree = m_way.degree;
    const std::size_t width = static_cast<std::size_t>(degree) + 1;
    const NCollection_Array1<double> flat = m_way.flat();
    // The basis at the samples.
    math_Matrix value(1, 1, 1, degree + 1, 0.0);
    for (const double at : sites.at) {
      int first = 0;
      if (BSplCLib::EvalBsplineBasis(0, degree + 1, flat, at, first, value) != 0) {
        return false;
      }
      m_first.push_back(static_cast<std::size_t>(first - 1));
      for (int k = 1; k <= degree + 1; ++k) {
        m_basis.push_back(value(1, k));
      }
    }
    // The control points held at both ends, one after another: the k-th
    // derivative at an end is of the k + 1 control points nearest it.
    const std::size_t holds = static_cast<std::size_t>(held) + 1;
    math_Matrix ends(1, held + 1, 1, degree + 1, 0.0);
    for (const bool start : {true, false}) {
      int first = 0;
      if (BSplCLib::EvalBsplineBasis(held, degree + 1, flat, start ? 0.0 : 1.0, first, ends) != 0) {
        return false;
      }
      const auto pole = [&](std::size_t k) { return start ? k : m_count - 1 - k; };
      const auto share = [&](std::size_t derivative, std::size_t k) {
        const int column = static_cast<int>(k) + 1;
        return ends(static_cast<int>(derivative) + 1, start ? column : degree + 2 - column);
      };
      for (std::size_t k = 0; k < holds; ++k) {
        const std::size_t given = k == 0 ? (start ? 0 : m_sites - 1) : m_sites + (start ? 0 : 2) + k - 1;
        const double own = share(k, k);
        if (std::abs(own) < 1.0e-12) {
          return false;
        }
        for (std::size_t c = 0; c < m_columns; ++c) {
          double sum = c == given ? 1.0 : 0.0;
          for (std::size_t j = 0; j < k; ++j) {
            sum -= share(k, j) * row(pole(j), c);
          }
          row(pole(k), c) = sum / own;
        }
      }
    }
    if (m_count <= 2 * holds) {
      return true;
    }
    // The others by least squares: their normal equations, banded.
    const std::size_t inner = m_count - 2 * holds;
    std::vector<double> band(inner * width, 0.0); // (a, a - b) for b <= a
    std::vector<double> to_held(inner * 2 * holds, 0.0);
    const auto is_inner = [&](std::size_t p) { return p >= holds && p < m_count - holds; };
    for (std::size_t i = 0; i < m_sites; ++i) {
      for (std::size_t k = 0; k < width; ++k) {
        const std::size_t p = m_first[i] + k;
        if (!is_inner(p)) {
          continue;
        }
        const std::size_t a = p - holds;
        const double weighted = sites.weight[i] * m_basis[i * width + k];
        row(p, i) += weighted;
        for (std::size_t l = 0; l < width; ++l) {
          const std::size_t q = m_first[i] + l;
          const double product = weighted * m_basis[i * width + l];
          if (!is_inner(q)) {
            to_held[a * 2 * holds + (q < holds ? q : q - inner)] += product;
          } else if (q <= p) {
            band[a * width + (p - q)] += product;
          }
        }
      }
    }
    for (std::size_t a = 0; a < inner; ++a) {
      for (std::size_t h = 0; h < 2 * holds; ++h) {
        const double share = to_held[a * 2 * holds + h];
        if (share != 0.0) {
          const std::size_t pole = h < holds ? h : h + inner;
          for (std::size_t c = 0; c < m_columns; ++c) {
            row(a + holds, c) -= share * row(pole, c);
          }
        }
      }
    }
    // Cholesky's factors in the band's place, then both substitutions, a
    // whole row at a time.
    double largest = 0.0;
    for (std::size_t a = 0; a < inner; ++a) {
      largest = std::max(largest, band[a * width]);
    }
    for (std::size_t a = 0; a < inner; ++a) {
      const std::size_t from = a >= width - 1 ? a - (width - 1) : 0;
      for (std::size_t b = from; b <= a; ++b) {
        double sum = band[a * width + (a - b)];
        for (std::size_t k = from; k < b; ++k) {
          if (b - k < width) {
            sum -= band[a * width + (a - k)] * band[b * width + (b - k)];
          }
        }
        if (b < a) {
          band[a * width + (a - b)] = sum / band[b * width];
        } else if (sum > 1.0e-13 * largest) {
          band[a * width] = std::sqrt(sum);
        } else {
          return false;
        }
      }
    }
    for (std::size_t a = 0; a < inner; ++a) {
      const std::size_t from = a >= width - 1 ? a - (width - 1) : 0;
      for (std::size_t c = 0; c < m_columns; ++c) {
        double sum = row(a + holds, c);
        for (std::size_t b = from; b < a; ++b) {
          sum -= band[a * width + (a - b)] * row(b + holds, c);
        }
        row(a + holds, c) = sum / band[a * width];
      }
    }
    for (std::size_t back = inner; back > 0; --back) {
      const std::size_t a = back - 1;
      const std::size_t to = std::min(inner, a + width);
      for (std::size_t c = 0; c < m_columns; ++c) {
        double sum = row(a + holds, c);
        for (std::size_t b = a + 1; b < to; ++b) {
          sum -= band[b * width + (b - a)] * row(b + holds, c);
        }
        row(a + holds, c) = sum / band[a * width];
      }
    }
    return true;
  }

  Way m_way;
  std::size_t m_count;
  std::size_t m_sites;
  std::size_t m_columns;
  std::vector<double> m_rows; // (control point, column)
  std::vector<std::size_t> m_first; // of each sample: its first basis function
  std::vector<double> m_basis;      // and its degree + 1 values
  bool m_done = false;
};

// The face as it was: a B-spline surface of its own over its bounds.
struct Source {
  occ::handle<Geom_BSplineSurface> surface;
  double u1 = 0.0;
  double u2 = 1.0;
  double v1 = 0.0;
  double v2 = 1.0;
  Way u;
  Way v;
  std::vector<double> breaks_u; // creases across U, of [0, 1]
  std::vector<double> breaks_v;
  bool closed_u = false; // the sides U = u1 and U = u2 are one seam
  bool closed_v = false;
  double size = 1.0; // the diagonal of its control points' box
};

Way source_way(const Geom_BSplineSurface& surface, bool along_u) {
  Way way;
  way.degree = along_u ? surface.UDegree() : surface.VDegree();
  const int count = along_u ? surface.NbUKnots() : surface.NbVKnots();
  const double first = along_u ? surface.UKnot(1) : surface.VKnot(1);
  const double last = along_u ? surface.UKnot(count) : surface.VKnot(count);
  for (int k = 1; k <= count; ++k) {
    const double knot = along_u ? surface.UKnot(k) : surface.VKnot(k);
    way.knots.push_back(k == 1 ? 0.0 : k == count ? 1.0 : (knot - first) / (last - first));
    way.mults.push_back(k == 1 || k == count ? way.degree + 1
                        : along_u            ? surface.UMultiplicity(k)
                                             : surface.VMultiplicity(k));
  }
  return way;
}

// The inner knots where the surface has a crease: only continuous there
// (the multiplicity is the degree), and its tangent across them turning.
std::vector<double> creases(const Source& source, const Way& way, bool along_u) {
  std::vector<double> found;
  const auto across = [&](double at, double beside) {
    gp_Pnt p;
    gp_Vec du, dv;
    source.surface->D1(source.u1 + (source.u2 - source.u1) * (along_u ? at : beside),
                       source.v1 + (source.v2 - source.v1) * (along_u ? beside : at), p, du, dv);
    return along_u ? du : dv;
  };
  for (std::size_t k = 1; k + 1 < way.knots.size(); ++k) {
    if (way.mults[k] < way.degree) {
      continue;
    }
    const double step = 1.0e-4 * std::min(way.knots[k] - way.knots[k - 1], way.knots[k + 1] - way.knots[k]);
    for (int i = 0; i <= 8; ++i) {
      const gp_Vec before = across(way.knots[k] - step, i / 8.0);
      const gp_Vec after = across(way.knots[k] + step, i / 8.0);
      if (before.Magnitude() > 1.0e-9 && after.Magnitude() > 1.0e-9 && before.Angle(after) > kCrease) {
        found.push_back(way.knots[k]);
        break;
      }
    }
  }
  return found;
}

Source source_of(const TopoDS_Face& face) {
  TopLoc_Location location;
  const occ::handle<Geom_Surface> stored = BRep_Tool::Surface(face, location);
  occ::handle<Geom_BSplineSurface> net = GeomConvert::SurfaceToBSplineSurface(stored);
  net = occ::down_cast<Geom_BSplineSurface>(net->Copy());
  double u1 = 0, u2 = 0, v1 = 0, v2 = 0;
  BRepTools::UVBounds(face, u1, u2, v1, v2);
  // Sides that a sewing moved off the surface's own by a hair are its own.
  const auto [slack_u, slack_v] = detail::parameter_slack(face, detail::kFaceSewing);
  double a1 = 0, a2 = 0, b1 = 0, b2 = 0;
  net->Bounds(a1, a2, b1, b2);
  const auto snapped = [](double value, double own, double slack) {
    return std::abs(value - own) <= slack ? own : value;
  };
  if (!net->IsUPeriodic()) {
    u1 = std::max(snapped(u1, a1, slack_u), a1);
    u2 = std::min(snapped(u2, a2, slack_u), a2);
  }
  if (!net->IsVPeriodic()) {
    v1 = std::max(snapped(v1, b1, slack_v), b1);
    v2 = std::min(snapped(v2, b2, slack_v), b2);
  }
  net->Segment(u1, u2, v1, v2);
  net->SetUNotPeriodic();
  net->SetVNotPeriodic();
  if (!location.IsIdentity()) {
    net = occ::down_cast<Geom_BSplineSurface>(net->Transformed(location.Transformation()));
  }
  Source source;
  source.surface = net;
  net->Bounds(source.u1, source.u2, source.v1, source.v2);
  source.u = source_way(*net, true);
  source.v = source_way(*net, false);
  source.breaks_u = creases(source, source.u, true);
  source.breaks_v = creases(source, source.v, false);
  double off_u = 0.0;
  double off_v = 0.0;
  for (int i = 0; i <= 16; ++i) {
    const double u = source.u1 + (source.u2 - source.u1) * i / 16;
    const double v = source.v1 + (source.v2 - source.v1) * i / 16;
    off_u = std::max(off_u, net->Value(source.u1, v).Distance(net->Value(source.u2, v)));
    off_v = std::max(off_v, net->Value(u, source.v1).Distance(net->Value(u, source.v2)));
  }
  source.closed_u = off_u <= kSeam;
  source.closed_v = off_v <= kSeam;
  gp_XYZ low = net->Pole(1, 1).XYZ();
  gp_XYZ high = low;
  for (int i = 1; i <= net->NbUPoles(); ++i) {
    for (int j = 1; j <= net->NbVPoles(); ++j) {
      const gp_Pnt pole = net->Pole(i, j);
      for (int c = 1; c <= 3; ++c) {
        low.SetCoord(c, std::min(low.Coord(c), pole.Coord(c)));
        high.SetCoord(c, std::max(high.Coord(c), pole.Coord(c)));
      }
    }
  }
  source.size = std::max((high - low).Modulus(), 1.0e-9);
  return source;
}

// The face's samples: rows along U, columns along V, both followed by the
// end derivatives (by the parameters of [0, 1]).
struct Samples {
  Sites u;
  Sites v;
  Grid data;
  Grid normals; // unit, at the samples; null where there is none
};

// The parameter and the order of a derivative of a row or a column.
std::pair<double, int> stop(const Sites& sites, std::size_t index) {
  const std::size_t n = sites.at.size();
  if (index < n) {
    return {sites.at[index], 0};
  }
  const std::size_t end = index - n;
  return {end < 2 ? 0.0 : 1.0, static_cast<int>(end % 2) + 1};
}

Samples samples_of(const Source& source, Sites u, Sites v) {
  const std::size_t rows = u.at.size();
  const std::size_t cols = v.at.size();
  Samples samples{std::move(u), std::move(v), Grid(rows + kEndRows, cols + kEndRows), Grid(rows, cols)};
  const double du = source.u2 - source.u1;
  const double dv = source.v2 - source.v1;
  for (std::size_t i = 0; i < rows + kEndRows; ++i) {
    throw_if_cancelled();
    const auto [s, order_u] = stop(samples.u, i);
    const double at_u = i + 1 == rows || s >= 1.0 ? source.u2 : source.u1 + du * s;
    for (std::size_t j = 0; j < cols + kEndRows; ++j) {
      const auto [t, order_v] = stop(samples.v, j);
      const double at_v = j + 1 == cols || t >= 1.0 ? source.v2 : source.v1 + dv * t;
      if (order_u + order_v > 0) {
        samples.data.at(i, j) = source.surface->DN(at_u, at_v, order_u, order_v).XYZ() *
                                (std::pow(du, order_u) * std::pow(dv, order_v));
        continue;
      }
      gp_Pnt p;
      gp_Vec along_u, along_v;
      source.surface->D1(at_u, at_v, p, along_u, along_v);
      samples.data.at(i, j) = p.XYZ();
      const gp_Vec normal = along_u.Crossed(along_v);
      const double length = normal.Magnitude();
      if (length > 1.0e-9 * along_u.Magnitude() * along_v.Magnitude() && length > 1.0e-18) {
        samples.normals.at(i, j) = normal.XYZ() / length;
      }
    }
  }
  return samples;
}

// Whether a fit's values at the samples can be of a face within the
// tolerance, its edges within `edge`: what is off along the face itself
// (its parameters moved a little) is not held against it. The first,
// quick question; compare() below decides.
bool may_do(const Samples& samples, const Grid& values, double tolerance, double edge) {
  const std::size_t rows = values.rows();
  const std::size_t cols = values.cols();
  for (std::size_t i = 0; i < rows; ++i) {
    for (std::size_t j = 0; j < cols; ++j) {
      const gp_XYZ off = values.at(i, j) - samples.data.at(i, j);
      const bool end_u = i == 0 || i + 1 == rows;
      const bool end_v = j == 0 || j + 1 == cols;
      if (end_u && end_v) {
        if (off.Modulus() > edge) {
          return false;
        }
      } else if (end_u || end_v) {
        const gp_XYZ along = end_u ? samples.data.at(i, j + 1) - samples.data.at(i, j - 1)
                                   : samples.data.at(i + 1, j) - samples.data.at(i - 1, j);
        const double length = along.Modulus();
        const gp_XYZ across = length > 1.0e-12 ? off - along * (off.Dot(along) / (length * length)) : off;
        if (across.Modulus() > edge) {
          return false;
        }
      } else if (std::abs(off.Dot(samples.normals.at(i, j))) > tolerance) {
        return false;
      }
    }
  }
  return true;
}

// The surface of the control points over the source's parameters.
occ::handle<Geom_BSplineSurface> surface_of(const Source& source, const Way& u, const Way& v, const Grid& net) {
  NCollection_Array2<gp_Pnt> poles(1, static_cast<int>(net.rows()), 1, static_cast<int>(net.cols()));
  for (std::size_t i = 0; i < net.rows(); ++i) {
    for (std::size_t j = 0; j < net.cols(); ++j) {
      poles(static_cast<int>(i) + 1, static_cast<int>(j) + 1) = gp_Pnt(net.at(i, j));
    }
  }
  const auto knots = [](const Way& way, double from, double to) {
    NCollection_Array1<double> values(1, static_cast<int>(way.knots.size()));
    for (std::size_t k = 0; k < way.knots.size(); ++k) {
      values(static_cast<int>(k) + 1) = k + 1 == way.knots.size() ? to : from + (to - from) * way.knots[k];
    }
    return values;
  };
  const auto mults = [](const Way& way) {
    NCollection_Array1<int> values(1, static_cast<int>(way.mults.size()));
    for (std::size_t k = 0; k < way.mults.size(); ++k) {
      values(static_cast<int>(k) + 1) = way.mults[k];
    }
    return values;
  };
  return new Geom_BSplineSurface(poles, knots(u, source.u1, source.u2), knots(v, source.v1, source.v2), mults(u),
                                 mults(v), u.degree, v.degree);
}

// --- The two faces compared

struct Foot {
  double distance = 0.0;
  double u = 0.0;
  double v = 0.0;
};

// The point of the surface nearest `p`, looked for from (u, v), where it
// is all but there: Gauss and Newton's steps, along U and V as they are
// free, within the source's bounds. Never farther than where it started.
Foot foot_on(const GeomAdaptor_Surface& surface, const Source& bounds, const gp_Pnt& p, double u, double v,
             bool free_u, bool free_v) {
  Foot best{std::numeric_limits<double>::max(), u, v};
  for (int step = 0; step < 8; ++step) {
    gp_Pnt q;
    gp_Vec du, dv;
    surface.D1(u, v, q, du, dv);
    const gp_Vec off(q, p);
    const double distance = off.Magnitude();
    if (distance >= best.distance) {
      break;
    }
    const bool settled = best.distance - distance < 1.0e-9;
    best = {distance, u, v};
    if (settled || distance < 1.0e-9) {
      break;
    }
    const double a = free_u ? du.Dot(du) : 0.0;
    const double c = free_v ? dv.Dot(dv) : 0.0;
    const double b = free_u && free_v ? du.Dot(dv) : 0.0;
    const double r = free_u ? off.Dot(du) : 0.0;
    const double s = free_v ? off.Dot(dv) : 0.0;
    const double det = a * c - b * b;
    double move_u = 0.0;
    double move_v = 0.0;
    if (det > 1.0e-12 * a * c && a * c > 0.0) {
      move_u = (r * c - s * b) / det;
      move_v = (s * a - r * b) / det;
    } else if (a >= c && a > 1.0e-18) {
      move_u = r / a;
    } else if (c > 1.0e-18) {
      move_v = s / c;
    }
    u = std::clamp(u + move_u, bounds.u1, bounds.u2);
    v = std::clamp(v + move_v, bounds.v1, bounds.v2);
  }
  return best;
}

// The unit normal at a point with these derivatives, if it has one.
std::optional<gp_Vec> normal_of(const gp_Vec& du, const gp_Vec& dv) {
  gp_Vec normal = du.Crossed(dv);
  const double length = normal.Magnitude();
  if (!(length > 1.0e-6 * du.Magnitude() * dv.Magnitude()) || !(length > 1.0e-15)) {
    return std::nullopt;
  }
  return normal / length;
}

// The normal curvature along the unit `direction` of the tangent plane.
double bending(const GeomAdaptor_Surface& surface, double u, double v, const gp_Vec& normal, const gp_Vec& direction) {
  gp_Pnt p;
  gp_Vec du, dv, duu, dvv, duv;
  surface.D2(u, v, p, du, dv, duu, dvv, duv);
  const double e = du.Dot(du);
  const double f = du.Dot(dv);
  const double g = dv.Dot(dv);
  const double det = e * g - f * f; // more than 0: there is a normal
  const double r = direction.Dot(du);
  const double s = direction.Dot(dv);
  const double a = (r * g - s * f) / det;
  const double b = (s * e - r * f) / det;
  return (duu * (a * a) + duv * (2.0 * a * b) + dvv * (b * b)).Dot(normal);
}

struct Comparison {
  bool edges = true; // the edges and their continuity kept
  double gap = 0.0;  // the most the edges are apart, mm
  double turn = 0.0; // the most the tangent plane turns there, radians
  double bend = 0.0; // the largest share of the curvature that changes
  double deviation = 0.0;
  gp_Pnt at;
};

// The parameters where the two faces are compared one way: in every span
// between the knots of both, at least kFewestSteps and about at most
// kMostSteps in all.
std::vector<double> steps_of(const Way& a, const Way& b, double from, double to) {
  std::vector<double> ends = a.knots;
  ends.insert(ends.end(), b.knots.begin(), b.knots.end());
  std::sort(ends.begin(), ends.end());
  ends.erase(std::unique(ends.begin(), ends.end(), [](double x, double y) { return y - x <= 1.0e-9; }), ends.end());
  const std::size_t cells = ends.size() - 1;
  const std::size_t every = std::max<std::size_t>(1, cells / kMostSteps);
  const std::size_t least = cells > kMostSteps / 3 ? 1 : 3;
  const std::size_t each = std::max(least, (kFewestSteps + cells - 1) / cells);
  std::vector<double> steps;
  for (std::size_t k = 0; k < cells; k += every) {
    const double start = ends[k];
    const double end = ends[std::min(k + every, cells)];
    for (std::size_t j = 0; j < each; ++j) {
      steps.push_back(from + (to - from) * (start + (end - start) * static_cast<double>(j) / static_cast<double>(each)));
    }
  }
  steps.push_back(to);
  return steps;
}

// The rebuilt surface against the source: first the four edges, then the
// faces, each point of the one to its nearest on the other, both ways, and
// the largest distance followed to its peak between the points compared.
// With `stop_early` it ends as soon as the answer is no.
Comparison compare(const Source& source, const occ::handle<Geom_BSplineSurface>& rebuilt, const Way& way_u,
                   const Way& way_v, double tolerance, Continuity continuity, bool stop_early) {
  const GeomAdaptor_Surface was(source.surface);
  const GeomAdaptor_Surface is(rebuilt);
  const std::vector<double> us = steps_of(source.u, way_u, source.u1, source.u2);
  const std::vector<double> vs = steps_of(source.v, way_v, source.v1, source.v2);
  const double edge_tolerance = std::min(tolerance, kRebuiltEdge);
  Comparison result;
  for (int side = 0; side < 4; ++side) {
    const bool fixed_u = side < 2;
    const bool seam = fixed_u ? source.closed_u : source.closed_v;
    // A seam stays as smooth as it was, whatever the edges keep.
    const bool tangent = seam || continuity != Continuity::G0;
    const bool curved = seam || continuity == Continuity::G2;
    for (const double at : fixed_u ? vs : us) {
      const double u = fixed_u ? (side == 0 ? source.u1 : source.u2) : at;
      const double v = fixed_u ? at : (side == 2 ? source.v1 : source.v2);
      gp_Pnt p;
      gp_Vec du, dv;
      is.D1(u, v, p, du, dv);
      const Foot foot = foot_on(was, source, p, u, v, !fixed_u, fixed_u);
      result.gap = std::max({result.gap, foot.distance,
                             foot_on(is, source, was.Value(u, v), u, v, !fixed_u, fixed_u).distance});
      if (tangent) {
        gp_Pnt q;
        gp_Vec eu, ev;
        was.D1(foot.u, foot.v, q, eu, ev);
        const std::optional<gp_Vec> now = normal_of(du, dv);
        const std::optional<gp_Vec> before = normal_of(eu, ev);
        const gp_Vec along = fixed_u ? ev : eu;
        // (No normal at a side's collapsed end: nothing to keep there.)
        if (now && before) {
          result.turn = std::max(result.turn, now->Angle(*before));
          if (curved && along.Magnitude() > 1.0e-12) {
            const gp_Vec across = before->Crossed(along.Normalized());
            const double k1 = bending(was, foot.u, foot.v, *before, across);
            const double k2 = bending(is, u, v, *now, across);
            const double most = std::max({std::abs(k1), std::abs(k2), 1.0 / source.size});
            result.bend = std::max(result.bend, std::abs(k1 - k2) / most);
          }
        }
      }
      result.edges = result.gap <= edge_tolerance && result.turn <= kRebuiltTurn && result.bend <= kRebuiltBending;
      if (stop_early && !result.edges) {
        return result;
      }
    }
  }
  // The farther of the two distances at (u, v).
  const auto apart = [&](double u, double v) {
    return std::max(foot_on(was, source, is.Value(u, v), u, v, true, true).distance,
                    foot_on(is, source, was.Value(u, v), u, v, true, true).distance);
  };
  std::size_t peak_u = 0;
  std::size_t peak_v = 0;
  for (std::size_t i = 0; i < us.size(); ++i) {
    throw_if_cancelled();
    for (std::size_t j = 0; j < vs.size(); ++j) {
      // Neither distance is more than that of the points at one parameter.
      if (is.Value(us[i], vs[j]).Distance(was.Value(us[i], vs[j])) <= result.deviation) {
        continue;
      }
      const double distance = apart(us[i], vs[j]);
      if (distance > result.deviation) {
        result.deviation = distance;
        peak_u = i;
        peak_v = j;
        if (stop_early && distance > tolerance) {
          return result;
        }
      }
    }
  }
  double u = us[peak_u];
  double v = vs[peak_v];
  double step_u = 0.5 * (us[std::min(peak_u + 1, us.size() - 1)] - us[peak_u == 0 ? 0 : peak_u - 1]);
  double step_v = 0.5 * (vs[std::min(peak_v + 1, vs.size() - 1)] - vs[peak_v == 0 ? 0 : peak_v - 1]);
  for (int k = 0; k < 24 && step_u + step_v > 0.0; ++k) {
    bool moved = false;
    const std::array<std::pair<double, double>, 4> beside{
        {{u - step_u, v}, {u + step_u, v}, {u, v - step_v}, {u, v + step_v}}};
    for (const auto& [a, b] : beside) {
      if (a < source.u1 || a > source.u2 || b < source.v1 || b > source.v2) {
        continue;
      }
      const double distance = apart(a, b);
      if (distance > result.deviation) {
        result.deviation = distance;
        u = a;
        v = b;
        moved = true;
      }
    }
    if (!moved) {
      if (k >= 16) {
        break;
      }
      step_u *= 0.5;
      step_v *= 0.5;
    }
  }
  result.at = is.Value(u, v);
  return result;
}

// --- The search

// How many of a way's derivatives the fit holds at its ends: a seam's
// both, else what the continuity asks.
int held_for(Continuity continuity, bool seam) {
  return seam || continuity == Continuity::G2 ? 2 : continuity == Continuity::G1 ? 1 : 0;
}

struct Rebuilt {
  occ::handle<Geom_BSplineSurface> surface;
  Comparison compared;
};

// The bases one way with which the face can be fitted within the tolerance
// when the other way is left as it is, with no more control points than it
// has: single spans of degree 1 and 2, spans of degree 3 and 5 (smooth in
// their curvature) from the fewest that do, in steps that widen, and the
// face's own basis.
std::vector<WayFit> bases(const Samples& samples, const Source& source, bool along_u, double tolerance,
                          Continuity continuity) {
  const Way& own = along_u ? source.u : source.v;
  const Sites& sites = along_u ? samples.u : samples.v;
  const std::vector<double>& breaks = along_u ? source.breaks_u : source.breaks_v;
  const int held = held_for(continuity, along_u ? source.closed_u : source.closed_v);
  const std::size_t most = std::min(own.count(), kMostSought);
  const double edge = std::min(tolerance, kRebuiltEdge);
  // The samples alone: the other way has no fit here.
  const std::size_t rows = samples.u.at.size();
  const std::size_t cols = samples.v.at.size();
  Grid data(along_u ? rows + kEndRows : rows, along_u ? cols : cols + kEndRows);
  for (std::size_t i = 0; i < data.rows(); ++i) {
    for (std::size_t j = 0; j < data.cols(); ++j) {
      data.at(i, j) = samples.data.at(i, j);
    }
  }
  const auto fitted = [&](const Way& way) -> std::optional<WayFit> {
    throw_if_cancelled();
    if (way.count() > most) {
      return std::nullopt;
    }
    WayFit fit(way, sites, held);
    if (!fit.done()) {
      return std::nullopt;
    }
    const Grid values =
        along_u ? fit.values_rows(fit.fit_rows(data)) : fit.values_columns(fit.fit_columns(data));
    return may_do(samples, values, tolerance, edge) ? std::optional<WayFit>(std::move(fit)) : std::nullopt;
  };
  std::vector<WayFit> found;
  const int stretches = static_cast<int>(breaks.size()) + 1;
  for (const int degree : {1, 2}) {
    if (std::optional<WayFit> fit = fitted(way_of(degree, stretches, breaks))) {
      found.push_back(std::move(*fit));
    }
  }
  for (const int degree : {3, 5}) {
    // The fewest spans that do: doubled until they do, then halved between.
    const auto count = [&](int spans) { return way_of(degree, spans, breaks).count(); };
    int too_few = stretches - 1;
    int enough = stretches;
    std::optional<WayFit> fit = fitted(way_of(degree, enough, breaks));
    while (!fit && count(enough) < most) {
      too_few = enough;
      enough = 2 * enough;
      while (count(enough) > most) {
        --enough;
      }
      fit = fitted(way_of(degree, enough, breaks));
    }
    if (!fit) {
      continue;
    }
    while (enough - too_few > 1) {
      const int between = too_few + (enough - too_few) / 2;
      if (std::optional<WayFit> fewer = fitted(way_of(degree, between, breaks))) {
        fit = std::move(fewer);
        enough = between;
      } else {
        too_few = between;
      }
    }
    found.push_back(std::move(*fit));
    int more = 1;
    while (count(enough + more) <= most) {
      if (std::optional<WayFit> next = fitted(way_of(degree, enough + more, breaks))) {
        found.push_back(std::move(*next));
      }
      more += more < 4 ? 1 : more / 2;
    }
  }
  if (sites.whole) {
    if (std::optional<WayFit> fit = fitted(own)) {
      found.push_back(std::move(*fit));
    }
  }
  return found;
}

// The face with the fewest control points found that is within the
// tolerance and keeps its edges; none where that takes as many as it has.
std::optional<Rebuilt> simplest(const Source& source, double tolerance, Continuity continuity) {
  const auto sites = [](const Way& way) {
    return sites_of(way.knots, std::clamp(way.degree + 1, 2, 6), 3 * std::min(way.count(), kMostSought) + 32);
  };
  const Samples samples = samples_of(source, sites(source.u), sites(source.v));
  const std::vector<WayFit> us = bases(samples, source, true, tolerance, continuity);
  const std::vector<WayFit> vs = bases(samples, source, false, tolerance, continuity);
  struct Pair {
    std::size_t points;
    int degrees;
    std::size_t u;
    std::size_t v;
  };
  std::vector<Pair> pairs;
  const std::size_t own = source.u.count() * source.v.count();
  for (std::size_t i = 0; i < us.size(); ++i) {
    for (std::size_t j = 0; j < vs.size(); ++j) {
      const std::size_t points = us[i].count() * vs[j].count();
      if (points < own) {
        pairs.push_back({points, us[i].way().degree + vs[j].way().degree, i, j});
      }
    }
  }
  std::stable_sort(pairs.begin(), pairs.end(), [](const Pair& a, const Pair& b) {
    return a.points != b.points ? a.points < b.points : a.degrees < b.degrees;
  });
  std::map<std::size_t, Grid> fitted_u; // by the basis along U
  for (const Pair& pair : pairs) {
    throw_if_cancelled();
    const WayFit& u = us[pair.u];
    const WayFit& v = vs[pair.v];
    auto rows = fitted_u.find(pair.u);
    if (rows == fitted_u.end()) {
      rows = fitted_u.emplace(pair.u, u.fit_rows(samples.data)).first;
    }
    const Grid net = v.fit_columns(rows->second);
    if (!may_do(samples, v.values_columns(u.values_rows(net)), tolerance, std::min(tolerance, kRebuiltEdge))) {
      continue;
    }
    Rebuilt rebuilt;
    rebuilt.surface = surface_of(source, u.way(), v.way(), net);
    rebuilt.compared = compare(source, rebuilt.surface, u.way(), v.way(), tolerance, continuity, true);
    if (rebuilt.compared.edges && rebuilt.compared.deviation <= tolerance) {
      return rebuilt;
    }
  }
  return std::nullopt;
}

// The face with the chosen degree and spans, compared.
Rebuilt chosen(const Source& source, const SurfaceRebuild& rebuild) {
  const Way u = way_of(rebuild.degree, rebuild.spans_u, source.breaks_u);
  const Way v = way_of(rebuild.degree, rebuild.spans_v, source.breaks_v);
  const auto sites = [](const Way& was, const Way& is) {
    // Samples in every span of both.
    std::vector<double> knots = was.knots;
    knots.insert(knots.end(), is.knots.begin(), is.knots.end());
    return sites_of(std::move(knots), std::clamp(was.degree + 1, 3, 6), 4 * is.count() + 32);
  };
  const Samples samples = samples_of(source, sites(source.u, u), sites(source.v, v));
  const WayFit fit_u(u, samples.u, held_for(rebuild.continuity, source.closed_u));
  const WayFit fit_v(v, samples.v, held_for(rebuild.continuity, source.closed_v));
  if (!fit_u.done() || !fit_v.done()) {
    throw std::runtime_error("the face's samples do not decide the control points");
  }
  Rebuilt rebuilt;
  rebuilt.surface = surface_of(source, u, v, fit_v.fit_columns(fit_u.fit_rows(samples.data)));
  rebuilt.compared = compare(source, rebuilt.surface, u, v, rebuild.tolerance, rebuild.continuity, false);
  return rebuilt;
}

TopoDS_Face face_with(const TopoDS_Face& face, const occ::handle<Geom_BSplineSurface>& surface) {
  BRepBuilderAPI_MakeFace make(surface, 1.0e-7);
  if (!make.IsDone()) {
    throw std::runtime_error("the rebuilt surface makes no face");
  }
  TopoDS_Face result = make.Face();
  // Over the same parameters, so facing as the face did.
  if (face.Orientation() == TopAbs_REVERSED) {
    result.Reverse();
  }
  return result;
}

std::string counts_text(const RebuiltFace& face) {
  return std::to_string(face.before_u) + " x " + std::to_string(face.before_v) + " control points";
}

RebuiltSurface rebuild_faces(const Shape& body, const std::vector<int>& picked, const SurfaceRebuild& rebuild) {
  // A trimmed face is refused before any is computed.
  std::map<int, bool> splines;
  for (const int f : picked) {
    const GeomAbs_SurfaceType type = BRepAdaptor_Surface(body.face(f), false).GetType();
    const bool spline = type == GeomAbs_BSplineSurface || type == GeomAbs_BezierSurface;
    if (spline && !detail::natural(body.face(f), detail::kFaceSewing)) {
      const std::string name = detail::primary_name(body, f);
      throw std::invalid_argument(face_error(
          name, kTrimmed,
          "rebuild surface: face " + name + " is trimmed (not bounded by its surface's parameter range alone)"));
    }
    splines[f] = spline;
  }
  RebuiltSurface result;
  std::map<int, TopoDS_Face> made;
  std::string left; // the faces no fewer control points will do for
  std::vector<ErrorPlace> left_places;
  for (const auto& [f, spline] : splines) {
    throw_if_cancelled();
    RebuiltFace row;
    row.face = detail::primary_name(body, f);
    if (!spline) {
      result.faces.push_back(row);
      continue;
    }
    const Source source = source_of(body.face(f));
    row.before_u = row.after_u = source.surface->NbUPoles();
    row.before_v = row.after_v = source.surface->NbVPoles();
    std::optional<Rebuilt> rebuilt;
    if (rebuild.degree > 0) {
      rebuilt = chosen(source, rebuild);
      const Comparison& compared = rebuilt->compared;
      if (!(compared.deviation <= rebuild.tolerance)) {
        throw std::invalid_argument(placed_error(
            kChosenOff,
            "rebuild surface: face " + row.face + " (" + counts_text(row) + ") rebuilt with degree " +
                std::to_string(rebuild.degree) + " and " + std::to_string(rebuild.spans_u) + " x " +
                std::to_string(rebuild.spans_v) + " spans is " + number_text(compared.deviation) +
                " mm off, the tolerance is " + number_text(rebuild.tolerance) + " mm",
            {face_place(row.face), point_place(compared.at)}));
      }
      if (!compared.edges) {
        throw std::invalid_argument(
            face_error(row.face, kChosenEdges,
                       "rebuild surface: face " + row.face + " (" + counts_text(row) + ") rebuilt with degree " +
                           std::to_string(rebuild.degree) + " and " + std::to_string(rebuild.spans_u) + " x " +
                           std::to_string(rebuild.spans_v) + " spans: its edges " + number_text(compared.gap) +
                           " mm off, its tangent plane there turned by " + number_text(compared.turn) +
                           " rad, its curvature across them changed by " + number_text(100.0 * compared.bend) + " %"));
      }
    } else if (row.before_u * row.before_v <= 4) {
      row.outcome = RebuildOutcome::Fewest;
      result.faces.push_back(row);
      continue;
    } else {
      rebuilt = simplest(source, rebuild.tolerance, rebuild.continuity);
    }
    if (!rebuilt) {
      row.outcome = RebuildOutcome::NoneWithin;
      left += (left.empty() ? "" : ", ") + row.face + " (" + counts_text(row) + ")";
      left_places.push_back(face_place(row.face));
      result.faces.push_back(row);
      continue;
    }
    row.outcome = RebuildOutcome::Rebuilt;
    row.after_u = rebuilt->surface->NbUPoles();
    row.after_v = rebuilt->surface->NbVPoles();
    row.deviation = rebuilt->compared.deviation;
    row.at = rebuilt->compared.at;
    made[f] = face_with(body.face(f), rebuilt->surface);
    result.faces.push_back(row);
  }
  if (made.empty() && !left.empty()) {
    throw std::invalid_argument(placed_error(
        kNoneWithin,
        "rebuild surface: no fewer control points stay within " + number_text(rebuild.tolerance) +
            " mm and keep the edges: " + left,
        left_places));
  }
  result.body = made.empty() ? std::make_shared<Shape>(body) : detail::replaced(body, made);
  return result;
}

} // namespace

RebuiltSurface rebuild_surface(const Shape& body, const std::vector<std::string>& faces,
                               const SurfaceRebuild& rebuild) {
  detail::require_sheet(body, "rebuild surface");
  detail::require_positive("the rebuild tolerance", rebuild.tolerance);
  if (rebuild.degree != 0) {
    if (rebuild.degree < kLeastRebuildDegree || rebuild.degree > kMostRebuildDegree) {
      throw std::invalid_argument("rebuild surface: the degree must be from " + std::to_string(kLeastRebuildDegree) +
                                  " to " + std::to_string(kMostRebuildDegree));
    }
    for (const int spans : {rebuild.spans_u, rebuild.spans_v}) {
      if (spans < 1 || spans > kMostRebuildSpans) {
        throw std::invalid_argument("rebuild surface: the spans must be from 1 to " +
                                    std::to_string(kMostRebuildSpans));
      }
    }
  }
  return detail::run("rebuild surface", [&] {
    std::vector<int> picked;
    if (faces.empty()) {
      for (int f = 0; f < body.face_count(); ++f) {
        picked.push_back(f);
      }
    } else {
      picked = detail::resolve_faces(body, faces, "faces");
    }
    return rebuild_faces(body, picked, rebuild);
  });
}

} // namespace mitcad::geometry
