// SPDX-License-Identifier: MIT
#include "mitcad/io/mesh_hold.hpp"

#include <algorithm>
#include <cmath>
#include <cstdint>
#include <initializer_list>
#include <unordered_map>
#include <utility>

#include <BRepAdaptor_Surface.hxx>
#include <GeomAbs_SurfaceType.hxx>
#include <Standard_Failure.hxx>
#include <gp_Vec.hxx>

namespace mitcad::io {

namespace {

// Rounds of splitting: each halves the edges it splits, which quarters
// their deviation.
constexpr int kRounds = 24;

std::uint64_t key_of(int a, int b) {
  const auto [low, high] = std::minmax(a, b);
  return (static_cast<std::uint64_t>(static_cast<std::uint32_t>(low)) << 32U) | static_cast<std::uint32_t>(high);
}

double distance_to_segment(const gp_Pnt& p, const gp_Pnt& a, const gp_Pnt& b) {
  const gp_Vec along(a, b);
  const double length2 = along.SquareMagnitude();
  if (length2 <= 0.0) {
    return p.Distance(a);
  }
  const double t = std::clamp(gp_Vec(a, p).Dot(along) / length2, 0.0, 1.0);
  return p.Distance(a.Translated(along * t));
}

double distance_to_triangle(const gp_Pnt& p, const gp_Pnt& a, const gp_Pnt& b, const gp_Pnt& c) {
  const gp_Vec ab(a, b);
  const gp_Vec ac(a, c);
  const gp_Vec ap(a, p);
  const gp_Vec normal = ab.Crossed(ac);
  const double square = normal.SquareMagnitude();
  if (square > 1e-24) {
    const double along_b = ap.Crossed(ac).Dot(normal) / square;
    const double along_c = ab.Crossed(ap).Dot(normal) / square;
    if (along_b >= 0.0 && along_c >= 0.0 && along_b + along_c <= 1.0) {
      return std::abs(ap.Dot(normal)) / std::sqrt(square);
    }
  }
  return std::min({distance_to_segment(p, a, b), distance_to_segment(p, b, c), distance_to_segment(p, c, a)});
}

gp_Pnt2d between(const gp_Pnt2d& a, const gp_Pnt2d& b, double t) {
  return gp_Pnt2d(a.XY() * (1.0 - t) + b.XY() * t);
}

class Holder {
public:
  Holder(const TopoDS_Face& face, const FaceTriangles& mesh) : m_surface(face, false), m_mesh(mesh) {}

  bool flat() const { return m_surface.GetType() == GeomAbs_Plane; }

  gp_Pnt at(const gp_Pnt2d& uv) const { return m_surface.Value(uv.X(), uv.Y()); }

  double edge_off(int a, int b) const {
    double most = 0.0;
    for (const double t : {0.25, 0.5, 0.75}) {
      most = std::max(most, distance_to_segment(at(between(uv(a), uv(b), t)), point(a), point(b)));
    }
    return most;
  }

  double centroid_off(const std::array<int, 3>& t) const {
    const gp_Vec normal = gp_Vec(point(t[0]), point(t[1])).Crossed(gp_Vec(point(t[0]), point(t[2])));
    const double length = normal.Magnitude();
    if (length <= 1e-12) {
      return 0.0; // a sliver: its edges tell
    }
    return std::abs(gp_Vec(point(t[0]), at(middle(t))).Dot(normal)) / length;
  }

  // The parameters at a triangle's centroid.
  gp_Pnt2d middle(const std::array<int, 3>& t) const {
    return gp_Pnt2d((uv(t[0]).XY() + uv(t[1]).XY() + uv(t[2]).XY()) / 3.0);
  }

