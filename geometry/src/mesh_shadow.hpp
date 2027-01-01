// SPDX-License-Identifier: MIT
#pragma once

#include <algorithm>
#include <array>
#include <cmath>
#include <cstddef>
#include <limits>
#include <vector>

#include <BRep_Tool.hxx>
#include <Poly_Triangulation.hxx>
#include <TopAbs_ShapeEnum.hxx>
#include <TopExp_Explorer.hxx>
#include <TopLoc_Location.hxx>
#include <TopoDS.hxx>
#include <TopoDS_Shape.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_Trsf.hxx>

namespace mitcad::geometry::detail {

// The triangles of a shape's faces in a view's plane, to tell of a point there
// that a line along the view through it surely meets the shape (mitcad#8169),
// without a search on the surfaces: a face of a long spring is one B-spline,
// whose every line searched all of its turns, and the lines beside a view's
// hidden outlines took 31 s of the 32 s that a spring of 3.5 turns took.
//
// Why it is sure: the triangles of one face joined around the point, across
// every side that passes within `margin` of it, are a piece of the face's
// triangulation that covers the point and whose border passes nowhere nearer
// than that. The surface over the piece lies within the triangulation's
// deviation of it, less than the margin, so its border does not reach the point
// either, and moving the triangles onto the surface cannot uncover the point
// (its winding number about the point stays). Triangles whose side turns over in
// the view (an outline) are not joined, nor those of two faces.
//
// It says nothing of the other points, those near an outline or an edge and
// those outside: they are for the lines.
class MeshShadow {
public:
  // `deviation`: the most the triangulation deviates from the faces.
  MeshShadow(const TopoDS_Shape& shape, const gp_Dir& x_axis, const gp_Dir& y_axis, double deviation)
      : m_margin(kMargin * deviation) {
    for (TopExp_Explorer face(shape, TopAbs_FACE); face.More(); face.Next()) {
      TopLoc_Location location;
      const occ::handle<Poly_Triangulation> mesh = BRep_Tool::Triangulation(TopoDS::Face(face.Current()), location);
      if (mesh.IsNull()) {
        continue;
      }
      const gp_Trsf placed = location.Transformation();
      const std::size_t before = m_nodes.size();
      for (int k = 1; k <= mesh->NbNodes(); ++k) {
        const gp_Pnt p = mesh->Node(k).Transformed(placed);
        m_nodes.push_back({p.XYZ().Dot(x_axis.XYZ()), p.XYZ().Dot(y_axis.XYZ())});
      }
      for (int k = 1; k <= mesh->NbTriangles(); ++k) {
        int a = 0;
        int b = 0;
        int c = 0;
        mesh->Triangle(k).Get(a, b, c);
        add(before + static_cast<std::size_t>(a) - 1, before + static_cast<std::size_t>(b) - 1,
            before + static_cast<std::size_t>(c) - 1);
      }
    }
    lay_grid();
  }

  // Whether a line along the view through the point surely meets the shape.
  bool covers(double x, double y) const {
    if (m_triangles.empty() || x < m_x0 || y < m_y0 || x > m_x1 || y > m_y1) {
      return false;
    }
    const Place p{x, y};
    std::vector<std::size_t> close_by;
    const Cells cells = cells_of(x - m_margin, y - m_margin, x + m_margin, y + m_margin);
    for (std::size_t j = cells.y0; j <= cells.y1; ++j) {
      for (std::size_t i = cells.x0; i <= cells.x1; ++i) {
        const std::size_t cell = j * m_columns + i;
        close_by.insert(close_by.end(), m_listed.begin() + static_cast<std::ptrdiff_t>(m_starts[cell]),
                    m_listed.begin() + static_cast<std::ptrdiff_t>(m_starts[cell + 1]));
      }
    }
    std::sort(close_by.begin(), close_by.end());
    close_by.erase(std::unique(close_by.begin(), close_by.end()), close_by.end());
    for (std::size_t k = 0; k < close_by.size(); ++k) {
      if (holds(m_triangles[close_by[k]], p) && surrounded(close_by, k, p)) {
        return true;
      }
    }
    return false;
  }

private:
  // How far from the point a border has to stay, in times the deviation.
  static constexpr double kMargin = 1.5;
  // The grid's cells along the longer side of the shape's box in the view, and
  // how often the triangles may be listed in all before the cells are doubled.
  static constexpr double kCells = 512.0;
  static constexpr double kListedEach = 16.0;
  static constexpr double kListedMore = 1e6;

  struct Place {
    double x;
    double y;
  };
  using Triangle = std::array<std::size_t, 3>; // nodes, counterclockwise in the view
  struct Cells {
    std::size_t x0;
    std::size_t y0;
    std::size_t x1;
    std::size_t y1;
  };

