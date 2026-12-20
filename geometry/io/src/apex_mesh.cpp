// SPDX-License-Identifier: MIT
#include "mitcad/io/apex_mesh.hpp"

#include <utility>
#include <vector>

#include <BRepLib_ToolTriangulatedShape.hxx>
#include <BRepTools.hxx>
#include <BRep_Tool.hxx>
#include <Poly_Triangle.hxx>
#include <Precision.hxx>
#include <Standard_Failure.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Edge.hxx>
#include <gp_Pnt.hxx>
#include <gp_Vec.hxx>

namespace mitcad::io {

namespace {

// How far apart the normals beside a pole may be (radians) for it to be a
// pole with one normal (a sphere's), not an apex.
constexpr double kSameNormal = 1e-3;

// The nodes of a triangulation at an apex, with the parameter that goes
// round it (ApexNormals::around), and how many triangles with a corner off
// the apex each is a corner of.
struct ApexNodes {
  std::vector<int> around; // by node, 1-based; 0 off an apex
  std::vector<int> uses;
  bool any = false;
};

ApexNodes apex_nodes(const ApexNormals& apex, const occ::handle<Poly_Triangulation>& mesh) {
  ApexNodes found;
  const int nodes = mesh->NbNodes();
  found.around.assign(static_cast<std::size_t>(nodes) + 1, 0);
  found.uses.assign(static_cast<std::size_t>(nodes) + 1, 0);
  for (int n = 1; n <= nodes; ++n) {
    const int around = apex.around(mesh->UVNode(n));
    found.around[static_cast<std::size_t>(n)] = around;
    found.any = found.any || around != 0;
  }
  if (!found.any) {
    return found;
  }
  for (int t = 1; t <= mesh->NbTriangles(); ++t) {
    int corners[3] = {0, 0, 0};
    mesh->Triangle(t).Get(corners[0], corners[1], corners[2]);
    int at_apex = 0;
    for (const int corner : corners) {
      at_apex += found.around[static_cast<std::size_t>(corner)] != 0 ? 1 : 0;
    }
    if (at_apex == 3) {
      continue; // no area, nothing to shade
    }
    for (const int corner : corners) {
      if (found.around[static_cast<std::size_t>(corner)] != 0) {
        ++found.uses[static_cast<std::size_t>(corner)];
      }
    }
  }
  return found;
}

bool usable(const occ::handle<Poly_Triangulation>& mesh) {
  return !mesh.IsNull() && mesh->HasUVNodes() && mesh->HasGeometry() && !mesh->HasDeferredData();
}

} // namespace

ApexNormals::ApexNormals(const TopoDS_Face& face) {
  if (face.IsNull()) {
    return;
  }
  bool degenerated = false;
  for (TopExp_Explorer it(face, TopAbs_EDGE); it.More() && !degenerated; it.Next()) {
    degenerated = BRep_Tool::Degenerated(TopoDS::Edge(it.Current()));
  }
  if (!degenerated) {
    return;
  }
  try {
    // As OCCT's nodal normals: the surface without the face's location,
    // where the triangulation's nodes are.
    const TopoDS_Face bare = TopoDS::Face(face.Located(TopLoc_Location()));
    TopLoc_Location location;
    const occ::handle<Geom_Surface> surface = BRep_Tool::Surface(bare, location);
    if (surface.IsNull()) {
      return;
    }
    BRepTools::UVBounds(face, m_u0, m_u1, m_v0, m_v1);
    if (!(m_u1 > m_u0) || !(m_v1 > m_v0) || Precision::IsInfinite(m_u1 - m_u0) ||
        Precision::IsInfinite(m_v1 - m_v0)) {
      return;
    }
    m_surface = surface;
    m_to_mesh = location.Transformation();
  } catch (const Standard_Failure&) {
    m_surface.Nullify();
  }
}

int ApexNormals::around(const gp_Pnt2d& uv) const {
  if (m_surface.IsNull()) {
    return 0;
  }
  try {
    gp_Pnt point;
    gp_Vec du;
    gp_Vec dv;
    m_surface->D1(uv.X(), uv.Y(), point, du, dv);
    // A derivative under a micrometre a unit of its parameter: the point
    // is on the axis within any tolerance an apex's vertex has.
    const double tolerance = 1e-12;
    const bool u_shrinks = du.SquareMagnitude() < tolerance;
    const bool v_shrinks = dv.SquareMagnitude() < tolerance;
    if (u_shrinks == v_shrinks) {
      return 0;
    }
    const int around = u_shrinks ? 1 : 2;
    // The normals beside the point at three places round it: one normal
    // is a pole's (a sphere's), several an apex's.
    const double low = around == 1 ? m_u0 : m_v0;
    const double high = around == 1 ? m_u1 : m_v1;
    std::optional<gp_Dir> first;
    for (int k = 0; k < 3; ++k) {
      const double place = low + (high - low) * k / 3.0;
      const std::optional<gp_Dir> normal =
          around == 1 ? beside(around, place, uv.Y()) : beside(around, uv.X(), place);
      if (!normal) {
        return 0;
      }
      if (!first) {
        first = normal;
      } else if (first->Angle(*normal) > kSameNormal) {
        return around;
      }
    }
    return 0;
  } catch (const Standard_Failure&) {
    return 0;
  }
}

std::optional<gp_Dir> ApexNormals::at(const gp_Pnt2d& uv) const {
  const int turn = around(uv);
  if (turn == 0) {
    return std::nullopt;
  }
  try {
    return beside(turn, uv.X(), uv.Y());
  } catch (const Standard_Failure&) {
    return std::nullopt;
  }
}

// The surface's normal a small step from (u, v) along the parameter that
// does not go round the apex, into the face.
std::optional<gp_Dir> ApexNormals::beside(int around, double u, double v) const {
  const bool along_v = around == 1;
  const double at = along_v ? v : u;
  const double low = along_v ? m_v0 : m_u0;
  const double high = along_v ? m_v1 : m_u1;
  const double range = high - low;
  const double sign = high - at >= at - low ? 1.0 : -1.0;
  for (double step = 1e-6 * range; step < 0.5 * range; step *= 10.0) {
    gp_Pnt point;
    gp_Vec du;
    gp_Vec dv;
    m_surface->D1(along_v ? u : u + sign * step, along_v ? v + sign * step : v, point, du, dv);
    gp_Vec normal = du.Crossed(dv);
    const double scale = du.Magnitude() * dv.Magnitude();
    if (scale > 0.0 && normal.Magnitude() > 1e-9 * scale) {
      normal.Transform(m_to_mesh);
      return gp_Dir(normal);
    }
  }
  return std::nullopt;
}

std::size_t split_apex_nodes(const TopoDS_Face& face, const occ::handle<Poly_Triangulation>& mesh) {
  if (!usable(mesh)) {
    return 0;
  }
  const ApexNormals apex(face);
  if (!apex.possible()) {
    return 0;
  }
  const ApexNodes found = apex_nodes(apex, mesh);
  if (!found.any) {
    return 0;
  }
  // Each corner at an apex node shared by triangles gets a node of its own
  // at the triangle's place round the apex: the mean of its other corners'
  // parameter that goes round it (a triangle never spans the seam of a
  // closed face, so they are near each other).
  struct Added {
    int triangle;
    int corner;
    int source;
    gp_Pnt2d uv;
  };
  std::vector<Added> added;
  for (int t = 1; t <= mesh->NbTriangles(); ++t) {
    int corners[3] = {0, 0, 0};
    mesh->Triangle(t).Get(corners[0], corners[1], corners[2]);
    for (int i = 0; i < 3; ++i) {
      const auto node = static_cast<std::size_t>(corners[i]);
      const int turn = found.around[node];
      if (turn == 0 || found.uses[node] < 2) {
        continue;
      }
      double place = 0.0;
      int others = 0;
      for (const int other : corners) {
        if (found.around[static_cast<std::size_t>(other)] == 0) {
          const gp_Pnt2d uv = mesh->UVNode(other);
          place += turn == 1 ? uv.X() : uv.Y();
          ++others;
        }
      }
      if (others == 0) {
        continue;
      }
      gp_Pnt2d uv = mesh->UVNode(corners[i]);
      if (turn == 1) {
        uv.SetX(place / others);
      } else {
        uv.SetY(place / others);
      }
      added.push_back(Added{t, i, corners[i], uv});
    }
  }
  if (added.empty()) {
    return 0;
  }
  const int nodes = mesh->NbNodes();
  const bool normals = mesh->HasNormals();
  mesh->ResizeNodes(nodes + static_cast<int>(added.size()), true);
  int next = nodes;
  for (const Added& one : added) {
    ++next;
    mesh->SetNode(next, mesh->Node(one.source));
    mesh->SetUVNode(next, one.uv);
    if (normals) {
      const std::optional<gp_Dir> normal = apex.at(one.uv);
      mesh->SetNormal(next, normal ? *normal : mesh->Normal(one.source));
    }
    int corners[3] = {0, 0, 0};
    mesh->Triangle(one.triangle).Get(corners[0], corners[1], corners[2]);
    corners[one.corner] = next;
    mesh->SetTriangle(one.triangle, Poly_Triangle(corners[0], corners[1], corners[2]));
  }
  return added.size();
}

std::size_t split_apex_nodes(const TopoDS_Shape& shape) {
  std::size_t added = 0;
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    added += split_apex_nodes(face, BRep_Tool::Triangulation(face, location));
  }
  return added;
}

