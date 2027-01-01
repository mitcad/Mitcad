// SPDX-License-Identifier: MIT
#pragma once

// The `rings` projection of a texture (mitcad#8222, reference/app-and-agents.md
// "Textures"): the image laid around an axis, as the marks a lathe leaves.
// Its width (u) runs around the axis, its height (v) along a cylinder's side
// and outward from the middle on a flat end. The rule is the model's
// (core/model-base/src/appearance/rings.rs, whose documentation gives it in
// full), followed here exactly for the shaded view (TexturedBody), the
// render worker (CyclesRenderer) and the web export (WebGlb):
//
// 1. the axis runs along the body's grain direction (GrainDirection), else
//    its Z;
// 2. a round face turns about its own middle, the point its normals pass by;
// 3. another face that faces along the axis has its area's middle, or that
//    of a round face near it;
// 4. a face that is neither takes the image straight, across the axis;
// 5. v is the way along the face's outline (mm), u the angle times a radius
//    at which whole repeats go round;
// 6. a triangle is halved where a straight line between its corners would
//    miss the rings, each edge judged by its ends alone.
//
// Plain C++17, header only: the render worker is compiled without the
// application.

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <cstdint>
#include <optional>
#include <utility>
#include <vector>

#include "render/GrainProjection.hpp"
#include "render/Renderer.hpp"

namespace mitcad::render {

// A triangle's corners, counter-clockwise seen from outside.
using RingTriangle = std::array<std::array<double, 3>, 3>;

// A point's place in the image: its coordinates (mm) and the directions in
// which they grow.
struct RingPoint {
  std::array<double, 2> at{0.0, 0.0};
  std::array<double, 3> u{1.0, 0.0, 0.0};
  std::array<double, 3> v{0.0, 1.0, 0.0};
};

// A piece of a triangle: each corner's weights of the triangle's three
// corners, and its place in the image.
struct RingPiece {
  std::array<std::array<double, 3>, 3> weights{};
  std::array<RingPoint, 3> points{};
};

namespace ring_detail {

using grain_detail::add;
using grain_detail::cross;
using grain_detail::dot;
using grain_detail::length;
using grain_detail::scaled;
using grain_detail::sub;
using grain_detail::V3;
using V2 = std::array<double, 2>;

// The model's constants of the same names (rings.rs).
constexpr double kRound = 0.15;
constexpr double kTurned = 0.01;
constexpr double kFacing = 0.7;
constexpr double kNear = 0.1;
constexpr int kHalvings = 14;
constexpr double kHalfTurn = 3.14159265358979323846;

// A triangle's area, unit normal and middle.
struct Facet {
  double area = 0.0;
  V3 normal{0.0, 0.0, 0.0};
  V3 middle{0.0, 0.0, 0.0};
};

inline std::vector<Facet> facetsOf(const std::vector<RingTriangle>& face) {
  std::vector<Facet> facets;
  facets.reserve(face.size());
  for (const RingTriangle& t : face) {
    const V3 n = cross(sub(t[1], t[0]), sub(t[2], t[0]));
    const double size = length(n);
    if (size > 0.0) {
      facets.push_back({0.5 * size, scaled(n, 1.0 / size), scaled(add(add(t[0], t[1]), t[2]), 1.0 / 3.0)});
    }
  }
  return facets;
}

// A round face's middle seen along the axis (rule 2.).
inline std::optional<V2> roundMiddle(const std::vector<Facet>& facets, const V3& x, const V3& y) {
  double xx = 0.0;
  double xy = 0.0;
  double yy = 0.0;
  double bx = 0.0;
  double by = 0.0;
  double area = 0.0;
  for (const Facet& f : facets) {
    const V2 m{dot(f.normal, x), dot(f.normal, y)};
    const double d = m[0] * dot(f.middle, x) + m[1] * dot(f.middle, y);
    xx += f.area * m[0] * m[0];
    xy += f.area * m[0] * m[1];
    yy += f.area * m[1] * m[1];
    bx += f.area * m[0] * d;
    by += f.area * m[1] * d;
    area += f.area;
  }
  const double sum = xx + yy;
  const double apart = std::sqrt((xx - yy) * (xx - yy) + 4.0 * xy * xy);
  if (sum <= 1e-4 * area || sum - apart < kTurned * (sum + apart)) {
    return std::nullopt;
  }
  const double determinant = xx * yy - xy * xy;
  const V2 middle{(yy * bx - xy * by) / determinant, (xx * by - xy * bx) / determinant};
  double off = 0.0;
  double reach = 0.0;
  for (const Facet& f : facets) {
    const V2 m{dot(f.normal, x), dot(f.normal, y)};
    const V2 to{dot(f.middle, x) - middle[0], dot(f.middle, y) - middle[1]};
    const double passes = m[0] * to[1] - m[1] * to[0];
    off += f.area * passes * passes;
    reach += f.area * (m[0] * m[0] + m[1] * m[1]) * (to[0] * to[0] + to[1] * to[1]);
  }
  if (off <= kRound * kRound * reach) {
    return middle;
  }
  return std::nullopt;
}

// The angle in (-pi, pi].
inline double wrapped(double angle) {
  double turned = std::fmod(angle, 2.0 * kHalfTurn);
  if (turned < 0.0) {
    turned += 2.0 * kHalfTurn;
  }
  return turned > kHalfTurn ? turned - 2.0 * kHalfTurn : turned;
}

} // namespace ring_detail

// Where a face's image lies.
class RingFace {
public:
  // A point's coordinates (mm) in an image `width` mm wide.
  std::array<double, 2> point(const std::array<double, 3>& p, double width) const { return place(p, width, 0.0).at; }

