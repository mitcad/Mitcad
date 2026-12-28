// SPDX-License-Identifier: MIT
// The stock in Simulate (mitcad#1013, cam/CamStock.hpp): the grid read
// from the query, runs and their changes, the surface with its sides and
// shades by the material left, the snapshots' places along the playback
// and the log lines the UI tests read.
#include "UnitTests.hpp"
#include "cam/CamStock.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cmath>
#include <optional>

#include <QColor>
#include <QJsonValue>
#include <QString>
#include <cstdio>
#include <utility>
#include <vector>

#include <QJsonArray>
#include <QJsonObject>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_stock.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using mitcad::cam::StockGrid;

// A grid of 3 x 2 nodes 1 mm apart from (0, 0), the stock from -10 to 0.
QJsonObject gridJson() {
  return {{QStringLiteral("origin"), QJsonArray{0.0, 0.0}},
          {QStringLiteral("step"), QJsonArray{1.0, 1.0}},
          {QStringLiteral("nx"), 3},
          {QStringLiteral("ny"), 2},
          {QStringLiteral("bottom"), -10.0},
          {QStringLiteral("top"), 0.0}};
}

// The design's own axes at the model origin.
mitcad::cam::WorkFrame modelFrame() {
  return mitcad::cam::WorkFrame::of({{QStringLiteral("origin"), QJsonArray{0.0, 0.0, 0.0}},
                                     {QStringLiteral("x"), QJsonArray{1.0, 0.0, 0.0}},
                                     {QStringLiteral("y"), QJsonArray{0.0, 1.0, 0.0}},
                                     {QStringLiteral("z"), QJsonArray{0.0, 0.0, 1.0}}});
}

void gridTests() {
  const StockGrid grid = StockGrid::of(gridJson());
  CHECK(grid.valid());
  CHECK(grid.nodes() == 6);
  CHECK(grid.bottom == -10.0);
  CHECK(!StockGrid::of(QJsonObject{}).valid());
}

void runsTests() {
  std::vector<float> z(6, 0.0f);
  CHECK(mitcad::cam::applyRuns(QJsonArray{0, 2, -1250, 3, 0, 1}, z));
  CHECK(z[0] == 0.0f && z[2] == -1.25f && z[4] == -1.25f && z[5] == 0.0f);
  // Changes: two unchanged, one lowered, three unchanged.
  CHECK(mitcad::cam::applyRuns(QJsonArray{0, -2, -3000, 1, 0, -3}, z));
  CHECK(z[1] == 0.0f && z[2] == -3.0f && z[3] == -1.25f);
  // In finer units than a micrometre.
  std::vector<float> fine(2, 0.0f);
  CHECK(mitcad::cam::applyRuns(QJsonArray{-125003, 1, 0, -1}, fine, 100000.0));
  CHECK(std::abs(fine[0] + 1.25003f) < 1e-6f && fine[1] == 0.0f);
  CHECK(!mitcad::cam::applyRuns(QJsonArray{0, 5}, z));
  CHECK(!mitcad::cam::applyRuns(QJsonArray{0, 7}, z));
  CHECK(!mitcad::cam::applyRuns(QJsonArray{0}, z));
}

void meshTests() {
  const StockGrid grid = StockGrid::of(gridJson());
  const std::vector<float> flat(6, 0.0f);
  const mitcad::cam::StockMesh mesh = mitcad::cam::stockMesh(grid, flat, modelFrame());
  // The two flat cells as one rectangle (S4d): a fan round its middle
  // through the six nodes of its outline (all on the edge, where the
  // sides meet it); six sides of two triangles (two along X on each long
  // edge, one along Y on each short edge).
  CHECK(mesh.triangleCount() == 6 + 2 * 6 + 2);
  CHECK(mesh.vertices() == 6 + 1 + 4 * 6 + 4);
  CHECK(!mesh.remaining);
  CHECK(mesh.points.size() == mesh.normals.size());
  CHECK(static_cast<int>(mesh.shades.size()) == mesh.vertices());
  // A flat top faces up.
  CHECK(std::abs(mesh.normals[2] - 1.0f) < 1e-6f);
  CHECK(mesh.log() == QStringLiteral("CAM stock overlay: 35 vertices, 20 triangles, plain"));
  // A stock cut through everywhere has nothing to draw.
  const std::vector<float> through(6, -10.0f);
  CHECK(mitcad::cam::stockMesh(grid, through, modelFrame()).empty());
  CHECK(mitcad::cam::stockMesh(grid, through, modelFrame()).log() == QStringLiteral("CAM stock overlay: none"));
  // Heights that do not fit the grid draw nothing.
  CHECK(mitcad::cam::stockMesh(grid, std::vector<float>(5, 0.0f), modelFrame()).empty());

  // Shaded by the material left over a part 1 mm under the top: the first
  // node 1 mm thick, the last cut 0.5 mm into it, the rest at the part.
  const std::vector<float> part(6, -1.0f);
  std::vector<float> cut(6, -1.0f);
  cut[0] = 0.0f;
  cut[5] = -1.5f;
  const mitcad::cam::StockMesh shaded = mitcad::cam::stockMesh(grid, cut, modelFrame(), &part, 0.01, 1.0);
  CHECK(shaded.remaining);
  CHECK(std::abs(shaded.shades[0] - 1.0f) < 1e-6f);
  CHECK(shaded.shades[5] == -1.0f);
  CHECK(shaded.shades[2] == 0.0f);
  CHECK(shaded.log().endsWith(QStringLiteral("by the material left")));
}