void set_apex_normals(const TopoDS_Face& face, const occ::handle<Poly_Triangulation>& mesh) {
  if (!usable(mesh)) {
    return;
  }
  const ApexNormals apex(face);
  if (!apex.possible()) {
    return;
  }
  const ApexNodes found = apex_nodes(apex, mesh);
  if (!found.any) {
    return;
  }
  // A node at the apex shared by more triangles (a triangulation not split)
  // keeps OCCT's normal: no one place round the apex is its triangles'.
  std::vector<std::pair<int, gp_Dir>> normals;
  for (int n = 1; n <= mesh->NbNodes(); ++n) {
    const auto node = static_cast<std::size_t>(n);
    if (found.around[node] == 0 || found.uses[node] > 2) {
      continue;
    }
    if (const std::optional<gp_Dir> normal = apex.at(mesh->UVNode(n))) {
      normals.emplace_back(n, *normal);
    }
  }
  if (normals.empty()) {
    return;
  }
  if (!mesh->HasNormals()) {
    BRepLib_ToolTriangulatedShape::ComputeNormals(face, mesh);
  }
  if (!mesh->HasNormals()) {
    return;
  }
  for (const auto& [node, normal] : normals) {
    if (mesh->Normal(node).Angle(normal) > Precision::Angular()) {
      mesh->SetNormal(node, normal);
    }
  }
}

void set_apex_normals(const TopoDS_Shape& shape) {
  for (TopExp_Explorer it(shape, TopAbs_FACE); it.More(); it.Next()) {
    const TopoDS_Face& face = TopoDS::Face(it.Current());
    TopLoc_Location location;
    set_apex_normals(face, BRep_Tool::Triangulation(face, location));
  }
}

} // namespace mitcad::io