  // Twice the area of the triangle a, b, c, positive counterclockwise.
  static double turn(const Place& a, const Place& b, const Place& c) {
    return (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
  }

  static double distance(const Place& p, const Place& a, const Place& b) {
    const double dx = b.x - a.x;
    const double dy = b.y - a.y;
    const double square = dx * dx + dy * dy;
    const double t = square > 0.0 ? std::clamp(((p.x - a.x) * dx + (p.y - a.y) * dy) / square, 0.0, 1.0) : 0.0;
    return std::hypot(p.x - (a.x + t * dx), p.y - (a.y + t * dy));
  }

  // One seen edge on covers nothing.
  void add(std::size_t a, std::size_t b, std::size_t c) {
    const double area = turn(m_nodes[a], m_nodes[b], m_nodes[c]);
    if (area > 0.0) {
      m_triangles.push_back({a, b, c});
    } else if (area < 0.0) {
      m_triangles.push_back({a, c, b});
    }
  }

  bool holds(const Triangle& t, const Place& p) const {
    return turn(m_nodes[t[0]], m_nodes[t[1]], p) >= 0.0 && turn(m_nodes[t[1]], m_nodes[t[2]], p) >= 0.0 &&
           turn(m_nodes[t[2]], m_nodes[t[0]], p) >= 0.0;
  }

  // Whether the triangles joined to the one at `first` of `close_by` go on across
  // every side within the margin of the point. (The neighbour across such a side
  // is in `close_by`: it has the side. Turned over in the view it runs along the side
  // the same way, not the other, and is not found.)
  bool surrounded(const std::vector<std::size_t>& close_by, std::size_t first, const Place& p) const {
    std::vector<bool> joined(close_by.size(), false);
    std::vector<std::size_t> todo{first};
    joined[first] = true;
    while (!todo.empty()) {
      const Triangle t = m_triangles[close_by[todo.back()]];
      todo.pop_back();
      for (std::size_t s = 0; s < 3; ++s) {
        const std::size_t a = t[s];
        const std::size_t b = t[(s + 1) % 3];
        if (distance(p, m_nodes[a], m_nodes[b]) > m_margin) {
          continue;
        }
        std::size_t across = close_by.size();
        for (std::size_t k = 0; k < close_by.size() && across == close_by.size(); ++k) {
          const Triangle& other = m_triangles[close_by[k]];
          for (std::size_t o = 0; o < 3; ++o) {
            if (other[o] == b && other[(o + 1) % 3] == a) {
              across = k;
            }
          }
        }
        if (across == close_by.size()) {
          return false;
        }
        if (!joined[across]) {
          joined[across] = true;
          todo.push_back(across);
        }
      }
    }
    return true;
  }

  std::size_t column(double x) const {
    return static_cast<std::size_t>(std::clamp((x - m_x0) / m_cell, 0.0, static_cast<double>(m_columns - 1)));
  }
  std::size_t row(double y) const {
    return static_cast<std::size_t>(std::clamp((y - m_y0) / m_cell, 0.0, static_cast<double>(m_rows - 1)));
  }
  Cells cells_of(double x0, double y0, double x1, double y1) const {
    return {column(x0), row(y0), column(x1), row(y1)};
  }
  Cells cells_of(const Triangle& t) const {
    const Place& a = m_nodes[t[0]];
    const Place& b = m_nodes[t[1]];
    const Place& c = m_nodes[t[2]];
    return cells_of(std::min({a.x, b.x, c.x}), std::min({a.y, b.y, c.y}), std::max({a.x, b.x, c.x}),
                    std::max({a.y, b.y, c.y}));
  }

  void lay_grid() {
    if (m_triangles.empty()) {
      return;
    }
    for (const Triangle& t : m_triangles) {
      for (const std::size_t node : t) {
        m_x0 = std::min(m_x0, m_nodes[node].x);
        m_y0 = std::min(m_y0, m_nodes[node].y);
        m_x1 = std::max(m_x1, m_nodes[node].x);
        m_y1 = std::max(m_y1, m_nodes[node].y);
      }
    }
    // (Not empty: a triangle with an area has a box with one.)
    m_cell = std::max(std::max(m_x1 - m_x0, m_y1 - m_y0) / kCells, m_margin);
    const double most = kListedEach * static_cast<double>(m_triangles.size()) + kListedMore;
    for (;; m_cell *= 2.0) {
      m_columns = static_cast<std::size_t>((m_x1 - m_x0) / m_cell) + 1;
      m_rows = static_cast<std::size_t>((m_y1 - m_y0) / m_cell) + 1;
      double listed = 0.0;
      for (const Triangle& t : m_triangles) {
        const Cells c = cells_of(t);
        listed += static_cast<double>(c.x1 - c.x0 + 1) * static_cast<double>(c.y1 - c.y0 + 1);
      }
      if (listed <= most || m_columns * m_rows == 1) {
        break;
      }
    }
    // Each cell's triangles one after another: counted, then listed.
    m_starts.assign(m_columns * m_rows + 1, 0);
    const auto each_cell = [this](const Triangle& t, const auto& visit) {
      const Cells c = cells_of(t);
      for (std::size_t j = c.y0; j <= c.y1; ++j) {
        for (std::size_t i = c.x0; i <= c.x1; ++i) {
          visit(j * m_columns + i);
        }
      }
    };
    for (const Triangle& t : m_triangles) {
      each_cell(t, [this](std::size_t cell) { ++m_starts[cell + 1]; });
    }
    for (std::size_t cell = 0; cell + 1 < m_starts.size(); ++cell) {
      m_starts[cell + 1] += m_starts[cell];
    }
    m_listed.resize(m_starts.back());
    std::vector<std::size_t> next(m_starts.begin(), m_starts.end() - 1);
    for (std::size_t k = 0; k < m_triangles.size(); ++k) {
      each_cell(m_triangles[k], [this, &next, k](std::size_t cell) { m_listed[next[cell]++] = k; });
    }
  }

  double m_margin;
  std::vector<Place> m_nodes;
  std::vector<Triangle> m_triangles;
  double m_x0 = std::numeric_limits<double>::max();
  double m_y0 = std::numeric_limits<double>::max();
  double m_x1 = std::numeric_limits<double>::lowest();
  double m_y1 = std::numeric_limits<double>::lowest();
  double m_cell = 1.0;
  std::size_t m_columns = 1;
  std::size_t m_rows = 1;
  std::vector<std::size_t> m_starts;
  std::vector<std::size_t> m_listed;
};

} // namespace mitcad::geometry::detail
