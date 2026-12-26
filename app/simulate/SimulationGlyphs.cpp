// SPDX-License-Identifier: MIT
// A simulation study's glyphs in the view (mitcad#3881): see
// SimulationGlyphs.hpp.
#include "SimulationGlyphs.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <utility>

#include <QJsonArray>

namespace mitcad::simulate {
namespace {

Point3 add(const Point3& a, const Point3& b) { return {a[0] + b[0], a[1] + b[1], a[2] + b[2]}; }
Point3 sub(const Point3& a, const Point3& b) { return {a[0] - b[0], a[1] - b[1], a[2] - b[2]}; }
Point3 scaled(const Point3& a, float s) { return {a[0] * s, a[1] * s, a[2] * s}; }
float dot(const Point3& a, const Point3& b) { return a[0] * b[0] + a[1] * b[1] + a[2] * b[2]; }
Point3 cross(const Point3& a, const Point3& b) {
  return {a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]};
}
float length(const Point3& a) { return std::sqrt(dot(a, a)); }
bool unit(Point3& a) {
  const float n = length(a);
  if (!(n > 1e-12f) || !std::isfinite(n)) {
    return false;
  }
  a = scaled(a, 1.0f / n);
  return true;
}

// Two unit directions square to `n` (a unit vector) and to each other.
std::pair<Point3, Point3> across(const Point3& n) {
  const Point3 axis = std::abs(n[0]) < 0.9f ? Point3{1.0f, 0.0f, 0.0f} : Point3{0.0f, 1.0f, 0.0f};
  Point3 u = cross(n, axis);
  unit(u);
  return {u, cross(n, u)};
}

void line(std::vector<float>& out, const Point3& a, const Point3& b) {
  out.insert(out.end(), {a[0], a[1], a[2], b[0], b[1], b[2]});
}

// A JSON array of three numbers as a point; false when it is not one.
bool pointOf(const QJsonValue& value, Point3& point) {
  const QJsonArray array = value.toArray();
  if (array.size() != 3) {
    return false;
  }
  for (int k = 0; k < 3; ++k) {
    point[static_cast<std::size_t>(k)] = static_cast<float>(array.at(k).toDouble());
  }
  return true;
}

bool numbers(const QJsonValue& value, int group, std::vector<float>& out) {
  const QJsonArray array = value.toArray();
  if (array.size() % group != 0) {
    return false;
  }
  out.reserve(static_cast<std::size_t>(array.size()));
  for (const QJsonValue& number : array) {
    out.push_back(static_cast<float>(number.toDouble()));
  }
  return true;
}

// An arrow's head at `tip`, pointing along `direction`, `size` long.
void head(std::vector<float>& out, const Point3& tip, const Point3& direction, float size) {
  const auto [u, v] = across(direction);
  const Point3 base = sub(tip, scaled(direction, size));
  const float radius = 0.4f * size;
  for (const Point3& side : {u, v, scaled(u, -1.0f), scaled(v, -1.0f)}) {
    line(out, tip, add(base, scaled(side, radius)));
  }
}

// A turning body's arrow (mitcad#6149): the axis through `at`, and three
// quarters of a circle about it that end in a head, the way the body turns
// by the right-hand rule about `axis` (a unit vector).
void turning(std::vector<float>& out, const Point3& at, const Point3& axis, float size, float headSize) {
  line(out, sub(at, scaled(axis, 0.6f * size)), add(at, scaled(axis, 0.6f * size)));
  const auto [u, v] = across(axis);
  const float radius = 0.4f * size;
  constexpr int kSteps = 18;
  constexpr float kStep = 1.5f * 3.14159265f / static_cast<float>(kSteps);
  const auto around = [&, first = u, second = v](float angle) {
    return add(at, scaled(add(scaled(first, std::cos(angle)), scaled(second, std::sin(angle))), radius));
  };
  Point3 last = around(0.0f);
  for (int k = 1; k <= kSteps; ++k) {
    const Point3 next = around(kStep * static_cast<float>(k));
    line(out, last, next);
    last = next;
  }
  const float end = kStep * static_cast<float>(kSteps);
  const Point3 way = add(scaled(u, -std::sin(end)), scaled(v, std::cos(end)));
  head(out, last, way, headSize);
}

// The hatching of a triangle: lines `spacing` apart, the same across
// neighboring triangles of a flat face.
void hatch(std::vector<float>& out, const Point3& a, const Point3& b, const Point3& c, float spacing) {
  Point3 normal = cross(sub(b, a), sub(c, a));
  if (!unit(normal) || !(spacing > 0.0f)) {
    return;
  }
  const float third = 0.57735f;
  const Point3 reference =
      std::abs(dot(normal, {third, third, third})) < 0.95f ? Point3{third, third, third} : Point3{1.0f, 0.0f, 0.0f};
  Point3 along = cross(normal, reference);
  if (!unit(along)) {
    return;
  }
  const Point3 step = cross(normal, along); // across the lines
  const Point3 corners[3] = {a, b, c};
  float t[3];
  for (int k = 0; k < 3; ++k) {
    t[k] = dot(step, corners[k]);
  }
  const float low = std::min({t[0], t[1], t[2]});
  const float high = std::max({t[0], t[1], t[2]});
  constexpr int kMostLines = 200;
  int lines = 0;
  for (float at = std::ceil(low / spacing) * spacing; at <= high && lines < kMostLines; at += spacing, ++lines) {
    Point3 ends[2];
    int found = 0;
    for (int k = 0; k < 3 && found < 2; ++k) {
      const int j = (k + 1) % 3;
      const float tk = t[k];
      const float tj = t[j];
      if ((at < std::min(tk, tj)) || (at > std::max(tk, tj)) || tk == tj) {
        continue;
      }
      ends[found++] = add(corners[k], scaled(sub(corners[j], corners[k]), (at - tk) / (tj - tk)));
    }
    if (found == 2 && length(sub(ends[0], ends[1])) > 1e-6f * spacing) {
      line(out, ends[0], ends[1]);
    }
  }
}

// ---------------------------------------------------------------------------
// The solids (mitcad#6728)

constexpr int kSides = 12; // around a cone or a shaft
constexpr float kTurn = 2.0f * 3.14159265f;

void corner(GlyphSolid& out, const Point3& at, const Point3& normal) {
  out.points.insert(out.points.end(), {at[0], at[1], at[2]});
  out.normals.insert(out.normals.end(), {normal[0], normal[1], normal[2]});
}

// A triangle whose corners have these normals.
void facet(GlyphSolid& out, const std::array<Point3, 3>& at, const std::array<Point3, 3>& normals) {
  for (std::size_t k = 0; k < 3; ++k) {
    corner(out, at[k], normals[k]);
  }
}

// A round solid from `from` to `to`, its radii there, closed at both ends: a
// shaft, or a cone where one radius is 0.
void turned(GlyphSolid& out, const Point3& from, const Point3& to, float radiusFrom, float radiusTo) {
  Point3 axis = sub(to, from);
  const float tall = length(axis);
  if (!unit(axis)) {
    return;
  }
  const auto [u, v] = across(axis);
  // The side leans by the radii's difference over its length.
  const float lean = (radiusFrom - radiusTo) / tall;
  const auto spoke = [first = u, second = v](int k) {
    const float angle = kTurn * static_cast<float>(k) / static_cast<float>(kSides);
    return add(scaled(first, std::cos(angle)), scaled(second, std::sin(angle)));
  };
  for (int k = 0; k < kSides; ++k) {
    const Point3 a = spoke(k);
    const Point3 b = spoke(k + 1);
    Point3 na = add(a, scaled(axis, lean));
    Point3 nb = add(b, scaled(axis, lean));
    unit(na);
    unit(nb);
    const Point3 a0 = add(from, scaled(a, radiusFrom));
    const Point3 b0 = add(from, scaled(b, radiusFrom));
    const Point3 a1 = add(to, scaled(a, radiusTo));
    const Point3 b1 = add(to, scaled(b, radiusTo));
    if (radiusFrom > 0.0f) {
      facet(out, {a0, b0, b1}, {na, nb, nb});
      facet(out, {from, b0, a0}, {scaled(axis, -1.0f), scaled(axis, -1.0f), scaled(axis, -1.0f)});
    }
    if (radiusTo > 0.0f) {
      facet(out, {a0, b1, a1}, {na, nb, na});
      facet(out, {to, a1, b1}, {axis, axis, axis});
    }
  }
}

// A box around `centre`: `half` its half sizes along the three unit
// directions `along`.
void block(GlyphSolid& out, const Point3& centre, const std::array<Point3, 3>& along, const std::array<float, 3>& half) {
  for (std::size_t k = 0; k < 3; ++k) {
    const Point3 u = scaled(along[(k + 1) % 3], half[(k + 1) % 3]);
    const Point3 v = scaled(along[(k + 2) % 3], half[(k + 2) % 3]);
    for (const float side : {-1.0f, 1.0f}) {
      const Point3 normal = scaled(along[k], side);
      const Point3 middle = add(centre, scaled(normal, half[k]));
      const Point3 a = sub(sub(middle, u), v);
      const Point3 b = sub(add(middle, u), v);
      const Point3 c = add(add(middle, u), v);
      const Point3 d = add(sub(middle, u), v);
      facet(out, {a, b, c}, {normal, normal, normal});
      facet(out, {a, c, d}, {normal, normal, normal});
    }
  }
}

} // namespace