void frameTests() {
  CHECK(mitcad::cam::framePlaces(0, 10).empty());
  CHECK(mitcad::cam::framePlaces(3, 10) == (std::vector<int>{1, 2}));
  const std::vector<int> places = mitcad::cam::framePlaces(1001, 4);
  CHECK(places == (std::vector<int>{250, 500, 750, 1000}));
  CHECK(mitcad::cam::frameAt(places, 0) == -1);
  CHECK(mitcad::cam::frameAt(places, 250) == 0);
  CHECK(mitcad::cam::frameAt(places, 749) == 1);
  CHECK(mitcad::cam::frameAt(places, 1000) == 3);
}

// A grid of nx x ny nodes `step` apart, the stock from -10 to 0.
StockGrid squareGrid(int nx, int ny, double step) {
  return StockGrid::of({{QStringLiteral("origin"), QJsonArray{0.0, 0.0}},
                        {QStringLiteral("step"), QJsonArray{step, step}},
                        {QStringLiteral("nx"), nx},
                        {QStringLiteral("ny"), ny},
                        {QStringLiteral("bottom"), -10.0},
                        {QStringLiteral("top"), 0.0}});
}

// Sharp walls (S4c): a square boss 5 mm high on a floor, 0.5 mm grid.
void wallTests() {
  const int n = 20;
  const StockGrid grid = squareGrid(n, n, 0.5);
  std::vector<float> boss(grid.nodes(), -5.0f);
  for (int j = 5; j <= 14; ++j) {
    for (int i = 5; i <= 14; ++i) {
      boss[static_cast<std::size_t>(j * n + i)] = 0.0f;
    }
  }
  const mitcad::cam::StockMesh mesh = mitcad::cam::stockMesh(grid, boss, modelFrame());
  // A vertex at (x, y, z) whose normal's Z is `nz`.
  const auto has = [&mesh](float x, float y, float z, float nz) {
    for (int v = 0; v < mesh.vertices(); ++v) {
      const auto k = static_cast<std::size_t>(v) * 3;
      if (std::abs(mesh.points[k] - x) < 1e-6f && std::abs(mesh.points[k + 1] - y) < 1e-6f &&
          std::abs(mesh.points[k + 2] - z) < 1e-6f && std::abs(mesh.normals[k + 2] - nz) < 1e-6f) {
        return true;
      }
    }
    return false;
  };
  // The top at the wall's edge and the floor at its foot stay level: their
  // normals do not lean into the wall. Both are drawn on the wall's line,
  // half way between the last node of the top and the first of the floor
  // (X 2.5 and 2), the top on its own side of it.
  CHECK(!has(2.5f, 5.0f, 0.0f, 1.0f));
  const auto edge = [&mesh](float z) {
    float x = -1.0f;
    for (int v = 0; v < mesh.vertices(); ++v) {
      const auto k = static_cast<std::size_t>(v) * 3;
      if (std::abs(mesh.points[k + 1] - 5.0f) < 1e-3f && std::abs(mesh.points[k + 2] - z) < 1e-6f &&
          std::abs(mesh.points[k] - 2.25f) < 0.05f && std::abs(mesh.normals[k + 2] - 1.0f) < 1e-6f) {
        x = mesh.points[k];
      }
    }
    return x;
  };
  CHECK(edge(0.0f) > 0.0f && edge(-5.0f) > 0.0f);
  CHECK(edge(0.0f) >= edge(-5.0f));
  // The wall has vertices of its own, level, facing out: on the side at
  // X = 2.5 (i = 5) along -X, within a degree in its middle; a node from
  // the corner (Y = 3) within 15 degrees: the corner is not shaded round.
  bool facesOut = false;
  bool cornerKept = false;
  for (int v = 0; v < mesh.vertices(); ++v) {
    const auto k = static_cast<std::size_t>(v) * 3;
    if (std::abs(mesh.points[k] - 2.25f) < 0.05f && std::abs(mesh.points[k + 1] - 5.0f) < 0.05f &&
        mesh.normals[k] < -0.9998f && std::abs(mesh.normals[k + 2]) < 1e-6f) {
      facesOut = true;
    }
    if (std::abs(mesh.points[k] - 2.5f) < 0.1f && std::abs(mesh.points[k + 1] - 3.0f) < 0.1f &&
        mesh.normals[k] < -0.966f && std::abs(mesh.normals[k + 2]) < 1e-6f) {
      cornerKept = true;
    }
  }
  CHECK(facesOut);
  CHECK(cornerKept);
  // A wall at an angle to the grid (1 in 3) shines evenly: every normal of
  // its middle within 3 degrees of the wall's own.
  const StockGrid wide = squareGrid(60, 60, 0.5);
  std::vector<float> slant(wide.nodes(), 0.0f);
  for (int j = 0; j < 60; ++j) {
    for (int i = 0; i < 60; ++i) {
      slant[static_cast<std::size_t>(j * 60 + i)] = 3 * i + j < 120 ? 0.0f : -6.0f;
    }
  }
  const mitcad::cam::StockMesh leaning = mitcad::cam::stockMesh(wide, slant, modelFrame());
  int onWall = 0;
  double worst = 1.0;
  for (int v = 0; v < leaning.vertices(); ++v) {
    const auto k = static_cast<std::size_t>(v) * 3;
    if (std::abs(leaning.normals[k + 2]) < 0.5f && leaning.points[k + 1] > 6.0f && leaning.points[k + 1] < 23.0f &&
        leaning.points[k] > 5.0f && leaning.points[k] < 25.0f) {
      ++onWall;
      worst = std::min(worst, (3.0 * leaning.normals[k] + leaning.normals[k + 1]) / std::sqrt(10.0));
    }
  }
  CHECK(onWall > 30);
  CHECK(worst > std::cos(3.0 * 3.14159265358979 / 180.0));
  // A gentle slope (a rise of half a step per step, 27 degrees) is no wall.
  std::vector<float> ramp(grid.nodes());
  for (int j = 0; j < n; ++j) {
    for (int i = 0; i < n; ++i) {
      ramp[static_cast<std::size_t>(j * n + i)] = static_cast<float>(-5.0 + 0.25 * i);
    }
  }
  const mitcad::cam::StockMesh slope = mitcad::cam::stockMesh(grid, ramp, modelFrame());
  CHECK(slope.vertices() == static_cast<int>(grid.nodes()) + 4 * 4 * (n - 1) + 4); // the underside's last
}