  // The triangle in pieces small enough that the image, `size` mm large, may
  // be read in a straight line between their corners (rule 6.).
  std::vector<RingPiece> split(const RingTriangle& triangle, const std::array<double, 2>& size) const {
    using namespace ring_detail;
    struct Part {
      std::array<V3, 3> w;
      int depth;
    };
    const double tolerance = m_around ? std::max(0.005 * std::min(size[0], size[1]), 0.0005 * m_reach) : 0.0;
    const auto point = [&triangle](const V3& w) {
      return add(add(scaled(triangle[0], w[0]), scaled(triangle[1], w[1])), scaled(triangle[2], w[2]));
    };
    const auto between = [](const V3& a, const V3& b) { return scaled(add(a, b), 0.5); };
    std::vector<RingPiece> pieces;
    std::vector<Part> left;
    left.push_back({{V3{1.0, 0.0, 0.0}, V3{0.0, 1.0, 0.0}, V3{0.0, 0.0, 1.0}}, 0});
    while (!left.empty()) {
      const Part part = left.back();
      left.pop_back();
      const RingTriangle corners{point(part.w[0]), point(part.w[1]), point(part.w[2])};
      std::array<bool, 3> bent{};
      int count = 0;
      for (std::size_t n = 0; n < 3; ++n) {
        bent[n] = part.depth < kHalvings && bends(corners[n], corners[(n + 1) % 3], tolerance);
        count += bent[n] ? 1 : 0;
      }
      if (count == 0) {
        pieces.push_back(piece(part.w, corners, size[0]));
        continue;
      }
      // The edge from which the pieces are named: the only one halved, or
      // the only one not.
      std::size_t first = 0;
      for (std::size_t n = 0; n < 3; ++n) {
        if ((count == 1 && bent[n]) || (count == 2 && !bent[n])) {
          first = n;
        }
      }
      const V3& i = part.w[first];
      const V3& j = part.w[(first + 1) % 3];
      const V3& k = part.w[(first + 2) % 3];
      const int next = part.depth + 1;
      const V3 ij = between(i, j);
      const V3 jk = between(j, k);
      const V3 ki = between(k, i);
      if (count == 1) {
        left.push_back({{i, ij, k}, next});
        left.push_back({{ij, j, k}, next});
      } else if (count == 2) {
        left.push_back({{jk, k, ki}, next});
        left.push_back({{i, j, jk}, next});
        left.push_back({{i, jk, ki}, next});
      } else {
        left.push_back({{i, ij, ki}, next});
        left.push_back({{ij, j, jk}, next});
        left.push_back({{ki, jk, k}, next});
        left.push_back({{ij, jk, ki}, next});
      }
    }
    return pieces;
  }

private:
  friend std::vector<RingFace> ringFaces(const std::vector<std::vector<RingTriangle>>& faces,
                                         const GrainDirection& along);

  // The point about the middle: (outward x, outward y, height).
  ring_detail::V3 about(const ring_detail::V3& p) const {
    using namespace ring_detail;
    return {dot(p, m_x) - m_middle[0], dot(p, m_y) - m_middle[1], dot(p, m_axis)};
  }