GlyphSet GlyphSet::of(const QJsonObject& answer) {
  GlyphSet set;
  set.study = answer.value(QStringLiteral("study")).toString();
  for (const QJsonValue& value : answer.value(QStringLiteral("glyphs")).toArray()) {
    const QJsonObject entry = value.toObject();
    StudyGlyph glyph;
    const QString kind = entry.value(QStringLiteral("kind")).toString();
    if (kind == QStringLiteral("support")) {
      glyph.kind = StudyGlyph::Kind::Support;
    } else if (kind == QStringLiteral("load")) {
      glyph.kind = StudyGlyph::Kind::Load;
    } else if (kind == QStringLiteral("contact")) {
      glyph.kind = StudyGlyph::Kind::Contact;
    } else if (kind == QStringLiteral("member")) {
      glyph.kind = StudyGlyph::Kind::Member;
    } else {
      continue;
    }
    glyph.name = entry.value(QStringLiteral("name")).toString();
    glyph.type = entry.value(QStringLiteral("type")).toString();
    glyph.side = entry.value(QStringLiteral("side")).toInt();
    glyph.hatched = entry.value(QStringLiteral("hatched")).toBool();
    if (!numbers(entry.value(QStringLiteral("triangles")), 9, glyph.triangles) ||
        !numbers(entry.value(QStringLiteral("segments")), 6, glyph.segments) ||
        !numbers(entry.value(QStringLiteral("points")), 3, glyph.points)) {
      continue;
    }
    for (const QJsonValue& anchor : entry.value(QStringLiteral("anchors")).toArray()) {
      StudyGlyph::Anchor read;
      if (pointOf(anchor.toObject().value(QStringLiteral("at")), read.at) &&
          pointOf(anchor.toObject().value(QStringLiteral("normal")), read.normal) && unit(read.normal)) {
        glyph.anchors.push_back(read);
      }
    }
    for (const QJsonValue& arrow : entry.value(QStringLiteral("arrows")).toArray()) {
      const QJsonObject object = arrow.toObject();
      StudyGlyph::Arrow read;
      read.length = static_cast<float>(object.value(QStringLiteral("length")).toDouble());
      read.twin = object.value(QStringLiteral("double")).toBool();
      if (pointOf(object.value(QStringLiteral("at")), read.at) &&
          pointOf(object.value(QStringLiteral("direction")), read.direction) && unit(read.direction) &&
          read.length > 0.0f) {
        glyph.arrows.push_back(read);
      }
    }
    set.glyphs.push_back(std::move(glyph));
  }
  return set;
}

