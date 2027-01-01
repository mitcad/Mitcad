// SPDX-License-Identifier: MIT
// The integrals of large B-spline faces, kept from one body to the next
// (kept_integrals.hpp, mitcad#7336).

#include "kept_integrals.hpp"

#include <cstdint>
#include <cstring>
#include <iterator>
#include <list>
#include <memory>
#include <mutex>
#include <optional>
#include <unordered_map>
#include <utility>
#include <vector>

#include <BRep_Tool.hxx>
#include <Geom2d_BSplineCurve.hxx>
#include <Geom2d_BezierCurve.hxx>
#include <Geom2d_Curve.hxx>
#include <Geom2d_Line.hxx>
#include <Geom2d_TrimmedCurve.hxx>
#include <Geom_BSplineSurface.hxx>
#include <Geom_RectangularTrimmedSurface.hxx>
#include <Geom_Surface.hxx>
#include <NCollection_IndexedMap.hxx>
#include <TopExp.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopTools_ShapeMapHasher.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <TopoDS_Shape.hxx>
#include <TopoDS_Vertex.hxx>
#include <gp_Dir2d.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

namespace mitcad::analysis::detail {

namespace {

// The spans a face's surface has at least for its integral to be kept: with
// fewer the integral takes little more than its key.
constexpr int kKeptSpans = 16;
constexpr std::size_t kMostKept = 4096;
constexpr std::size_t kMostNumbers = 4000000;

class Numbers {
public:
  void put(double value) { values_.push_back(value); }
  void put(int value) { values_.push_back(static_cast<double>(value)); }
  void put(bool value) { values_.push_back(value ? 1.0 : 0.0); }
  void put(const gp_Pnt& p) {
    put(p.X());
    put(p.Y());
    put(p.Z());
  }
  void put(const gp_Pnt2d& p) {
    put(p.X());
    put(p.Y());
  }

  FaceKey key() {
    FaceKey made;
    made.numbers = std::move(values_);
    // (As FNV-1a, over the numbers' bits: which kept keys are compared.)
    made.hash = 1469598103934665603ULL;
    for (const double value : made.numbers) {
      std::uint64_t bits = 0;
      std::memcpy(&bits, &value, sizeof bits);
      made.hash = (made.hash ^ bits) * 1099511628211ULL;
      made.hash ^= made.hash >> 32;
    }
    return made;
  }

private:
  std::vector<double> values_;
};

// Tells one kind of curve or surface from another in the key.
enum Kind : int { kTrimmed = 1, kLine = 2, kBezier = 3, kBSpline = 4 };

void put_surface(Numbers& numbers, const Geom_BSplineSurface& surface) {
  numbers.put(surface.UDegree());
  numbers.put(surface.VDegree());
  numbers.put(surface.IsUPeriodic());
  numbers.put(surface.IsVPeriodic());
  numbers.put(surface.NbUKnots());
  numbers.put(surface.NbVKnots());
  for (int i = 1; i <= surface.NbUKnots(); ++i) {
    numbers.put(surface.UKnot(i));
    numbers.put(surface.UMultiplicity(i));
  }
  for (int i = 1; i <= surface.NbVKnots(); ++i) {
    numbers.put(surface.VKnot(i));
    numbers.put(surface.VMultiplicity(i));
  }
  const bool rational = surface.IsURational() || surface.IsVRational();
  numbers.put(rational);
  for (int i = 1; i <= surface.NbUPoles(); ++i) {
    for (int j = 1; j <= surface.NbVPoles(); ++j) {
      numbers.put(surface.Pole(i, j));
      if (rational) {
        numbers.put(surface.Weight(i, j));
      }
    }
  }
}

// False for a curve of another kind.
bool put_curve(Numbers& numbers, occ::handle<Geom2d_Curve> curve) {
  while (true) {
    const occ::handle<Geom2d_TrimmedCurve> trimmed = occ::down_cast<Geom2d_TrimmedCurve>(curve);
    if (trimmed.IsNull()) {
      break;
    }
    numbers.put(static_cast<int>(kTrimmed));
    numbers.put(trimmed->FirstParameter());
    numbers.put(trimmed->LastParameter());
    curve = trimmed->BasisCurve();
  }
  if (const occ::handle<Geom2d_Line> line = occ::down_cast<Geom2d_Line>(curve); !line.IsNull()) {
    numbers.put(static_cast<int>(kLine));
    numbers.put(line->Location());
    const gp_Dir2d direction = line->Direction();
    numbers.put(direction.X());
    numbers.put(direction.Y());
    return true;
  }
  if (const occ::handle<Geom2d_BezierCurve> bezier = occ::down_cast<Geom2d_BezierCurve>(curve); !bezier.IsNull()) {
    numbers.put(static_cast<int>(kBezier));
    numbers.put(bezier->NbPoles());
    numbers.put(bezier->IsRational());
    for (int i = 1; i <= bezier->NbPoles(); ++i) {
      numbers.put(bezier->Pole(i));
      numbers.put(bezier->Weight(i));
    }
    return true;
  }
  if (const occ::handle<Geom2d_BSplineCurve> spline = occ::down_cast<Geom2d_BSplineCurve>(curve); !spline.IsNull()) {
    numbers.put(static_cast<int>(kBSpline));
    numbers.put(spline->Degree());
    numbers.put(spline->IsPeriodic());
    numbers.put(spline->IsRational());
    numbers.put(spline->NbKnots());
    numbers.put(spline->NbPoles());
    for (int i = 1; i <= spline->NbKnots(); ++i) {
      numbers.put(spline->Knot(i));
      numbers.put(spline->Multiplicity(i));
    }
    for (int i = 1; i <= spline->NbPoles(); ++i) {
      numbers.put(spline->Pole(i));
      numbers.put(spline->Weight(i));
    }
    return true;
  }
  return false;
}

// The kept integrals, the one asked for longest ago first. Asked for by the
// faces of a body on all cores.
class Store {
public:
  std::shared_ptr<const KeptIntegral> find(const FaceKey& key) {
    const std::lock_guard<std::mutex> lock(mutex_);
    const auto at = position(key);
    if (at == entries_.end()) {
      return nullptr;
    }
    entries_.splice(entries_.end(), entries_, at);
    return at->integral;
  }

