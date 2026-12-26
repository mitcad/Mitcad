// SPDX-License-Identifier: MIT
#pragma once

// A section of Simulate's stock (I8, docs/cam.md "Section view in
// Simulate"): the stock cut by a plane square to one of the setup's work
// axes, from the stock's heights and the part's (one per grid node, as
// the player holds them): the cut face, coloured by what it is (material
// left over the part, the part under it, the part cut into), its
// outlines, and what it reads at a point of it (the stock's and the
// part's top there, the width of the material at that height), also in
// words. Plain arithmetic: no view, no model.

#include <optional>
#include <vector>

#include <QString>

#include "CamStock.hpp"

namespace mitcad::cam {

// The plane's axis: X or Y cut upright (along the other of them), Z level.
enum class SectionAxis { X, Y, Z };

// One place along an upright section: `s` its work coordinate along the
// cut (X for a Y section, Y for an X section), the stock's top and the
// part's top there (the stock's bottom where there is no part).
struct SectionSample {
  double s = 0.0;
  double stock = 0.0;
  double part = 0.0;
};

// What a point of the cut face is (the face's colours).
enum class SectionKind : unsigned char {
  Left = 0,  // stock over the part, or with no part under it
  Part = 1,  // the part (in the stock's place)
  Gouge = 2, // the part cut into: the stock below the part's top
};
constexpr int kSectionKinds = 3;

struct StockSection {
  SectionAxis axis = SectionAxis::Y;
  double at = 0.0;     // the plane's work coordinate
  double bottom = 0.0; // the stock's bottom
  double tolerance = 0.01;
  bool hasPart = false;
  // Upright: the places along the cut, in order (the grid's nodes along
  // it, read between the two rows or columns either side of the plane).
  std::vector<SectionSample> samples;
  // Level (Z): the grid and, per node, its kind at the plane's height, or
  // none (-1) where neither stock nor part reaches it.
  StockGrid grid;
  std::vector<signed char> kinds;

  bool empty() const { return samples.empty() && kinds.empty(); }
};

// The section of the stock `heights` (and the part's `part`, empty when
// the setup has none) at `at` along `axis`; empty when the plane misses the
// stock. A gouge is the part's top more than `tolerance` over the stock's.
StockSection stockSection(const StockGrid& grid, const std::vector<float>& heights, const std::vector<float>& part,
                          SectionAxis axis, double at, double tolerance = 0.01);

// The cut face for the view, in the design's coordinates: its triangles,
// each of a kind, and its lines as segments (six floats each: from x, y,
// z, to x, y, z).
struct SectionMesh {
  std::vector<float> points;        // x, y, z per vertex
  std::vector<int> triangles;       // three vertices each, from 0
  std::vector<unsigned char> kinds; // per triangle: its SectionKind
  std::vector<float> outline;       // the stock's cut edge
  std::vector<float> partLine;      // the part's top inside it (upright)

  bool empty() const { return triangles.empty(); }
  int triangleCount() const { return static_cast<int>(triangles.size() / 3); }
};

// The face of `section`, put in the design by `frame`.
SectionMesh sectionMesh(const StockSection& section, const WorkFrame& frame);

// What the section reads at a point of its plane (work coordinates): the
// stock's top and the part's there; the width of the material at the
// point's height along the cut (X and Y for a level section: `width` X,
// `depth` Y), when the point is in the material.
struct SectionReading {
  double stock = 0.0;
  std::optional<double> part;
  std::optional<double> width;
  std::optional<double> depth;
  bool inside = false; // the point is in the material
};
std::optional<SectionReading> sectionReading(const StockSection& section, const Point3& work);

// The reading at `work` in words, its places and its widths in the
// design's length `unit` (mitcad#6621), the places without it: "X 23.40:
// stock top Z -5.00, part top Z -5.20 (0.2 mm left); at Z -3.00 the
// material is 2.35 mm wide", a level section's "Z -3.00: the material 2.35
// mm wide in X, 4 mm in Y". The places have two decimals in mm, in another
// unit as many as show as much ("X 0.9213" in inches). Each width is joined
// to its unit with a nonbreaking space (mitcad#6779).
QString sectionReadingText(const StockSection& section, const SectionReading& reading, const Point3& work,
                           const QString& unit);

// "CAM section: Y = 30, 101 places, 0 cut into the part" ("Z = -5, 2310
// nodes, ...", ", flipped", "misses the stock"): for the log.
QString sectionLog(const StockSection& section, bool flipped);

} // namespace mitcad::cam