QString GlyphSet::log() const {
  if (empty()) {
    return QStringLiteral("Simulation glyphs: none");
  }
  int supports = 0;
  int loads = 0;
  int sides = 0;
  int symbols = 0;
  int arrows = 0;
  int hatched = 0;
  int members = 0;
  for (const StudyGlyph& glyph : glyphs) {
    switch (glyph.kind) {
    case StudyGlyph::Kind::Support:
      ++supports;
      break;
    case StudyGlyph::Kind::Load:
      ++loads;
      break;
    case StudyGlyph::Kind::Contact:
      ++sides;
      break;
    case StudyGlyph::Kind::Member:
      ++members;
      break;
    }
    symbols += static_cast<int>(glyph.anchors.size());
    arrows += static_cast<int>(glyph.arrows.size());
    if (glyph.kind == StudyGlyph::Kind::Load && glyph.hatched) {
      hatched += static_cast<int>(glyph.triangles.size() / 9);
    }
  }
  QString line = QStringLiteral("Simulation glyphs: %1 %2 support(s), %3 load(s), %4 contact side(s); %5 symbols, "
                                "%6 arrows, %7 hatched face triangle(s)")
                     .arg(study)
                     .arg(supports)
                     .arg(loads)
                     .arg(sides)
                     .arg(symbols)
                     .arg(arrows)
                     .arg(hatched);
  // Only a study with beams or shells says so: the older lines stay.
  if (members > 0) {
    line += QStringLiteral(", %1 member(s)").arg(members);
  }
  return line;
}