  // A point's place in an image `width` mm wide, its angle taken within half
  // a turn of `from`.
  RingPoint place(const ring_detail::V3& p, double width, double from) const {
    using namespace ring_detail;
    if (!m_around) {
      return {{dot(p, m_u), dot(p, m_v)}, m_u, m_v};
    }
    const V3 to = about(p);
    const double r = std::hypot(to[0], to[1]);
    const double angle = r > 1e-9 ? from + wrapped(std::atan2(to[1], to[0]) - from) : from;
    const double c = std::cos(angle);
    const double s = std::sin(angle);
    // The radius u is measured at: the largest, changed to whole repeats.
    const double turn = 2.0 * kHalfTurn;
    const double measured = std::max(1.0, std::round(turn * m_reach / width)) * width / turn;
    RingPoint result;
    result.at = {m_way * angle * measured, m_profile[0] * r + m_profile[1] * to[2]};
    result.u = scaled(add(scaled(m_x, -s), scaled(m_y, c)), m_way);
    result.v = add(scaled(add(scaled(m_x, c), scaled(m_y, s)), m_profile[0]), scaled(m_axis, m_profile[1]));
    return result;
  }

  // Whether the edge's middle lies further than `tolerance` (mm) from where
  // a straight line between its ends puts it.
  bool bends(const ring_detail::V3& p, const ring_detail::V3& q, double tolerance) const {
    using namespace ring_detail;
    if (!m_around) {
      return false;
    }
    const V3 a = about(p);
    const V3 b = about(q);
    const V3 m = scaled(add(a, b), 0.5);
    const auto radius = [](const V3& c) { return std::hypot(c[0], c[1]); };
    const auto angle = [](const V3& c) { return std::atan2(c[1], c[0]); };
    if (std::abs((radius(m) - 0.5 * (radius(a) + radius(b))) * m_profile[0]) > tolerance) {
      return true;
    }
    if (radius(a) <= 1e-9 || radius(b) <= 1e-9) {
      return false;
    }
    const double half = 0.5 * wrapped(angle(b) - angle(a));
    return std::abs(wrapped(angle(m) - angle(a) - half)) * radius(m) > tolerance;
  }

  RingPiece piece(const std::array<ring_detail::V3, 3>& weights, const RingTriangle& corners, double width) const {
    using namespace ring_detail;
    double from = 0.0;
    if (m_around) {
      const V3 middle = about(scaled(add(add(corners[0], corners[1]), corners[2]), 1.0 / 3.0));
      from = std::atan2(middle[1], middle[0]);
    }
    return {weights, {place(corners[0], width, from), place(corners[1], width, from), place(corners[2], width, from)}};
  }

