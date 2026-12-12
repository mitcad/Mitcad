// SPDX-License-Identifier: MIT
// The stock in Simulate (mitcad#1013, cam/CamStock.hpp): the grid read
// from the query, runs and their changes, the surface with its sides and
// shades by the material left, the snapshots' places along the playback
// and the log lines the UI tests read.
#include "UnitTests.hpp"
#include "cam/CamStock.hpp"

#include <cmath>
#include <optional>

#include <QJsonValue>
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
  CHECK(mesh.triangleCount() == 6 + 2 * 6);
  CHECK(mesh.vertices() == 6 + 1 + 4 * 6);
  CHECK(!mesh.remaining);
  CHECK(mesh.points.size() == mesh.normals.size());
  CHECK(static_cast<int>(mesh.shades.size()) == mesh.vertices());
  // A flat top faces up.
  CHECK(std::abs(mesh.normals[2] - 1.0f) < 1e-6f);
  CHECK(mesh.log() == QStringLiteral("CAM stock overlay: 31 vertices, 18 triangles, plain"));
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
  // normals do not lean into the wall.
  CHECK(has(2.5f, 5.0f, 0.0f, 1.0f));
  CHECK(has(2.0f, 5.0f, -5.0f, 1.0f));
  // The wall has vertices of its own, level, facing out: on the side at
  // X = 2.5 (i = 5) along -X.
  bool facesOut = false;
  for (int v = 0; v < mesh.vertices(); ++v) {
    const auto k = static_cast<std::size_t>(v) * 3;
    if (std::abs(mesh.points[k] - 2.5f) < 1e-6f && std::abs(mesh.points[k + 1] - 5.0f) < 1e-6f &&
        std::abs(mesh.normals[k] + 1.0f) < 1e-6f && std::abs(mesh.normals[k + 2]) < 1e-6f) {
      facesOut = true;
    }
  }
  CHECK(facesOut);
  // A gentle slope (a rise of half a step per step, 27 degrees) is no wall.
  std::vector<float> ramp(grid.nodes());
  for (int j = 0; j < n; ++j) {
    for (int i = 0; i < n; ++i) {
      ramp[static_cast<std::size_t>(j * n + i)] = static_cast<float>(-5.0 + 0.25 * i);
    }
  }
  const mitcad::cam::StockMesh slope = mitcad::cam::stockMesh(grid, ramp, modelFrame());
  CHECK(slope.vertices() == static_cast<int>(grid.nodes()) + 4 * 4 * (n - 1));
}

// The area the top's triangles cover seen from above (sides stand up:
// none), and whether every triangle faces the way its normals do.
std::pair<double, bool> topArea(const mitcad::cam::StockMesh& mesh) {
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
    up = up && facing > -1e-12;
    area += std::abs(signedArea);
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
  CHECK(uncut.triangleCount() == 4 * (n - 1) + 2 * 4 * (n - 1));
  CHECK(uncut.vertices() == 4 * (n - 1) + 1 + 4 * 4 * (n - 1));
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
  CHECK(std::abs(roundArea - whole) < 1e-6);
  CHECK(roundFacing);
  // A rough surface (every other node lower) has no flat cell: two
  // triangles a cell, every node's vertex.
  std::vector<float> rough(grid.nodes(), 0.0f);
  for (std::size_t k = 0; k < rough.size(); k += 2) {
    rough[k] = -0.1f;
  }
  const mitcad::cam::StockMesh bumpy = mitcad::cam::stockMesh(grid, rough, modelFrame());
  CHECK(bumpy.triangleCount() == 2 * (n - 1) * (n - 1) + 2 * 4 * (n - 1));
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
    if (level && std::abs(x - 2.0f) < 1e-4f && y > 3.0f && y < 6.5f && z < -4.0f) {
      // A wall's foot beside the boss: the boss's class.
      ++walls;
      CHECK(mesh.shades[k] == 2.0f);
    } else if (!level && z > -1.0f && onBoss) {
      CHECK(mesh.shades[k] == 2.0f);
    } else if (!level && z < -4.0f && !onBoss) {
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

// The stock's look by its Stock Material (S6-4).
void lookTests() {
  using mitcad::cam::StockLook;
  using mitcad::cam::stockLookOf;
  CHECK(stockLookOf(QJsonValue()) == StockLook::Aluminium);
  CHECK(stockLookOf(QJsonValue(QStringLiteral("aluminium_7075"))) == StockLook::Aluminium);
  CHECK(stockLookOf(QJsonValue(QStringLiteral("steel_4140"))) == StockLook::Steel);
  CHECK(stockLookOf(QJsonValue(QStringLiteral("stainless_316"))) == StockLook::Stainless);
  CHECK(stockLookOf(QJsonValue(QStringLiteral("brass_c360"))) == StockLook::Brass);
  CHECK(stockLookOf(QJsonValue(QStringLiteral("copper_c110"))) == StockLook::Copper);
  CHECK(stockLookOf(QJsonValue(QStringLiteral("plastic"))) == StockLook::Plastic);
  CHECK(stockLookOf(QJsonValue(QStringLiteral("mdf"))) == StockLook::Wood);
  CHECK(mitcad::cam::stockLookName(StockLook::Brass) == QStringLiteral("brass"));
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
