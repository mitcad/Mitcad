// SPDX-License-Identifier: MIT
#pragma once

// A face's mesh at an apex of its surface (mitcad#5624): a singular point
// where the surface has no normal and the normal beside it turns with the
// direction one comes from, as at a cone's tip, the Cone primitive's with a
// top radius of 0 or the tip of any surface of revolution whose profile
// meets the axis at an angle (Revolve with a profile's end on the axis).
//
// OCCT's mesher discretises a degenerated edge by its two ends only, so
// such a point had two nodes, the ends of its degenerated edge, each a
// corner of the triangles of about half a turn; OCCT's presentations gave
// each of them the average of its triangles' normals (the surface has none
// there), which was interpolated over the whole fan. The shaded view
// showed creases from the tip and a kink where the two halves met, which
// the exports, without the view's normals, did not have.
//
// The view's meshes (mesh_in_place, mesh_all_in_place and the
// presentations' meshing) therefore give each triangle with a corner at an
// apex a node of its own there, at the triangle's own place round it (the
// mean of its other corners' parameter that turns round the apex): the
// triangles and their corners stay where they were, only the apex's nodes
// are more. The presentations then give each such node the surface's
// normal just beside the apex at its place, the generator's normal on a
// cone, so that every triangle shades as the surface does up to the tip
// (set_apex_normals). face_meshes does both on its own copy. A pole where
// the normal is the same from every side (a sphere's) is no apex: its
// nodes stay as they are. triangulate (the exports' meshing) leaves the
// nodes as OCCT makes them.

#include <cstddef>
#include <optional>

#include <Geom_Surface.hxx>
#include <Poly_Triangulation.hxx>
#include <TopoDS_Face.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt2d.hxx>
#include <gp_Trsf.hxx>

namespace mitcad::io {

// The apexes of one face's surface.
class ApexNormals {
public:
  explicit ApexNormals(const TopoDS_Face& face);

  // Whether the face can have an apex: it has a surface and a degenerated
  // edge.
  bool possible() const { return !m_surface.IsNull(); }

  // Which of the surface's parameters goes round an apex at `uv`: 1 where
  // the lines of constant v shrink to the point (the parameter u tells the
  // place round it), 2 where those of constant u do, 0 where `uv` is no
  // apex (a regular point, or a pole with the same normal all round).
  int around(const gp_Pnt2d& uv) const;

  // At an apex: the surface's normal just beside it at `uv`'s place round
  // it, as the surface's normal goes (not turned round for a reversed
  // face), in the frame of the face's triangulation (as OCCT's nodal
  // normals). None where `uv` is no apex.
  std::optional<gp_Dir> at(const gp_Pnt2d& uv) const;

private:
  std::optional<gp_Dir> beside(int around, double u, double v) const;

  occ::handle<Geom_Surface> m_surface;
  gp_Trsf m_to_mesh;
  double m_u0 = 0.0;
  double m_u1 = 0.0;
  double m_v0 = 0.0;
  double m_v1 = 0.0;
};

// Gives each triangle of a face's triangulation that has a corner at an
// apex shared with other triangles a node of its own there (appended; the
// triangles' count and corners' places stay as they were); returns the
// number of nodes added. A triangulation already split adds none.
std::size_t split_apex_nodes(const TopoDS_Face& face, const occ::handle<Poly_Triangulation>& mesh);

// The same for every face of a shape that has a triangulation.
std::size_t split_apex_nodes(const TopoDS_Shape& shape);

// The nodal normals of a face's triangulation for the shaded view: where
// it has nodes at an apex, its normals as OCCT's presentations compute
// them (if it has none yet), and each apex node a corner of at most two
// triangles the surface's normal beside the apex at its place (ApexNormals
// ::at). A triangulation without apex nodes is left as it is.
void set_apex_normals(const TopoDS_Face& face, const occ::handle<Poly_Triangulation>& mesh);

// The same for every face of a shape that has a triangulation.
void set_apex_normals(const TopoDS_Shape& shape);

} // namespace mitcad::io