float GlyphSet::symbolSize() const {
  if (size > 0.0f) {
    return size;
  }
  Point3 low{std::numeric_limits<float>::max(), std::numeric_limits<float>::max(),
             std::numeric_limits<float>::max()};
  Point3 high{std::numeric_limits<float>::lowest(), std::numeric_limits<float>::lowest(),
              std::numeric_limits<float>::lowest()};
  bool any = false;
  const auto take = [&](const float* p) {
    any = true;
    for (std::size_t k = 0; k < 3; ++k) {
      low[k] = std::min(low[k], p[k]);
      high[k] = std::max(high[k], p[k]);
    }
  };
  for (const StudyGlyph& glyph : glyphs) {
    for (const std::vector<float>* list : {&glyph.triangles, &glyph.segments, &glyph.points}) {
      for (std::size_t i = 0; i + 2 < list->size(); i += 3) {
        take(list->data() + i);
      }
    }
    for (const StudyGlyph::Anchor& anchor : glyph.anchors) {
      take(anchor.at.data());
    }
    for (const StudyGlyph::Arrow& arrow : glyph.arrows) {
      take(arrow.at.data());
    }
  }
  const float diagonal = any ? length(sub(high, low)) : 0.0f;
  return diagonal > 0.0f && std::isfinite(diagonal) ? diagonal / 40.0f : 1.0f;
}

GlyphSet GlyphSet::between(const GlyphSet& rest, float share) const {
  GlyphSet moved = *this;
  if (rest.glyphs.size() != glyphs.size()) {
    return moved;
  }
  const auto mix = [share](std::vector<float>& to, const std::vector<float>& from) {
    if (to.size() != from.size()) {
      return;
    }
    for (std::size_t i = 0; i < to.size(); ++i) {
      to[i] = from[i] + share * (to[i] - from[i]);
    }
  };
  const auto place = [share](const Point3& from, const Point3& to) { return add(from, scaled(sub(to, from), share)); };
  for (std::size_t g = 0; g < glyphs.size(); ++g) {
    StudyGlyph& glyph = moved.glyphs[g];
    const StudyGlyph& still = rest.glyphs[g];
    mix(glyph.triangles, still.triangles);
    mix(glyph.segments, still.segments);
    mix(glyph.points, still.points);
    if (glyph.anchors.size() == still.anchors.size()) {
      for (std::size_t i = 0; i < glyph.anchors.size(); ++i) {
        glyph.anchors[i].at = place(still.anchors[i].at, glyph.anchors[i].at);
      }
    }
    if (glyph.arrows.size() == still.arrows.size()) {
      for (std::size_t i = 0; i < glyph.arrows.size(); ++i) {
        glyph.arrows[i].at = place(still.arrows[i].at, glyph.arrows[i].at);
      }
    }
  }
  return moved;
}