  const gp_Pnt& point(int i) const { return m_mesh.points[static_cast<std::size_t>(i)]; }
  const gp_Pnt2d& uv(int i) const { return m_mesh.parameters[static_cast<std::size_t>(i)]; }

private:
  BRepAdaptor_Surface m_surface;
  const FaceTriangles& m_mesh;
};

// The edges with the number of their triangles: one on the boundary.
std::unordered_map<std::uint64_t, int> edges_of(const std::vector<std::array<int, 3>>& triangles) {
  std::unordered_map<std::uint64_t, int> edges;
  edges.reserve(triangles.size() * 2);
  for (const std::array<int, 3>& t : triangles) {
    for (std::size_t k = 0; k < 3; ++k) {
      ++edges[key_of(t[k], t[(k + 1) % 3])];
    }
  }
  return edges;
}

// A triangle with new points on some of its edges (-1: none), the edge k
// from its corner k: cut into two, three or four, turned as it was.
void cut(const std::array<int, 3>& t, const std::array<int, 3>& middle, const Holder& on,
         std::vector<std::array<int, 3>>& out) {
  const auto count = std::count_if(middle.begin(), middle.end(), [](int m) { return m >= 0; });
  if (count == 0) {
    out.push_back(t);
    return;
  }
  if (count == 3) {
    out.push_back({t[0], middle[0], middle[2]});
    out.push_back({t[1], middle[1], middle[0]});
    out.push_back({t[2], middle[2], middle[1]});
    out.push_back({middle[0], middle[1], middle[2]});
    return;
  }
  for (std::size_t k = 0; k < 3; ++k) {
    const int a = t[k];
    const int b = t[(k + 1) % 3];
    const int c = t[(k + 2) % 3];
    const int ab = middle[k];
    const int bc = middle[(k + 1) % 3];
    const int ca = middle[(k + 2) % 3];
    if (count == 1 && ab >= 0) {
      out.push_back({a, ab, c});
      out.push_back({ab, b, c});
      return;
    }
    if (count == 2 && ca < 0) {
      out.push_back({ab, b, bc});
      // The four corners left are cut along their shorter diagonal.
      if (on.point(a).SquareDistance(on.point(bc)) < on.point(ab).SquareDistance(on.point(c))) {
        out.push_back({a, ab, bc});
        out.push_back({a, bc, c});
      } else {
        out.push_back({a, ab, c});
        out.push_back({ab, bc, c});
      }
      return;
    }
  }
}

} // namespace

double triangles_deviation(const TopoDS_Face& face, const FaceTriangles& mesh) {
  const Holder holder(face, mesh);
  double most = 0.0;
  if (holder.flat()) {
    return most;
  }
  for (const auto& [key, count] : edges_of(mesh.triangles)) {
    if (count == 2) {
      most = std::max(most, holder.edge_off(static_cast<int>(key >> 32U), static_cast<int>(key & 0xffffffffU)));
    }
  }
  for (const std::array<int, 3>& t : mesh.triangles) {
    most = std::max(most, holder.centroid_off(t));
  }
  return most;
}

bool surface_left(const TopoDS_Face& face, const FaceTriangles& mesh, double limit) {
  if (mesh.parameters.size() != mesh.points.size()) {
    return false;
  }
  const Holder holder(face, mesh);
  if (holder.flat()) {
    return false;
  }
  // The triangles at each point, listed once a place needs them.
  std::vector<std::vector<std::size_t>> at_point;
  const auto uncovered = [&](const gp_Pnt& p, std::initializer_list<int> corners) {
    if (at_point.empty()) {
      at_point.resize(mesh.points.size());
      for (std::size_t i = 0; i < mesh.triangles.size(); ++i) {
        for (const int corner : mesh.triangles[i]) {
          at_point[static_cast<std::size_t>(corner)].push_back(i);
        }
      }
    }
    for (const int corner : corners) {
      for (const std::size_t i : at_point[static_cast<std::size_t>(corner)]) {
        const std::array<int, 3>& t = mesh.triangles[i];
        if (distance_to_triangle(p, holder.point(t[0]), holder.point(t[1]), holder.point(t[2])) <= limit) {
          return false;
        }
      }
    }
    return true;
  };
  for (const auto& [key, count] : edges_of(mesh.triangles)) {
    if (count != 2) {
      continue;
    }
    const int a = static_cast<int>(key >> 32U);
    const int b = static_cast<int>(key & 0xffffffffU);
    for (const double t : {0.25, 0.5, 0.75}) {
      const gp_Pnt p = holder.at(between(holder.uv(a), holder.uv(b), t));
      if (distance_to_segment(p, holder.point(a), holder.point(b)) > limit && uncovered(p, {a, b})) {
        return true;
      }
    }
  }
  for (const std::array<int, 3>& t : mesh.triangles) {
    if (holder.centroid_off(t) > limit && uncovered(holder.at(holder.middle(t)), {t[0], t[1], t[2]})) {
      return true;
    }
  }
  return false;
}

std::size_t hold_deviation(const TopoDS_Face& face, FaceTriangles& mesh, double deviation, std::size_t most) {
  const std::size_t before = mesh.points.size();
  if (!(deviation > 0.0) || mesh.parameters.size() != before) {
    return 0;
  }
  try {
    const Holder holder(face, mesh);
    if (holder.flat() || triangles_deviation(face, mesh) <= 2.0 * deviation) {
      return 0;
    }
    // What was found to hold stays so: an edge keeps its two ends.
    std::unordered_map<std::uint64_t, bool> holds;
    std::vector<bool> checked(mesh.triangles.size(), false);
    for (int round = 0; round < kRounds && mesh.triangles.size() < most; ++round) {
      const std::unordered_map<std::uint64_t, int> edges = edges_of(mesh.triangles);
      std::unordered_map<std::uint64_t, int> middles; // the edges to split
      for (const auto& [key, count] : edges) {
        if (count != 2 || holds.count(key) != 0) {
          continue;
        }
        const int a = static_cast<int>(key >> 32U);
        const int b = static_cast<int>(key & 0xffffffffU);
        // However near its ends are: from one side of a closed face's seam to
        // the other, an edge with no length has the whole face round it.
        if (holder.edge_off(a, b) > deviation) {
          middles.emplace(key, -1);
        } else {
          holds.emplace(key, true);
        }
      }
      // A triangle off in its middle only: its longest edge inside.
      std::vector<std::size_t> centers;
      for (std::size_t i = 0; i < mesh.triangles.size(); ++i) {
        const std::array<int, 3>& t = mesh.triangles[i];
        if (checked[i]) {
          continue;
        }
        std::uint64_t longest = 0;
        double length = 0.0;
        bool split = false;
        for (std::size_t k = 0; k < 3; ++k) {
          const std::uint64_t key = key_of(t[k], t[(k + 1) % 3]);
          split = split || middles.count(key) != 0;
          const double own = holder.point(t[k]).Distance(holder.point(t[(k + 1) % 3]));
          if (edges.at(key) == 2 && own > length) {
            length = own;
            longest = key;
          }
        }
        if (split) {
          continue;
        }
        if (holder.centroid_off(t) <= deviation) {
          checked[i] = true;
        } else if (length > deviation) {
          middles.emplace(longest, -1);
        } else {
          centers.push_back(i);
        }
      }
      if (middles.empty() && centers.empty()) {
        break;
      }
      const auto add = [&mesh, &holder](const gp_Pnt2d& uv) {
        const gp_Pnt p = holder.at(uv);
        mesh.points.push_back(p);
        mesh.parameters.push_back(uv);
        return static_cast<int>(mesh.points.size() - 1);
      };
      // In the triangles' order, not the map's, so that a mesh comes out
      // the same each time.
      std::vector<std::array<int, 3>> next;
      std::vector<bool> next_checked;
      next.reserve(mesh.triangles.size() + 2 * middles.size());
      std::size_t center = 0;
      for (std::size_t i = 0; i < mesh.triangles.size(); ++i) {
        const std::array<int, 3> t = mesh.triangles[i];
        if (center < centers.size() && centers[center] == i) {
          ++center;
          const int c = add(gp_Pnt2d((holder.uv(t[0]).XY() + holder.uv(t[1]).XY() + holder.uv(t[2]).XY()) / 3.0));
          next.push_back({t[0], t[1], c});
          next.push_back({t[1], t[2], c});
          next.push_back({t[2], t[0], c});
        } else {
          std::array<int, 3> middle{-1, -1, -1};
          for (std::size_t k = 0; k < 3; ++k) {
            const int a = t[k];
            const int b = t[(k + 1) % 3];
            const auto found = middles.find(key_of(a, b));
            if (found == middles.end()) {
              continue;
            }
            if (found->second < 0) {
              found->second = add(between(holder.uv(a), holder.uv(b), 0.5));
            }
            middle[k] = found->second;
          }
          cut(t, middle, holder, next);
        }
        const bool same = next.back() == t;
        next_checked.resize(next.size(), false);
        if (same) {
          next_checked.back() = checked[i];
        }
      }
      mesh.triangles = std::move(next);
      checked = std::move(next_checked);
    }
  } catch (const Standard_Failure&) {
    // A surface that cannot be evaluated: as far as it came.
  }
  return mesh.points.size() - before;
}

} // namespace mitcad::io
