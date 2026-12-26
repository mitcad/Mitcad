// SPDX-License-Identifier: MIT
#include "CamSection.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QCoreApplication>

#include "../framework/LengthUnits.hpp"

namespace mitcad::cam {
namespace {

// Heights closer than this are one (mm).
constexpr double kSame = 1e-6;

double lerp(double a, double b, double t) { return a + (b - a) * t; }

// The grid's place of `at` along a direction of `count` nodes `step`
// apart from `origin`: the node before it and how far on to the next;
// none off the grid.
std::optional<std::pair<int, double>> placeOn(double origin, double step, int count, double at) {
  if (count < 1 || !(step > 0.0)) {
    return std::nullopt;
  }
  const double f = (at - origin) / step;
  const double last = static_cast<double>(count - 1);
  if (f < -1e-9 || f > last + 1e-9) {
    return std::nullopt;
  }
  if (count == 1) {
    return std::pair{0, 0.0};
  }
  const double clamped = std::clamp(f, 0.0, last);
  const int k = std::min(static_cast<int>(clamped), count - 2);
  return std::pair{k, clamped - k};
}

struct Emitter {
  const StockSection& section;
  const WorkFrame& frame;
  SectionMesh& mesh;

  // A work point of an upright section's (s, z).
  Point3 work(double s, double z) const {
    return section.axis == SectionAxis::Y ? Point3{s, section.at, z} : Point3{section.at, s, z};
  }
  int vertex(const Point3& w) {
    const Point3 m = frame.valid ? frame.toModel(w) : w;
    mesh.points.push_back(static_cast<float>(m[0]));
    mesh.points.push_back(static_cast<float>(m[1]));
    mesh.points.push_back(static_cast<float>(m[2]));
    return static_cast<int>(mesh.points.size() / 3) - 1;
  }
  void triangle(int a, int b, int c, SectionKind kind) {
    mesh.triangles.insert(mesh.triangles.end(), {a, b, c});
    mesh.kinds.push_back(static_cast<unsigned char>(kind));
  }
  // The band between `lower` and `upper` from sample a to sample b (each
  // at both ends), when it has some height.
  void band(double sa, double sb, double la, double ua, double lb, double ub, SectionKind kind) {
    if (ua - la <= kSame && ub - lb <= kSame) {
      return;
    }
    const int p0 = vertex(work(sa, la));
    const int p1 = vertex(work(sb, lb));
    const int p2 = vertex(work(sb, std::max(ub, lb)));
    const int p3 = vertex(work(sa, std::max(ua, la)));
    triangle(p0, p1, p2, kind);
    triangle(p0, p2, p3, kind);
  }
  void segment(std::vector<float>& into, const Point3& a, const Point3& b) const {
    for (const Point3& w : {a, b}) {
      const Point3 m = frame.valid ? frame.toModel(w) : w;
      into.insert(into.end(), {static_cast<float>(m[0]), static_cast<float>(m[1]), static_cast<float>(m[2])});
    }
  }
};

// Where the stock's top crosses `z` between samples a and b (along s).
double crossing(const SectionSample& a, const SectionSample& b, double z) {
  const double d = b.stock - a.stock;
  if (std::abs(d) < kSame) {
    return (a.s + b.s) / 2.0;
  }
  return lerp(a.s, b.s, std::clamp((z - a.stock) / d, 0.0, 1.0));
}

bool material(signed char kind) {
  return kind == static_cast<signed char>(SectionKind::Left) || kind == static_cast<signed char>(SectionKind::Part);
}

} // namespace

StockSection stockSection(const StockGrid& grid, const std::vector<float>& heights, const std::vector<float>& part,
                          SectionAxis axis, double at, double tolerance) {
  StockSection section;
  section.axis = axis;
  section.at = at;
  section.bottom = grid.bottom;
  section.tolerance = tolerance;
  section.grid = grid;
  if (!grid.valid() || heights.size() != grid.nodes()) {
    return section;
  }
  section.hasPart = part.size() == grid.nodes();
  const auto node = [&](int i, int j) {
    return static_cast<std::size_t>(j) * static_cast<std::size_t>(grid.nx) + static_cast<std::size_t>(i);
  };
  const auto partAt = [&](std::size_t n) {
    return section.hasPart ? static_cast<double>(part[n]) : grid.bottom;
  };
  if (axis == SectionAxis::Z) {
    double top = grid.bottom;
    for (const float h : heights) {
      top = std::max(top, static_cast<double>(h));
    }
    if (section.hasPart) {
      for (const float h : part) {
        top = std::max(top, static_cast<double>(h));
      }
    }
    if (at < grid.bottom - 1e-9 || at > top + 1e-9) {
      return section;
    }
    section.kinds.assign(grid.nodes(), -1);
    bool any = false;
    for (std::size_t n = 0; n < grid.nodes(); ++n) {
      const double stock = heights[n];
      const double p = partAt(n);
      signed char kind = -1;
      if (stock > at) {
        kind = static_cast<signed char>(section.hasPart && p > at ? SectionKind::Part : SectionKind::Left);
      } else if (section.hasPart && p > at && p > stock + tolerance) {
        kind = static_cast<signed char>(SectionKind::Gouge);
      }
      section.kinds[n] = kind;
      any = any || kind >= 0;
    }
    if (!any) {
      section.kinds.clear();
    }
    return section;
  }
  // Upright: along X for a Y section, along Y for an X section.
  const bool alongX = axis == SectionAxis::Y;
  const auto place = alongX ? placeOn(grid.originY, grid.stepY, grid.ny, at)
                            : placeOn(grid.originX, grid.stepX, grid.nx, at);
  if (!place) {
    return section;
  }
  const auto [k, t] = *place;
  const int count = alongX ? grid.nx : grid.ny;
  const int across = alongX ? grid.ny : grid.nx;
  const int k1 = std::min(k + 1, across - 1);
  section.samples.reserve(static_cast<std::size_t>(count));
  for (int m = 0; m < count; ++m) {
    const std::size_t a = alongX ? node(m, k) : node(k, m);
    const std::size_t b = alongX ? node(m, k1) : node(k1, m);
    SectionSample sample;
    sample.s = alongX ? grid.originX + grid.stepX * m : grid.originY + grid.stepY * m;
    sample.stock = lerp(heights[a], heights[b], t);
    sample.part = lerp(partAt(a), partAt(b), t);
    section.samples.push_back(sample);
  }
  return section;
}

SectionMesh sectionMesh(const StockSection& section, const WorkFrame& frame) {
  SectionMesh mesh;
  Emitter out{section, frame, mesh};
  if (section.axis == SectionAxis::Z) {
    const StockGrid& g = section.grid;
    if (section.kinds.size() != g.nodes()) {
      return mesh;
    }
    const double z = section.at;
    // Each node's cell (half a step round it, within the grid), a row's
    // nodes of one kind one rectangle.
    const auto x0 = [&](int i) { return g.originX + g.stepX * std::max(i - 0.5, 0.0); };
    const auto x1 = [&](int i) { return g.originX + g.stepX * std::min(i + 0.5, g.nx - 1.0); };
    const auto y0 = [&](int j) { return g.originY + g.stepY * std::max(j - 0.5, 0.0); };
    const auto y1 = [&](int j) { return g.originY + g.stepY * std::min(j + 0.5, g.ny - 1.0); };
    const auto kindAt = [&](int i, int j) -> signed char {
      if (i < 0 || j < 0 || i >= g.nx || j >= g.ny) {
        return -1;
      }
      return section.kinds[static_cast<std::size_t>(j) * static_cast<std::size_t>(g.nx) + static_cast<std::size_t>(i)];
    };
    for (int j = 0; j < g.ny; ++j) {
      int i = 0;
      while (i < g.nx) {
        const signed char kind = kindAt(i, j);
        int end = i;
        while (end + 1 < g.nx && kindAt(end + 1, j) == kind) {
          ++end;
        }
        if (kind >= 0) {
          const int a = out.vertex({x0(i), y0(j), z});
          const int b = out.vertex({x1(end), y0(j), z});
          const int c = out.vertex({x1(end), y1(j), z});
          const int d = out.vertex({x0(i), y1(j), z});
          out.triangle(a, b, c, static_cast<SectionKind>(kind));
          out.triangle(a, c, d, static_cast<SectionKind>(kind));
        }
        i = end + 1;
      }
    }
    // The material's edge: a cell's side where the material ends.
    for (int j = 0; j < g.ny; ++j) {
      for (int i = 0; i < g.nx; ++i) {
        if (!material(kindAt(i, j))) {
          continue;
        }
        if (!material(kindAt(i - 1, j))) {
          out.segment(mesh.outline, {x0(i), y0(j), z}, {x0(i), y1(j), z});
        }
        if (!material(kindAt(i + 1, j))) {
          out.segment(mesh.outline, {x1(i), y0(j), z}, {x1(i), y1(j), z});
        }
        if (!material(kindAt(i, j - 1))) {
          out.segment(mesh.outline, {x0(i), y0(j), z}, {x1(i), y0(j), z});
        }
        if (!material(kindAt(i, j + 1))) {
          out.segment(mesh.outline, {x0(i), y1(j), z}, {x1(i), y1(j), z});
        }
      }
    }
    return mesh;
  }
  const std::vector<SectionSample>& samples = section.samples;
  const double bottom = section.bottom;
  const double tolerance = section.tolerance;
  for (std::size_t m = 0; m + 1 < samples.size(); ++m) {
    const SectionSample& a = samples[m];
    const SectionSample& b = samples[m + 1];
    // The part: from the bottom up to its top or the stock's, the lower.
    out.band(a.s, b.s, bottom, std::min(a.stock, a.part), bottom, std::min(b.stock, b.part), SectionKind::Part);
    // The material over it.
    out.band(a.s, b.s, std::max(a.part, bottom), std::max(a.stock, a.part), std::max(b.part, bottom),
             std::max(b.stock, b.part), SectionKind::Left);
    // The part cut into: from the stock's top up to the part's.
    if (section.hasPart) {
      const double ua = a.part > a.stock + tolerance ? a.part : a.stock;
      const double ub = b.part > b.stock + tolerance ? b.part : b.stock;
      out.band(a.s, b.s, a.stock, ua, b.stock, ub, SectionKind::Gouge);
    }
    out.segment(mesh.outline, out.work(a.s, a.stock), out.work(b.s, b.stock));
    out.segment(mesh.outline, out.work(a.s, bottom), out.work(b.s, bottom));
    if (section.hasPart && (a.part > bottom + kSame || b.part > bottom + kSame)) {
      out.segment(mesh.partLine, out.work(a.s, a.part), out.work(b.s, b.part));
    }
  }
  if (samples.size() >= 2) {
    out.segment(mesh.outline, out.work(samples.front().s, bottom), out.work(samples.front().s, samples.front().stock));
    out.segment(mesh.outline, out.work(samples.back().s, bottom), out.work(samples.back().s, samples.back().stock));
  }
  return mesh;
}

std::optional<SectionReading> sectionReading(const StockSection& section, const Point3& work) {
  SectionReading reading;
  if (section.axis == SectionAxis::Z) {
    const StockGrid& g = section.grid;
    if (section.kinds.size() != g.nodes()) {
      return std::nullopt;
    }
    const auto px = placeOn(g.originX, g.stepX, g.nx, work[0]);
    const auto py = placeOn(g.originY, g.stepY, g.ny, work[1]);
    if (!px || !py) {
      return std::nullopt;
    }
    const int i = std::min(px->first + (px->second >= 0.5 ? 1 : 0), g.nx - 1);
    const int j = std::min(py->first + (py->second >= 0.5 ? 1 : 0), g.ny - 1);
    const auto at = [&](int ii, int jj) {
      return section.kinds[static_cast<std::size_t>(jj) * static_cast<std::size_t>(g.nx) + static_cast<std::size_t>(ii)];
    };
    reading.stock = section.at;
    reading.inside = material(at(i, j));
    if (reading.inside) {
      int l = i;
      int r = i;
      while (l > 0 && material(at(l - 1, j))) {
        --l;
      }
      while (r + 1 < g.nx && material(at(r + 1, j))) {
        ++r;
      }
      reading.width = g.stepX * (std::min(r + 0.5, g.nx - 1.0) - std::max(l - 0.5, 0.0));
      int f = j;
      int b = j;
      while (f > 0 && material(at(i, f - 1))) {
        --f;
      }
      while (b + 1 < g.ny && material(at(i, b + 1))) {
        ++b;
      }
      reading.depth = g.stepY * (std::min(b + 0.5, g.ny - 1.0) - std::max(f - 0.5, 0.0));
    }
    return reading;
  }
  const std::vector<SectionSample>& samples = section.samples;
  if (samples.empty()) {
    return std::nullopt;
  }
  const double s = section.axis == SectionAxis::Y ? work[0] : work[1];
  const double z = work[2];
  if (s < samples.front().s - 1e-9 || s > samples.back().s + 1e-9) {
    return std::nullopt;
  }
  std::size_t m = 0;
  while (m + 2 < samples.size() && samples[m + 1].s < s) {
    ++m;
  }
  const SectionSample& a = samples[m];
  const SectionSample& b = samples[std::min(m + 1, samples.size() - 1)];
  const double t = b.s > a.s ? std::clamp((s - a.s) / (b.s - a.s), 0.0, 1.0) : 0.0;
  reading.stock = lerp(a.stock, b.stock, t);
  const double part = lerp(a.part, b.part, t);
  if (section.hasPart && part > section.bottom + kSame) {
    reading.part = part;
  }
  reading.inside = z >= section.bottom - 1e-9 && z <= reading.stock + 1e-9;
  if (reading.inside) {
    // The run of places whose top is over `z` round the point, its ends
    // where the top crosses `z`.
    std::size_t lo = t < 0.5 ? m : std::min(m + 1, samples.size() - 1);
    std::size_t hi = lo;
    if (samples[lo].stock <= z) {
      // Between two places, the nearer under z: the other one.
      lo = hi = (lo == m) ? std::min(m + 1, samples.size() - 1) : m;
    }
    double left = samples.front().s;
    double right = samples.back().s;
    if (samples[lo].stock > z) {
      while (lo > 0 && samples[lo - 1].stock > z) {
        --lo;
      }
      while (hi + 1 < samples.size() && samples[hi + 1].stock > z) {
        ++hi;
      }
      if (lo > 0) {
        left = crossing(samples[lo - 1], samples[lo], z);
      }
      if (hi + 1 < samples.size()) {
        right = crossing(samples[hi], samples[hi + 1], z);
      }
      reading.width = right - left;
    }
  }
  return reading;
}

// The words are the main window's in the catalogues, where they were first.
QString sectionReadingText(const StockSection& section, const SectionReading& reading, const Point3& work,
                           const QString& unit) {
  const auto place = [&unit](double millimetres) {
    return QString::number(millimetres / lengthUnitSize(unit), 'f', decimalsInUnit(2, unit));
  };
  const auto length = [&unit](double millimetres) { return lengthToRead(millimetres, unit); };
  if (section.axis == SectionAxis::Z) {
    return reading.inside && reading.width && reading.depth
               ? QCoreApplication::translate("mitcad::MainWindow", "Z %1: the material %2 wide in X, %3 in Y")
                     .arg(place(section.at), length(*reading.width), length(*reading.depth))
               : QCoreApplication::translate("mitcad::MainWindow", "Z %1: no material here")
                     .arg(place(section.at));
  }
  const bool alongX = section.axis == SectionAxis::Y;
  QString text = QCoreApplication::translate("mitcad::MainWindow", "%1 %2: stock top Z %3")
                     .arg(alongX ? QStringLiteral("X") : QStringLiteral("Y"), place(alongX ? work[0] : work[1]),
                          place(reading.stock));
  if (reading.part) {
    const double left = reading.stock - *reading.part;
    text += QCoreApplication::translate("mitcad::MainWindow", ", part top Z %1").arg(place(*reading.part));
    text += left < -section.tolerance
                ? QCoreApplication::translate("mitcad::MainWindow", " (cut %1 into the part)").arg(length(-left))
                : QCoreApplication::translate("mitcad::MainWindow", " (%1 left)").arg(length(std::max(left, 0.0)));
  }
  if (reading.inside && reading.width) {
    text += QCoreApplication::translate("mitcad::MainWindow", "; at Z %1 the material is %2 wide")
                .arg(place(work[2]), length(*reading.width));
  }
  return text;
}

QString sectionLog(const StockSection& section, bool flipped) {
  const QString axis = section.axis == SectionAxis::X ? QStringLiteral("X")
                       : section.axis == SectionAxis::Y ? QStringLiteral("Y")
                                                        : QStringLiteral("Z");
  QString text = QStringLiteral("CAM section: %1 = %2").arg(axis, shortNumber(section.at));
  if (section.empty()) {
    return text + QStringLiteral(", misses the stock");
  }
  int gouges = 0;
  if (section.axis == SectionAxis::Z) {
    int inside = 0;
    for (const signed char kind : section.kinds) {
      inside += kind >= 0 ? 1 : 0;
      gouges += kind == static_cast<signed char>(SectionKind::Gouge) ? 1 : 0;
    }
    text += QStringLiteral(", %1 nodes").arg(inside);
  } else {
    for (const SectionSample& sample : section.samples) {
      gouges += section.hasPart && sample.part > sample.stock + section.tolerance ? 1 : 0;
    }
    text += QStringLiteral(", %1 places").arg(section.samples.size());
  }
  text += QStringLiteral(", %1 cut into the part").arg(gouges);
  return flipped ? text + QStringLiteral(", flipped") : text;
}

} // namespace mitcad::cam