GlyphLines glyphLines(const GlyphSet& set, bool shaded) {
  GlyphLines out;
  const float size = set.symbolSize();
  for (const StudyGlyph& glyph : set.glyphs) {
    if (glyph.kind == StudyGlyph::Kind::Support) {
      if (shaded) {
        continue;
      }
      const bool fixed = glyph.type == QStringLiteral("fixed");
      const bool elastic = glyph.type == QStringLiteral("elastic");
      for (const StudyGlyph::Anchor& anchor : glyph.anchors) {
        if (elastic) {
          // A spring: a zigzag out along the normal onto a bar
          // (mitcad#6151).
          const auto [side, other] = across(anchor.normal);
          Point3 from = anchor.at;
          constexpr int kTurns = 6;
          for (int k = 1; k <= kTurns; ++k) {
            const float out1 = 1.4f * size * static_cast<float>(k) / static_cast<float>(kTurns);
            const float swing = k == kTurns ? 0.0f : (k % 2 == 0 ? -0.35f : 0.35f) * size;
            const Point3 to = add(add(anchor.at, scaled(anchor.normal, out1)), scaled(side, swing));
            line(out.support, from, to);
            from = to;
          }
          line(out.support, add(from, scaled(side, 0.6f * size)), sub(from, scaled(side, 0.6f * size)));
          line(out.support, add(from, scaled(other, 0.6f * size)), sub(from, scaled(other, 0.6f * size)));
          continue;
        }
        // A cone standing on the surface: its tip on it, its base a
        // symbol's size out along the normal.
        const auto [u, v] = across(anchor.normal);
        const Point3 centre = add(anchor.at, scaled(anchor.normal, size));
        Point3 base[3];
        for (int k = 0; k < 3; ++k) {
          const float angle = 2.0943951f * static_cast<float>(k);
          base[k] = add(centre, scaled(add(scaled(u, std::cos(angle)), scaled(v, std::sin(angle))), 0.5f * size));
          line(out.support, anchor.at, base[k]);
        }
        for (int k = 0; k < 3; ++k) {
          line(out.support, base[k], base[(k + 1) % 3]);
        }
        if (fixed) {
          // A bar across its base: held in every direction.
          const Point3 bar = add(anchor.at, scaled(anchor.normal, 1.2f * size));
          line(out.support, add(bar, scaled(u, 0.7f * size)), sub(bar, scaled(u, 0.7f * size)));
          line(out.support, add(bar, scaled(v, 0.7f * size)), sub(bar, scaled(v, 0.7f * size)));
        }
      }
    } else if (glyph.kind == StudyGlyph::Kind::Load) {
      for (const StudyGlyph::Arrow& arrow : glyph.arrows) {
        if (shaded) {
          break;
        }
        if (glyph.type == QStringLiteral("rotation")) {
          turning(out.load, arrow.at, arrow.direction, arrow.length, std::min(0.25f * arrow.length, 1.5f * size));
          continue;
        }
        const Point3 tail = sub(arrow.at, scaled(arrow.direction, arrow.length));
        line(out.load, tail, arrow.at);
        const float headSize = std::min(0.25f * arrow.length, 1.5f * size);
        head(out.load, arrow.at, arrow.direction, headSize);
        if (arrow.twin) {
          head(out.load, sub(arrow.at, scaled(arrow.direction, 0.7f * headSize)), arrow.direction, headSize);
        }
      }
      if (glyph.type == QStringLiteral("point_mass")) {
        // An octahedron at its center, lines to the faces that carry it.
        for (std::size_t i = 0; !shaded && i + 2 < glyph.points.size(); i += 3) {
          const Point3 at{glyph.points[i], glyph.points[i + 1], glyph.points[i + 2]};
          const Point3 tips[6] = {add(at, {size, 0.0f, 0.0f}), add(at, {0.0f, size, 0.0f}),
                                  sub(at, {size, 0.0f, 0.0f}), sub(at, {0.0f, size, 0.0f}),
                                  add(at, {0.0f, 0.0f, size}), sub(at, {0.0f, 0.0f, size})};
          for (int k = 0; k < 4; ++k) {
            line(out.load, tips[k], tips[(k + 1) % 4]);
            line(out.load, tips[k], tips[4]);
            line(out.load, tips[k], tips[5]);
          }
        }
        for (std::size_t i = 0; i + 5 < glyph.segments.size(); i += 6) {
          const float* s = glyph.segments.data() + i;
          line(out.load, {s[0], s[1], s[2]}, {s[3], s[4], s[5]});
        }
      }
      if (glyph.hatched) {
        for (std::size_t i = 0; i + 8 < glyph.triangles.size(); i += 9) {
          const float* t = glyph.triangles.data() + i;
          hatch(out.load, {t[0], t[1], t[2]}, {t[3], t[4], t[5]}, {t[6], t[7], t[8]}, 0.8f * size);
        }
      }
    }
  }
  return out;
}

