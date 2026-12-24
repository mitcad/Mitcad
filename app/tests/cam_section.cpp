// SPDX-License-Identifier: MIT
// Simulate's section view (I8, cam/CamSection.hpp) on a block 10 x 4 x 10
// mm with a pocket 6 deep across it from X 3 to 7, the part's floor 0.2
// under it and an island at X 5 the pocket cut 1 mm into: the upright cuts
// (on a row and between two), the level cut, the face's kinds and lines in
// a moved work frame, and the readings (the material's width at a
// height).
#include "UnitTests.hpp"
#include "cam/CamSection.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_section.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace cam = mitcad::cam;

bool near(double a, double b) { return std::abs(a - b) < 1e-6; }
bool near(const std::optional<double>& a, double b) { return a.has_value() && near(*a, b); }

int count(const cam::SectionMesh& mesh, cam::SectionKind kind) {
  return static_cast<int>(std::count(mesh.kinds.begin(), mesh.kinds.end(), static_cast<unsigned char>(kind)));
}

} // namespace

int camSectionTests() {
  failures = 0;
  cam::StockGrid grid;
  grid.nx = 11;
  grid.ny = 5;
  grid.bottom = -10.0;
  grid.top = 0.0;
  std::vector<float> stock(grid.nodes(), 0.0f);
  std::vector<float> part(grid.nodes(), 0.0f);
  const auto node = [&](int i, int j) { return static_cast<std::size_t>(j * grid.nx + i); };
  for (int j = 0; j < grid.ny; ++j) {
    for (int i = 3; i <= 7; ++i) {
      stock[node(i, j)] = -6.0f;
      part[node(i, j)] = i == 5 ? -5.0f : -6.2f;
    }
  }
  // A step at the front left corner, to read between two rows.
  stock[node(0, 3)] = -2.0f;

  // Along X on the row Y 2: eleven places, the island cut into.
  const cam::StockSection y2 = cam::stockSection(grid, stock, part, cam::SectionAxis::Y, 2.0);
  CHECK(y2.samples.size() == 11);
  CHECK(near(y2.samples[4].stock, -6.0) && near(y2.samples[4].part, -6.2));
  CHECK(cam::sectionLog(y2, false) == QStringLiteral("CAM section: Y = 2, 11 places, 1 cut into the part"));
  // Between the rows 2 and 3: halfway.
  const cam::StockSection between = cam::stockSection(grid, stock, part, cam::SectionAxis::Y, 2.5);
  CHECK(near(between.samples[0].stock, -1.0));
  // Off the stock: nothing.
  CHECK(cam::stockSection(grid, stock, part, cam::SectionAxis::Y, 4.5).empty());
  CHECK(cam::sectionLog(cam::stockSection(grid, stock, part, cam::SectionAxis::Y, -1.0), true) ==
        QStringLiteral("CAM section: Y = -1, misses the stock"));
  // Along Y at X 5: the island everywhere.
  const cam::StockSection x5 = cam::stockSection(grid, stock, part, cam::SectionAxis::X, 5.0);
  CHECK(x5.samples.size() == 5);
  CHECK(cam::sectionLog(x5, true) == QStringLiteral("CAM section: X = 5, 5 places, 5 cut into the part, flipped"));

  // The face of Y 2 in a work frame 100 along the design's X: in the
  // plane, the part, the material over it and the cut into it.
  cam::WorkFrame frame;
  frame.origin = {100.0, 0.0, 0.0};
  frame.valid = true;
  const cam::SectionMesh face = cam::sectionMesh(y2, frame);
  CHECK(!face.empty());
  CHECK(count(face, cam::SectionKind::Part) > 0);
  CHECK(count(face, cam::SectionKind::Left) > 0);
  CHECK(count(face, cam::SectionKind::Gouge) > 0);
  bool inPlane = true;
  float lowest = 1e9f;
  float leftmost = 1e9f;
  for (std::size_t k = 0; k + 2 < face.points.size(); k += 3) {
    inPlane = inPlane && near(face.points[k + 1], 2.0);
    lowest = std::min(lowest, face.points[k + 2]);
    leftmost = std::min(leftmost, face.points[k]);
  }
  CHECK(inPlane);
  CHECK(near(lowest, -10.0));
  CHECK(near(leftmost, 100.0));
  CHECK(face.outline.size() % 6 == 0 && !face.outline.empty());
  CHECK(!face.partLine.empty());
  // Without the part: all material over nothing.
  const cam::SectionMesh plain = cam::sectionMesh(cam::stockSection(grid, stock, {}, cam::SectionAxis::Y, 2.0), {});
  CHECK(count(plain, cam::SectionKind::Left) == plain.triangleCount() && plain.partLine.empty());

  // Readings: the wall from the front to the pocket at Z -3 is 2.5 wide
  // (the top crosses -3 halfway to X 3); in the pocket's floor all of it.
  const auto wall = cam::sectionReading(y2, {1.5, 2.0, -3.0});
  CHECK(wall && wall->inside && near(wall->stock, 0.0) && near(wall->width, 2.5));
  CHECK(wall && near(wall->part, 0.0)); // the wall is the part's
  const auto floor = cam::sectionReading(y2, {5.0, 2.0, -6.1});
  CHECK(floor && floor->inside && near(floor->stock, -6.0) && near(floor->part, -5.0) && near(floor->width, 10.0));
  const auto air = cam::sectionReading(y2, {5.0, 2.0, -3.0});
  CHECK(air && !air->inside && !air->width);
  CHECK(!cam::sectionReading(y2, {12.0, 2.0, -3.0}));

  // Level at Z -3: the walls either side of the pocket are the part; the
  // pocket is air.
  const cam::StockSection z3 = cam::stockSection(grid, stock, part, cam::SectionAxis::Z, -3.0);
  CHECK(z3.kinds.size() == grid.nodes());
  CHECK(z3.kinds[node(1, 2)] == static_cast<signed char>(cam::SectionKind::Part));
  CHECK(z3.kinds[node(5, 2)] == -1);
  CHECK(cam::sectionLog(z3, false) == QStringLiteral("CAM section: Z = -3, 30 nodes, 0 cut into the part"));
  const auto level = cam::sectionReading(z3, {1.0, 2.0, -3.0});
  CHECK(level && level->inside && near(level->width, 2.5) && near(level->depth, 4.0));
  // At Z -5.5 the island is cut into; without the part the material only.
  const cam::StockSection z55 = cam::stockSection(grid, stock, part, cam::SectionAxis::Z, -5.5);
  CHECK(z55.kinds[node(5, 0)] == static_cast<signed char>(cam::SectionKind::Gouge));
  CHECK(cam::sectionLog(z55, false) == QStringLiteral("CAM section: Z = -5.5, 35 nodes, 5 cut into the part"));
  const cam::SectionMesh levelFace = cam::sectionMesh(z55, {});
  CHECK(count(levelFace, cam::SectionKind::Gouge) == 2 * grid.ny);
  CHECK(!levelFace.outline.empty());
  CHECK(cam::stockSection(grid, stock, {}, cam::SectionAxis::Z, -5.5).kinds[node(5, 0)] == -1);
  CHECK(cam::stockSection(grid, stock, part, cam::SectionAxis::Z, 1.0).empty());
  return failures;
}
MITCAD_UNIT_TEST(camSectionTests);