  void keep(FaceKey key, std::shared_ptr<const KeptIntegral> integral) {
    const std::size_t size = key.numbers.size();
    if (size > kMostNumbers) {
      return;
    }
    const std::lock_guard<std::mutex> lock(mutex_);
    // (Two threads can have made the same one.)
    if (position(key) != entries_.end()) {
      return;
    }
    entries_.push_back({std::move(key), std::move(integral)});
    by_hash_.emplace(entries_.back().key.hash, std::prev(entries_.end()));
    numbers_ += size;
    while (entries_.size() > kMostKept || numbers_ > kMostNumbers) {
      forget_first();
    }
  }

private:
  struct Entry {
    FaceKey key;
    std::shared_ptr<const KeptIntegral> integral;
  };
  using Entries = std::list<Entry>;

  // The entry of the key, the end when there is none.
  Entries::iterator position(const FaceKey& key) {
    const auto [first, last] = by_hash_.equal_range(key.hash);
    for (auto it = first; it != last; ++it) {
      if (it->second->key.numbers == key.numbers) {
        return it->second;
      }
    }
    return entries_.end();
  }

  void forget_first() {
    const auto [first, last] = by_hash_.equal_range(entries_.front().key.hash);
    for (auto it = first; it != last; ++it) {
      if (it->second == entries_.begin()) {
        by_hash_.erase(it);
        break;
      }
    }
    numbers_ -= entries_.front().key.numbers.size();
    entries_.pop_front();
  }

  std::mutex mutex_;
  Entries entries_;
  std::unordered_multimap<std::uint64_t, Entries::iterator> by_hash_;
  std::size_t numbers_ = 0;
};

Store& store() {
  static Store kept;
  return kept;
}

} // namespace

std::optional<FaceKey> face_key(const TopoDS_Face& face) {
  const TopoDS_Face forward = TopoDS::Face(face.Oriented(TopAbs_FORWARD));
  TopLoc_Location location;
  const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(forward, location);
  if (surface.IsNull()) {
    return std::nullopt;
  }
  Numbers numbers;
  occ::handle<Geom_Surface> basis = surface;
  while (true) {
    const occ::handle<Geom_RectangularTrimmedSurface> trimmed = occ::down_cast<Geom_RectangularTrimmedSurface>(basis);
    if (trimmed.IsNull()) {
      break;
    }
    double u1 = 0.0;
    double u2 = 0.0;
    double v1 = 0.0;
    double v2 = 0.0;
    trimmed->Bounds(u1, u2, v1, v2);
    numbers.put(static_cast<int>(kTrimmed));
    numbers.put(u1);
    numbers.put(u2);
    numbers.put(v1);
    numbers.put(v2);
    basis = trimmed->BasisSurface();
  }
  const occ::handle<Geom_BSplineSurface> spline = occ::down_cast<Geom_BSplineSurface>(basis);
  if (spline.IsNull() || (spline->NbUKnots() - 1) * (spline->NbVKnots() - 1) < kKeptSpans) {
    return std::nullopt;
  }
  numbers.put(static_cast<int>(kBSpline));
  put_surface(numbers, *spline);
  const gp_Trsf placed = location.Transformation();
  numbers.put(static_cast<int>(placed.Form()));
  numbers.put(placed.ScaleFactor());
  for (int row = 1; row <= 3; ++row) {
    for (int column = 1; column <= 4; ++column) {
      numbers.put(placed.Value(row, column));
    }
  }
  // The edges as the integral goes through them, with which of the face's
  // vertices each has at its ends (where two curves meet at one, a gap
  // between them is closed).
  NCollection_IndexedMap<TopoDS_Shape, TopTools_ShapeMapHasher> vertices;
  const auto put_vertex = [&](const TopoDS_Vertex& vertex) {
    numbers.put(vertex.IsNull() ? 0 : vertices.Add(vertex));
  };
  for (TopExp_Explorer it(forward, TopAbs_EDGE); it.More(); it.Next()) {
    const TopoDS_Edge& edge = TopoDS::Edge(it.Current());
    double first = 0.0;
    double last = 0.0;
    const occ::handle<Geom2d_Curve> curve = BRep_Tool::CurveOnSurface(edge, surface, location, first, last);
    if (curve.IsNull()) {
      return std::nullopt;
    }
    numbers.put(static_cast<int>(edge.Orientation()));
    numbers.put(first);
    numbers.put(last);
    if (!put_curve(numbers, curve)) {
      return std::nullopt;
    }
    put_vertex(TopExp::FirstVertex(edge, true));
    put_vertex(TopExp::LastVertex(edge, true));
  }
  return numbers.key();
}

std::shared_ptr<const KeptIntegral> kept_integral(const FaceKey& key) { return store().find(key); }

void keep_integral(FaceKey key, std::shared_ptr<const KeptIntegral> integral) {
  store().keep(std::move(key), std::move(integral));
}

} // namespace mitcad::analysis::detail