// The area the top's triangles cover seen from above (sides stand up:
// none), or the underside's from below, and whether every triangle faces
// the way its normals do.
std::pair<double, bool> topArea(const mitcad::cam::StockMesh& mesh, bool underside = false) {
  double area = 0.0;
  bool up = true;
  for (std::size_t t = 0; t + 2 < mesh.triangles.size(); t += 3) {
    const auto p = [&](int k) {
      const auto v = static_cast<std::size_t>(mesh.triangles[t + static_cast<std::size_t>(k)]) * 3;
      return std::pair<double, double>{mesh.points[v], mesh.points[v + 1]};
    };
    const auto [ax, ay] = p(0);
    const auto [bx, by] = p(1);
    const auto [cx, cy] = p(2);
    const double signedArea = 0.5 * ((bx - ax) * (cy - ay) - (cx - ax) * (by - ay));
    // A triangle faces the way its normals do (walls included, S4d).
    const auto at = [&](int k, int axis) {
      return static_cast<double>(
          mesh.points[static_cast<std::size_t>(mesh.triangles[t + static_cast<std::size_t>(k)]) * 3 + static_cast<std::size_t>(axis)]);
    };
    const auto normal = [&](int k, int axis) {
      return static_cast<double>(
          mesh.normals[static_cast<std::size_t>(mesh.triangles[t + static_cast<std::size_t>(k)]) * 3 + static_cast<std::size_t>(axis)]);
    };
    double facing = 0.0;
    for (int axis = 0; axis < 3; ++axis) {
      const int a1 = (axis + 1) % 3;
      const int a2 = (axis + 2) % 3;
      facing += ((at(1, a1) - at(0, a1)) * (at(2, a2) - at(0, a2)) - (at(1, a2) - at(0, a2)) * (at(2, a1) - at(0, a1))) *
                (normal(0, axis) + normal(1, axis) + normal(2, axis));
    }
    // (Three nodes drawn on a wall's line may be a hair the other way round.)
    up = up && facing > -0.01;
    if ((normal(0, 2) < -0.5) == underside) {
      area += std::abs(signedArea);
    }
  }
  return {area, up};
}