GlyphSolids glyphSolids(const GlyphSet& set) {
  GlyphSolids out;
  const float size = set.symbolSize();
  for (const StudyGlyph& glyph : set.glyphs) {
    if (glyph.kind == StudyGlyph::Kind::Support) {
      const bool fixed = glyph.type == QStringLiteral("fixed");
      const bool elastic = glyph.type == QStringLiteral("elastic");
      for (const StudyGlyph::Anchor& anchor : glyph.anchors) {
        const auto [u, v] = across(anchor.normal);
        const Point3 out1 = add(anchor.at, scaled(anchor.normal, size));
        if (elastic) {
          // A spring: discs on a rod, under its plate.
          turned(out.support, anchor.at, add(anchor.at, scaled(anchor.normal, 1.3f * size)), 0.12f * size, 0.12f * size);
          for (int k = 0; k < 4; ++k) {
            const Point3 low = add(anchor.at, scaled(anchor.normal, (0.15f + 0.28f * static_cast<float>(k)) * size));
            turned(out.support, low, add(low, scaled(anchor.normal, 0.12f * size)), 0.35f * size, 0.35f * size);
          }
          block(out.support, add(anchor.at, scaled(anchor.normal, 1.4f * size)), {u, v, anchor.normal},
                {0.6f * size, 0.6f * size, 0.1f * size});
          continue;
        }
        // A cone standing on the surface by its tip; a fixed one's plate on
        // its base.
        turned(out.support, anchor.at, out1, 0.0f, 0.45f * size);
        if (fixed) {
          block(out.support, add(anchor.at, scaled(anchor.normal, 1.1f * size)), {u, v, anchor.normal},
                {0.6f * size, 0.6f * size, 0.1f * size});
        }
      }
    } else if (glyph.kind == StudyGlyph::Kind::Load) {
      for (const StudyGlyph::Arrow& arrow : glyph.arrows) {
        const float headSize = std::min(0.3f * arrow.length, 1.5f * size);
        const float shaft = 0.13f * headSize;
        const auto headAt = [&out, headSize](const Point3& tip, const Point3& direction) {
          turned(out.load, sub(tip, scaled(direction, headSize)), tip, 0.4f * headSize, 0.0f);
        };
        if (glyph.type == QStringLiteral("rotation")) {
          // The axis and three quarters of a ring about it, as the lines.
          const Point3 half = scaled(arrow.direction, 0.6f * arrow.length);
          turned(out.load, sub(arrow.at, half), add(arrow.at, half), shaft, shaft);
          const auto [u, v] = across(arrow.direction);
          const float radius = 0.4f * arrow.length;
          constexpr int kSteps = 18;
          constexpr float kStep = 0.75f * kTurn / static_cast<float>(kSteps);
          const auto around = [&arrow, radius, first = u, second = v](float angle) {
            return add(arrow.at, scaled(add(scaled(first, std::cos(angle)), scaled(second, std::sin(angle))), radius));
          };
          for (int k = 0; k < kSteps; ++k) {
            turned(out.load, around(kStep * static_cast<float>(k)), around(kStep * static_cast<float>(k + 1)), shaft, shaft);
          }
          const float end = kStep * static_cast<float>(kSteps);
          const Point3 way = add(scaled(u, -std::sin(end)), scaled(v, std::cos(end)));
          headAt(add(around(end), scaled(way, headSize)), way);
          continue;
        }
        const Point3 tail = sub(arrow.at, scaled(arrow.direction, arrow.length));
        turned(out.load, tail, sub(arrow.at, scaled(arrow.direction, headSize)), shaft, shaft);
        headAt(arrow.at, arrow.direction);
        if (arrow.twin) {
          headAt(sub(arrow.at, scaled(arrow.direction, 0.7f * headSize)), arrow.direction);
        }
      }
      if (glyph.type == QStringLiteral("point_mass")) {
        // Two cones base to base at its center.
        for (std::size_t i = 0; i + 2 < glyph.points.size(); i += 3) {
          const Point3 at{glyph.points[i], glyph.points[i + 1], glyph.points[i + 2]};
          turned(out.load, sub(at, {0.0f, 0.0f, size}), at, 0.0f, size);
          turned(out.load, at, add(at, {0.0f, 0.0f, size}), size, 0.0f);
        }
      }
    }
  }
  return out;
}

} // namespace mitcad::simulate