  ring_detail::V3 m_axis{0.0, 0.0, 1.0};
  ring_detail::V3 m_x{1.0, 0.0, 0.0};
  ring_detail::V3 m_y{0.0, 1.0, 0.0};
  // Around m_middle (along m_x and m_y): m_profile is v's direction as
  // (outward, along the axis), m_way the sign of u, m_reach the largest
  // radius; else straight along m_u and m_v.
  bool m_around = false;
  ring_detail::V2 m_middle{0.0, 0.0};
  ring_detail::V2 m_profile{0.0, 1.0};
  double m_way = 1.0;
  double m_reach = 0.0;
  ring_detail::V3 m_u{1.0, 0.0, 0.0};
  ring_detail::V3 m_v{0.0, 1.0, 0.0};
};

// Where the image lies on each face of a body: `faces` all its faces'
// triangles, `along` its grain direction (rule 1.).
inline std::vector<RingFace> ringFaces(const std::vector<std::vector<RingTriangle>>& faces,
                                       const GrainDirection& along) {
  using namespace ring_detail;
  V3 axis{0.0, 0.0, 1.0};
  if (along && length(*along) > 1e-12) {
    axis = scaled(*along, 1.0 / length(*along));
  }
  // Two directions square to the axis, which depend on it alone.
  std::size_t least = 0;
  for (std::size_t k = 1; k < 3; ++k) {
    if (std::abs(axis[k]) < std::abs(axis[least]) - 1e-9) {
      least = k;
    }
  }
  V3 x{0.0, 0.0, 0.0};
  x[least] = 1.0;
  x = sub(x, scaled(axis, axis[least]));
  x = scaled(x, 1.0 / length(x));
  const V3 y = cross(axis, x);
  const auto seen = [&x, &y](const V3& p) { return V2{dot(p, x), dot(p, y)}; };
  const auto apart = [](const V2& a, const V2& b) { return std::hypot(a[0] - b[0], a[1] - b[1]); };

  std::vector<std::vector<Facet>> facets;
  std::vector<std::optional<V2>> round;
  facets.reserve(faces.size());
  round.reserve(faces.size());
  for (const std::vector<RingTriangle>& face : faces) {
    facets.push_back(facetsOf(face));
    round.push_back(roundMiddle(facets.back(), x, y));
  }

  std::vector<RingFace> result;
  result.reserve(faces.size());
  for (std::size_t i = 0; i < faces.size(); ++i) {
    RingFace lay;
    lay.m_axis = axis;
    lay.m_x = x;
    lay.m_y = y;
    const std::optional<V2>& own = round[i];
    const auto reachFrom = [&](const V2& middle) {
      double reach = 0.0;
      for (const RingTriangle& triangle : faces[i]) {
        for (const V3& p : triangle) {
          reach = std::max(reach, apart(seen(p), middle));
        }
      }
      return reach;
    };
    double area = 0.0;
    for (const Facet& f : facets[i]) {
      area += f.area;
    }
    V3 normal{0.0, 0.0, 0.0};
    V2 middle{0.0, 0.0};
    for (const Facet& f : facets[i]) {
      normal = add(normal, scaled(f.normal, f.area / area));
      const V2 p = seen(f.middle);
      middle = {middle[0] + p[0] * f.area / area, middle[1] + p[1] * f.area / area};
    }
    const double facing = dot(normal, axis);
    if (!own && std::abs(facing) < kFacing && length(normal) > 0.1) {
      const V3 u = cross(axis, normal);
      lay.m_u = scaled(u, 1.0 / length(u));
      lay.m_v = cross(scaled(normal, 1.0 / length(normal)), lay.m_u);
      result.push_back(lay);
      continue;
    }
    if (own) {
      middle = *own;
    } else {
      double nearest = kNear * reachFrom(middle);
      V2 found = middle;
      for (const std::optional<V2>& other : round) {
        if (other && apart(*other, middle) < nearest) {
          nearest = apart(*other, middle);
          found = *other;
        }
      }
      middle = found;
    }
    // The mean normal as (outward, along the axis).
    V2 mean{0.0, facing};
    for (const Facet& f : facets[i]) {
      const V2 p = seen(f.middle);
      const V2 to{p[0] - middle[0], p[1] - middle[1]};
      const double r = std::hypot(to[0], to[1]);
      if (r > 0.0) {
        mean[0] += f.area / area * (dot(f.normal, x) * to[0] + dot(f.normal, y) * to[1]) / r;
      }
    }
    if (!own && std::abs(facing) >= kFacing) {
      mean[0] = 0.0; // flat or nearly: v straight outward
    }
    const double size = std::hypot(mean[0], mean[1]);
    V2 profile{0.0, 1.0};
    if (size > 1e-3) {
      profile = {-mean[1] / size, mean[0] / size};
    }
    const std::size_t larger = std::abs(profile[1]) >= std::abs(profile[0]) ? 1 : 0;
    if (profile[larger] < 0.0) {
      profile = {-profile[0], -profile[1]};
    }
    lay.m_around = true;
    lay.m_middle = middle;
    lay.m_profile = profile;
    lay.m_way = profile[1] * mean[0] - profile[0] * mean[1] < 0.0 ? -1.0 : 1.0;
    lay.m_reach = reachFrom(middle);
    result.push_back(lay);
  }
  return result;
}

// Whether a material lays images around an axis on a body's faces, and how
// large: one repeat (mm) for each face of the mesh, zero for a face with
// another projection; empty when no face has one.
inline std::vector<std::array<float, 2>> ringSizes(const BodyData& body, const MeshData& mesh) {
  const auto sizeOf = [](const MaterialData& m) {
    return m.textureRings ? m.textureSize : std::array<float, 2>{0.0f, 0.0f};
  };
  std::vector<std::array<float, 2>> sizes(std::max<std::size_t>(mesh.faceTriangles.size(), 1), sizeOf(body.material));
  for (const FaceMaterial& group : body.faces) {
    for (const std::uint32_t face : group.faces) {
      if (face < mesh.faceTriangles.size()) {
        sizes[face] = sizeOf(group.material);
      }
    }
  }
  const bool any = std::any_of(sizes.begin(), sizes.end(), [](const std::array<float, 2>& s) { return s[0] > 0.0f; });
  return any ? sizes : std::vector<std::array<float, 2>>{};
}

// A mesh whose faces with a ring size (ringSizes) are split for it (rule
// 6.), each of their triangles with corners of its own, and every vertex's
// image coordinates and directions: around the axis on those faces, along
// the grain (grainMeshOf with `offset`) on the others.
struct RingMesh {
  MeshData mesh;
  GrainMesh frames;
};

inline RingMesh ringMeshOf(const MeshData& mesh, const std::vector<std::array<float, 2>>& sizes,
                           const std::array<double, 2>& offset, const GrainDirection& along) {
  using namespace ring_detail;
  RingMesh result;
  result.mesh = mesh;
  const std::size_t vertices = mesh.positions.size() / 3;
  const std::size_t triangles = mesh.indices.size() / 3;
  const bool normals = mesh.normals.size() == mesh.positions.size();
  const bool uvs = !mesh.uvs.empty() && mesh.uvs.size() == vertices * 2;
  std::vector<std::uint32_t> counts = mesh.faceTriangles;
  if (counts.empty()) {
    counts.push_back(static_cast<std::uint32_t>(triangles));
  }
  const auto valueAt = [](const std::vector<float>& values, std::size_t index) {
    return V3{values[index * 3], values[index * 3 + 1], values[index * 3 + 2]};
  };
  // The faces' triangles, one without its vertices as a point.
  std::vector<std::vector<RingTriangle>> faces(counts.size());
  std::size_t start = 0;
  for (std::size_t f = 0; f < counts.size(); ++f) {
    for (std::uint32_t n = 0; n < counts[f] && start < triangles; ++n, ++start) {
      RingTriangle corners{};
      const std::uint32_t* index = &mesh.indices[start * 3];
      if (index[0] < vertices && index[1] < vertices && index[2] < vertices) {
        corners = {valueAt(mesh.positions, index[0]), valueAt(mesh.positions, index[1]),
                   valueAt(mesh.positions, index[2])};
      }
      faces[f].push_back(corners);
    }
  }
  const std::vector<RingFace> rings = ringFaces(faces, along);

  // The rings' vertices follow the mesh's own.
  std::vector<RingPoint> points;
  const auto append3 = [](std::vector<float>& to, const V3& value) {
    for (const double part : value) {
      to.push_back(static_cast<float>(part));
    }
  };
  std::vector<std::uint32_t> indices;
  std::size_t triangle = 0;
  for (std::size_t f = 0; f < faces.size(); ++f) {
    const std::array<double, 2> size =
        f < sizes.size() ? std::array<double, 2>{sizes[f][0], sizes[f][1]} : std::array<double, 2>{0.0, 0.0};
    std::uint32_t made = 0;
    for (const RingTriangle& corners : faces[f]) {
      const std::uint32_t* index = &mesh.indices[triangle * 3];
      ++triangle;
      const bool whole = index[0] < vertices && index[1] < vertices && index[2] < vertices;
      if (size[0] <= 0.0 || size[1] <= 0.0 || !whole) {
        indices.insert(indices.end(), index, index + 3);
        ++made;
        continue;
      }
      for (const RingPiece& piece : rings[f].split(corners, size)) {
        for (std::size_t c = 0; c < 3; ++c) {
          const V3& w = piece.weights[c];
          const auto mixed = [&w](const V3& a, const V3& b, const V3& d) {
            return add(add(scaled(a, w[0]), scaled(b, w[1])), scaled(d, w[2]));
          };
          indices.push_back(static_cast<std::uint32_t>(vertices + points.size()));
          points.push_back(piece.points[c]);
          append3(result.mesh.positions, mixed(corners[0], corners[1], corners[2]));
          if (normals) {
            const V3 n = mixed(valueAt(mesh.normals, index[0]), valueAt(mesh.normals, index[1]),
                               valueAt(mesh.normals, index[2]));
            append3(result.mesh.normals, scaled(n, 1.0 / std::max(length(n), 1e-12)));
          }
          if (uvs) {
            for (std::size_t k = 0; k < 2; ++k) {
              result.mesh.uvs.push_back(static_cast<float>(w[0] * mesh.uvs[index[0] * 2 + k] +
                                                           w[1] * mesh.uvs[index[1] * 2 + k] +
                                                           w[2] * mesh.uvs[index[2] * 2 + k]));
            }
          }
        }
        ++made;
      }
    }
    if (f < result.mesh.faceTriangles.size()) {
      result.mesh.faceTriangles[f] = made;
    }
  }
  result.mesh.indices = std::move(indices);

  // The other faces' vertices along the grain, then the rings' own.
  result.frames = grainMeshOf(mesh, offset, along);
  for (const RingPoint& point : points) {
    for (const double part : point.at) {
      result.frames.coordinates.push_back(static_cast<float>(part));
    }
    append3(result.frames.u, point.u);
    append3(result.frames.v, point.v);
  }
  return result;
}

} // namespace mitcad::render