// Flat areas (S4d): drawn as large rectangles, the top still covering the
// whole stock once, without gaps or overlaps.
void flatTests() {
  const int n = 20;
  const StockGrid grid = squareGrid(n, n, 0.5);
  const double whole = (n - 1) * 0.5 * (n - 1) * 0.5;
  // Uncut: one rectangle, a fan through the nodes round its edge; the
  // sides as before.
  const mitcad::cam::StockMesh uncut = mitcad::cam::stockMesh(grid, std::vector<float>(grid.nodes(), 0.0f), modelFrame());
  CHECK(uncut.triangleCount() == 4 * (n - 1) + 2 * 4 * (n - 1) + 2);
  CHECK(uncut.vertices() == 4 * (n - 1) + 1 + 4 * 4 * (n - 1) + 4);
  CHECK(std::abs(topArea(uncut).first - whole) < 1e-6);
  // A pocket 5 mm deep: fewer triangles than two a cell, the same area.
  std::vector<float> pocket(grid.nodes(), 0.0f);
  for (int j = 5; j <= 14; ++j) {
    for (int i = 5; i <= 14; ++i) {
      pocket[static_cast<std::size_t>(j * n + i)] = -5.0f;
    }
  }
  const mitcad::cam::StockMesh cut = mitcad::cam::stockMesh(grid, pocket, modelFrame());
  const auto [area, up] = topArea(cut);
  CHECK(std::abs(area - whole) < 1e-6);
  CHECK(up);
  CHECK(cut.triangleCount() - 2 * 4 * (n - 1) < 2 * (n - 1) * (n - 1));
  // Closed underneath, facing down; cut through, open there: the cells
  // whose four nodes are at the bottom.
  const auto [below, facesDown] = topArea(cut, true);
  CHECK(std::abs(below - whole) < 1e-6);
  CHECK(facesDown);
  std::vector<float> through = pocket;
  std::replace(through.begin(), through.end(), -5.0f, -10.0f);
  const double hole = whole - topArea(mitcad::cam::stockMesh(grid, through, modelFrame()), true).first;
  CHECK(hole > 4.8 * 4.8 && hole < 5.0 * 5.0); // to the walls' lines, 5 x 5 less its corners
  // A round boss 5 mm high: its wall on the grid's steps, every triangle
  // facing out the way its normals do (no dark streaks), the area whole.
  std::vector<float> round(grid.nodes(), -5.0f);
  for (int j = 0; j < n; ++j) {
    for (int i = 0; i < n; ++i) {
      if ((i - 9.5) * (i - 9.5) + (j - 9.5) * (j - 9.5) < 6.2 * 6.2) {
        round[static_cast<std::size_t>(j * n + i)] = 0.0f;
      }
    }
  }
  const auto [roundArea, roundFacing] = topArea(mitcad::cam::stockMesh(grid, round, modelFrame()));
  CHECK(std::abs(roundArea - whole) < 0.001 * whole);
  // Its outline a circle, not the grid's steps: every node of the top's edge
  // within a tenth of a step of the mean radius.
  const mitcad::cam::StockMesh disc = mitcad::cam::stockMesh(grid, round, modelFrame());
  double least = 1e9;
  double most = 0.0;
  for (int v = 0; v < disc.vertices(); ++v) {
    const auto k = static_cast<std::size_t>(v) * 3;
    if (std::abs(disc.normals[k + 2]) < 0.5f && disc.points[k + 2] > -0.1f) {
      const double r = std::hypot(disc.points[k] - 4.75, disc.points[k + 1] - 4.75);
      least = std::min(least, r);
      most = std::max(most, r);
    }
  }
  CHECK(most - least < 0.2 * 0.5);
  CHECK(roundFacing);
  // A rough surface (every other node lower) has no flat cell: two
  // triangles a cell, every node's vertex.
  std::vector<float> rough(grid.nodes(), 0.0f);
  for (std::size_t k = 0; k < rough.size(); k += 2) {
    rough[k] = -0.1f;
  }
  const mitcad::cam::StockMesh bumpy = mitcad::cam::stockMesh(grid, rough, modelFrame());
  CHECK(bumpy.triangleCount() == 2 * (n - 1) * (n - 1) + 2 * 4 * (n - 1) + 2);
  CHECK(std::abs(topArea(bumpy).first - whole) < 1e-6);
  // Shaded alike, merged; a shade of its own stays apart.
  std::vector<float> part(grid.nodes(), -1.0f);
  const std::vector<float> flat(grid.nodes(), -1.0f);
  const mitcad::cam::StockMesh plainShade = mitcad::cam::stockMesh(grid, flat, modelFrame(), &part, 0.01, 1.0);
  CHECK(plainShade.triangleCount() == uncut.triangleCount());
  part[static_cast<std::size_t>(10 * n + 10)] = -1.5f;
  const mitcad::cam::StockMesh oneLeft = mitcad::cam::stockMesh(grid, flat, modelFrame(), &part, 0.01, 1.0);
  CHECK(oneLeft.triangleCount() > plainShade.triangleCount());
  CHECK(std::abs(topArea(oneLeft).first - whole) < 1e-6);
}

// Tiles (S4c): their surfaces add up to the whole one; a change draws again
// only the tiles it touches and those whose normals it turns.
void tileTests() {
  const StockGrid grid = squareGrid(300, 200, 0.5);
  const mitcad::cam::StockTiling tiling = mitcad::cam::StockTiling::of(grid, 128);
  // 299 x 199 cells, 128 a side: 3 x 2 tiles; 64 a side (the default): 5 x 4.
  CHECK(mitcad::cam::StockTiling::of(grid).count() == 20);
  CHECK(tiling.across == 3 && tiling.down == 2 && tiling.count() == 6);
  CHECK(mitcad::cam::StockTiling::of(StockGrid{}).count() == 0);
  std::vector<float> heights(grid.nodes(), 0.0f);
  for (std::size_t k = 0; k < heights.size(); k += 7) {
    heights[k] = -3.0f;
  }
  int vertices = 0;
  double area = 0.0;
  for (int t = 0; t < tiling.count(); ++t) {
    const mitcad::cam::StockMesh tile = mitcad::cam::stockTileMesh(grid, heights, modelFrame(), tiling, t);
    area += topArea(tile).first;
    vertices += tile.vertices();
  }
  const mitcad::cam::StockMesh whole = mitcad::cam::stockMesh(grid, heights, modelFrame());
  // (Flat areas merge within a tile, so the triangles differ: the area
  // they cover is the same.)
  CHECK(std::abs(area - topArea(whole).first) < 1e-6);
  CHECK(vertices > whole.vertices()); // the tiles' edges' nodes are in both
  // Built side by side, the same tiles in the order asked; none asked: all.
  const std::vector<mitcad::cam::StockMesh> some =
      mitcad::cam::stockTileMeshes(grid, heights, modelFrame(), tiling, {4, 1});
  CHECK(some.size() == 2);
  CHECK(some[0].points == mitcad::cam::stockTileMesh(grid, heights, modelFrame(), tiling, 4).points);
  CHECK(some[1].triangles == mitcad::cam::stockTileMesh(grid, heights, modelFrame(), tiling, 1).triangles);
  CHECK(mitcad::cam::stockTileMeshes(grid, heights, modelFrame(), tiling, {}).size() == 6);
  // One node changed at (10, 10): the first tile only.
  const auto node = [](int i, int j) { return static_cast<qint64>(j) * 300 + i; };
  CHECK(mitcad::cam::changedTiles(QJsonArray{0, -node(10, 10), -1000, 1, 0, -(60000 - node(10, 10) - 1)}, tiling) ==
        (std::vector<int>{0}));
  // At (128, 10), beside the first tile's last cells: the first two.
  CHECK(mitcad::cam::changedTiles(QJsonArray{0, -node(128, 10), -1000, 1, 0, -(60000 - node(128, 10) - 1)}, tiling) ==
        (std::vector<int>{0, 1}));
  // At (135, 10), as far as a wall's normals read: the first two; one node
  // further, the second alone. Each tile drawn again comes out as if all
  // were.
  CHECK(mitcad::cam::changedTiles(QJsonArray{0, -node(135, 10), -1000, 1, 0, -(60000 - node(135, 10) - 1)}, tiling) ==
        (std::vector<int>{0, 1}));
  CHECK(mitcad::cam::changedTiles(QJsonArray{0, -node(136, 10), -1000, 1, 0, -(60000 - node(136, 10) - 1)}, tiling) ==
        (std::vector<int>{1}));
  std::vector<float> step(grid.nodes(), 0.0f);
  for (int j = 0; j < 200; ++j) {
    for (int i = 0; i < 300; ++i) {
      step[static_cast<std::size_t>(node(i, j))] = 3 * j + i < 170 ? 0.0f : -6.0f;
    }
  }
  std::vector<float> after = step;
  after[static_cast<std::size_t>(node(136, 10))] = -9.0f;
  CHECK(mitcad::cam::stockTileMesh(grid, step, modelFrame(), tiling, 0).normals ==
        mitcad::cam::stockTileMesh(grid, after, modelFrame(), tiling, 0).normals);
  // Nothing changed: none.
  CHECK(mitcad::cam::changedTiles(QJsonArray{0, -60000}, tiling).empty());
}

void logTests() {
  CHECK(mitcad::cam::stockLog(QStringLiteral("Setup 1"), StockGrid::of(gridJson()), 60) ==
        QStringLiteral("CAM stock: Setup 1, 3 x 2 nodes, 60 snapshots"));
  const QJsonObject remaining{{QStringLiteral("max"), 0.5},
                              {QStringLiteral("mean"), 0.125},
                              {QStringLiteral("gouge"), 0.0},
                              {QStringLiteral("beside"), 0.0},
                              {QStringLiteral("thickest"), QJsonArray{QJsonObject{}, QJsonObject{}}}};
  CHECK(mitcad::cam::remainingLog(QStringLiteral("Setup 1"), remaining) ==
        QStringLiteral("CAM remaining material: Setup 1: max 0.5, mean 0.125, gouge 0, beside 0, 2 place(s)"));
}

// The stock compared with the part (S6): class runs, each vertex its
// node's class, a wall's vertices the class of the column above them, and
// the log line.
void compareTests() {
  std::vector<unsigned char> classes(6, 0);
  CHECK(mitcad::cam::applyClassRuns(QJsonArray{1, 2, 2, 3, 4, 1}, classes));
  CHECK((classes == std::vector<unsigned char>{1, 1, 2, 2, 2, 4}));
  CHECK(mitcad::cam::applyClassRuns(QJsonArray{0, -2, 5, 1, 0, -3}, classes));
  CHECK(classes[2] == 5 && classes[1] == 1 && classes[3] == 2);
  CHECK(!mitcad::cam::applyClassRuns(QJsonArray{9, 6}, classes));
  CHECK(!mitcad::cam::applyClassRuns(QJsonArray{1, 7}, classes));
  CHECK(!mitcad::cam::applyClassRuns(QJsonArray{1}, classes));

  // A boss 5 mm high on a floor: the boss within (2), the floor cut (0)
  // round it, but the boss's walls are its own: within, not stock.
  const int n = 20;
  const StockGrid grid = squareGrid(n, n, 0.5);
  std::vector<float> boss(grid.nodes(), -5.0f);
  std::vector<unsigned char> sorted(grid.nodes(), 1);
  for (int j = 5; j <= 14; ++j) {
    for (int i = 5; i <= 14; ++i) {
      boss[static_cast<std::size_t>(j * n + i)] = 0.0f;
      sorted[static_cast<std::size_t>(j * n + i)] = 2;
    }
  }
  const std::vector<float> part(grid.nodes(), -5.0f);
  const mitcad::cam::StockMesh mesh =
      mitcad::cam::stockMesh(grid, boss, modelFrame(), &part, 0.01, 1.0, &sorted);
  CHECK(mesh.compared && !mesh.remaining);
  CHECK(mesh.log().endsWith(QStringLiteral("compared with the part")));
  int walls = 0;
  for (int v = 0; v < mesh.vertices(); ++v) {
    const auto k = static_cast<std::size_t>(v);
    const float x = mesh.points[k * 3];
    const float y = mesh.points[k * 3 + 1];
    const float z = mesh.points[k * 3 + 2];
    const bool level = std::abs(mesh.normals[k * 3 + 2]) < 0.5f;
    const bool onBoss = x >= 2.5f - 1e-4f && x <= 7.0f + 1e-4f && y >= 2.5f - 1e-4f && y <= 7.0f + 1e-4f;
    if (level && std::abs(x - 2.25f) < 0.05f && y > 3.0f && y < 6.5f && z < -4.0f) {
      // A wall's foot beside the boss: the boss's class.
      ++walls;
      CHECK(mesh.shades[k] == 2.0f);
    } else if (!level && z > -1.0f && onBoss) {
      CHECK(mesh.shades[k] == 2.0f);
    } else if (!level && z < -4.0f && z > -9.0f && !onBoss) { // (not the underside)
      CHECK(mesh.shades[k] == 1.0f);
    }
  }
  CHECK(walls > 0);

  const QJsonObject compare{
      {QStringLiteral("leftover"), 0.5},
      {QStringLiteral("tolerance"), 0.05},
      {QStringLiteral("accuracy"), 0.065},
      {QStringLiteral("report"),
       QJsonObject{{QStringLiteral("worst_left"), QJsonObject{{QStringLiteral("value"), 1.25}}},
                   {QStringLiteral("worst_gouge"), QJsonValue()},
                   {QStringLiteral("worst_over"), QJsonObject{{QStringLiteral("value"), 0.1}}},
                   {QStringLiteral("area"), QJsonObject{{QStringLiteral("not_judged"), 12.0}}}}}};
  CHECK(mitcad::cam::compareLog(QStringLiteral("Setup 1"), compare) ==
        QStringLiteral("CAM stock compare: Setup 1: leftover 0.5, tolerance 0.05, left 1.25, gouge none, over 0.1, "
                       "not judged 12 mm2, accuracy 0.065"));
}

// Stock to Model's point (S6-3): where a ray first meets the stock.
void hitTests() {
  const int n = 20;
  const StockGrid grid = squareGrid(n, n, 0.5); // 0 to 9.5, bottom -10
  std::vector<float> boss(grid.nodes(), -5.0f);
  for (int j = 5; j <= 14; ++j) {
    for (int i = 5; i <= 14; ++i) {
      boss[static_cast<std::size_t>(j * n + i)] = 0.0f;
    }
  }
  const auto near = [](const std::optional<mitcad::cam::Point3>& p, double x, double y, double z) {
    return p && std::abs((*p)[0] - x) < 0.01 && std::abs((*p)[1] - y) < 0.01 && std::abs((*p)[2] - z) < 0.01;
  };
  // Straight down onto the boss and onto the floor beside it.
  CHECK(near(mitcad::cam::stockHit(grid, boss, {4.0, 4.0, 20.0}, {0.0, 0.0, -1.0}), 4.0, 4.0, 0.0));
  CHECK(near(mitcad::cam::stockHit(grid, boss, {1.0, 1.0, 20.0}, {0.0, 0.0, -2.0}), 1.0, 1.0, -5.0));
  // Level, at -2: over the floor, then into the boss's wall, which rises
  // between the nodes at 2.0 (-5) and 2.5 (0): -2 at 2.3.
  CHECK(near(mitcad::cam::stockHit(grid, boss, {-5.0, 4.0, -2.0}, {1.0, 0.0, 0.0}), 2.3, 4.0, -2.0));
  // Level, at -7: into the stock's side at its edge.
  CHECK(near(mitcad::cam::stockHit(grid, boss, {-5.0, 4.0, -7.0}, {1.0, 0.0, 0.0}), 0.0, 4.0, -7.0));
  // Slanting down onto the boss's top.
  CHECK(near(mitcad::cam::stockHit(grid, boss, {0.0, 4.0, 4.0}, {1.0, 0.0, -1.0}), 4.0, 4.0, 0.0));
  // Away from it, and beside it.
  CHECK(!mitcad::cam::stockHit(grid, boss, {4.0, 4.0, 20.0}, {0.0, 0.0, 1.0}));
  CHECK(!mitcad::cam::stockHit(grid, boss, {20.0, 20.0, 20.0}, {0.0, 0.0, -1.0}));
  CHECK(!mitcad::cam::stockHit(grid, boss, {4.0, 4.0, 20.0}, {0.0, 0.0, 0.0}));
}

// How far apart two colours are in lightness and hue together (a plain sRGB
// distance, 0 to 441).
double distance(const QColor& a, const QColor& b) {
  return std::hypot(a.red() - b.red(), a.green() - b.green(), a.blue() - b.blue());
}

QJsonObject material(const char* id, double r, double g, double b, double metalness, double roughness) {
  return QJsonObject{{QStringLiteral("id"), QString::fromLatin1(id)},
                     {QStringLiteral("name"), QString::fromLatin1(id)},
                     {QStringLiteral("look"), QJsonObject{{QStringLiteral("color"), QJsonArray{r, g, b}},
                                                          {QStringLiteral("metalness"), metalness},
                                                          {QStringLiteral("roughness"), roughness}}}};
}

// The stock's look: its material's own appearance (S6-4, mitcad#7215).
void lookTests() {
  using mitcad::ColorRole;
  using mitcad::viewColor;
  using mitcad::cam::StockLook;
  using mitcad::cam::stockFinish;
  using mitcad::cam::stockLookColor;
  using mitcad::cam::stockLookOf;
  using mitcad::cam::stockLookName;
  // Without a material, and for one without an appearance: the aluminium.
  const QJsonObject plain{{QStringLiteral("id"), QStringLiteral("custom1")}, {QStringLiteral("look"), QJsonValue()}};
  for (const QJsonValue& none : {QJsonValue(), QJsonValue(plain)}) {
    CHECK(stockLookOf(none) == StockLook{});
    for (const bool dark : {false, true}) {
      CHECK(stockLookColor(stockLookOf(none), dark) == viewColor(ColorRole::CamStockAluminium, dark));
    }
    CHECK(stockLookName(stockLookOf(none)) == QStringLiteral("aluminium"));
  }
  const StockLook steel = stockLookOf(material("steel", 0.55, 0.56, 0.58, 1.0, 0.4));
  const StockLook copper = stockLookOf(material("copper", 0.80, 0.45, 0.30, 1.0, 0.3));
  const StockLook white = stockLookOf(material("pom", 0.96, 0.96, 0.96, 0.0, 0.35));
  const StockLook black = stockLookOf(material("abs", 0.03, 0.03, 0.03, 0.0, 0.4));
  const StockLook wood = stockLookOf(material("wood_oak", 0.72, 0.55, 0.36, 0.0, 0.6));
  // One of the user's in the very colour of a cut into the part.
  const QColor gouge = viewColor(ColorRole::CamGouge, false);
  const StockLook red = stockLookOf(material("custom2", gouge.redF(), gouge.greenF(), gouge.blueF(), 0.0, 0.5));
  CHECK(stockLookName(steel) == QStringLiteral("steel #8c8f94"));
  CHECK(steel != copper);
  for (const bool dark : {false, true}) {
    // Each its own colour, none the aluminium: copper redder than blue,
    // steel neutral.
    CHECK(distance(stockLookColor(steel, dark), stockLookColor(copper, dark)) > 40.0);
    CHECK(stockLookColor(copper, dark).red() > stockLookColor(copper, dark).blue() + 60);
    // Black and white stay light and dark enough for the shade to show.
    CHECK(stockLookColor(black, dark).lightness() > 60);
    CHECK(stockLookColor(white, dark).lightness() < 235);
    // A cut face never reads as a mark of the simulation.
    for (const StockLook& look : {steel, copper, white, black, wood, red}) {
      for (const ColorRole role : {ColorRole::CamLeftThin, ColorRole::CamLeftThick, ColorRole::CamGouge,
                                   ColorRole::CamCompareLeft, ColorRole::CamCompareOver, ColorRole::CamCompareGouge,
                                   ColorRole::CamCompareNotJudged, ColorRole::SectionCap}) {
        const double apart = distance(stockLookColor(look, dark), viewColor(role, dark));
        CHECK(apart > 20.0);
        if (apart <= 20.0) {
          std::fprintf(stderr, "  %s %s against %s\n", qPrintable(stockLookName(look)),
                       qPrintable(stockLookColor(look, dark).name()), qPrintable(viewColor(role, dark).name()));
        }
      }
    }
  }
  // Metal bright and sharp, plastic softer, wood matte.
  CHECK(stockFinish(steel).shine > stockFinish(white).shine);
  CHECK(stockFinish(white).shine > stockFinish(wood).shine);
  CHECK(stockFinish(steel).gloss > stockFinish(white).gloss);
  CHECK(stockFinish(white).gloss > stockFinish(wood).gloss);
  // How the surface takes the light, with the metalness and roughness of the
  // library's looks (core/model-base/src/appearance.rs): cast iron is the
  // roughest metal, cherry and teak the smoothest woods, ABS' black the
  // roughest plastic.
  using mitcad::cam::StockSurface;
  using mitcad::cam::stockSurface;
  const auto surfaceOf = [](const char* id, double metalness, double roughness) {
    return stockSurface(stockLookOf(material(id, 0.5, 0.5, 0.5, metalness, roughness)));
  };
  CHECK(stockSurface(StockLook{}) == StockSurface::Metal);
  CHECK(surfaceOf("stainless_steel", 1.0, 0.12) == StockSurface::Metal);
  CHECK(surfaceOf("cast_iron", 1.0, 0.7) == StockSurface::Metal);
  CHECK(surfaceOf("wood_cherry", 0.0, 0.5) == StockSurface::Matt);
  CHECK(surfaceOf("wood_pine", 0.0, 0.55) == StockSurface::Matt);
  CHECK(surfaceOf("wood_oak", 0.0, 0.6) == StockSurface::Matt);
  CHECK(surfaceOf("mdf_raw", 0.0, 0.75) == StockSurface::Matt);
  CHECK(surfaceOf("pom", 0.0, 0.35) == StockSurface::Smooth);
  CHECK(surfaceOf("abs", 0.0, 0.4) == StockSurface::Smooth);
}

} // namespace

int camStockTests() {
  failures = 0;
  gridTests();
  runsTests();
  meshTests();
  wallTests();
  flatTests();
  tileTests();
  frameTests();
  logTests();
  compareTests();
  hitTests();
  lookTests();
  return failures;
}
MITCAD_UNIT_TEST(camStockTests);
