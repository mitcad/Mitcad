// SPDX-License-Identifier: MIT
#pragma once

// The stock in Simulate (mitcad#1013, phase 3; app/COMMANDS.md "The CNC
// group"): the height grid of the `cam_simulate` query (core/model-api
// reference/manufacturing.md, "CAM: stock simulation") read from its runs, turned into a
// surface in the design by the setup's work frame, shaded by the material
// it leaves over the part, and the snapshots' places along Simulate's
// playback. Plain Qt Core and arithmetic: no view, no model.

#include <cstddef>
#include <optional>
#include <vector>

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "CamToolpaths.hpp"

namespace mitcad::cam {

// The query's `grid`: nx by ny nodes from the origin (work X and Y), a step
// apart, the stock standing on `bottom`, its top before the cut `top`.
struct StockGrid {
  double originX = 0.0;
  double originY = 0.0;
  double stepX = 1.0;
  double stepY = 1.0;
  int nx = 0;
  int ny = 0;
  double bottom = 0.0;
  double top = 0.0;

  static StockGrid of(const QJsonObject& grid);
  bool valid() const { return nx > 0 && ny > 0; }
  std::size_t nodes() const { return static_cast<std::size_t>(nx) * static_cast<std::size_t>(ny); }
};

// Applies runs to the heights (one per node, mm): pairs of a height (µm,
// or `perMm` units a millimetre) and a count of nodes, a negative count
// leaving that many as they are.
// False, the heights unchanged in part, when the runs do not cover the
// nodes exactly.
bool applyRuns(const QJsonArray& runs, std::vector<float>& heights, double perMm = 1000.0);

// The classes of the stock compared with the part (simulation S6; the
// `cam_playback` answer's `compare`), one per node: 0 no material, 1 left
// (more than the leftover stock expected), 2 within its tolerance, 3 over
// (more removed than the leftover, not into the part), 4 cut into the
// part, 5 not judged (under an undercut of the part).
enum class StockClass : unsigned char { Cut = 0, Left = 1, Within = 2, Over = 3, Gouge = 4, NotJudged = 5 };
constexpr int kStockClasses = 6;

// How the stock looks (S6-4, mitcad#7215): its material's own appearance,
// its colour and finish; aluminium without a Stock Material, or for one that
// has no appearance.
struct StockLook {
  QString material;       // the material's id, for the log; empty without one
  QColor color;           // its appearance's, sRGB; invalid for the aluminium
  double metalness = 1.0; // 0 to 1
  double roughness = 0.4; // 0 mirror to 1 matte
  bool operator==(const StockLook& other) const {
    return material == other.material && color == other.color && metalness == other.metalness &&
           roughness == other.roughness;
  }
  bool operator!=(const StockLook& other) const { return !(*this == other); }
};
// The look of a `cam_playback` answer's `material` (`{id, name, look:
// {color, metalness, roughness}}`, or null).
StockLook stockLookOf(const QJsonValue& material);
// Its colour in the view, on a light or a dark background: the material's
// hue, between the darkest and the lightest at which steps, walls and shade
// still show, and apart in lightness from the colours Simulate marks the
// stock with (the material left, the comparison's classes, a cut into the
// part) and from the part in the section, so that a cut face never reads as
// one of them.
QColor stockLookColor(const StockLook& look, bool dark);
// How its surface takes the studio's light (view/StockShine.hpp): a metal
// mirrors it, wood is matt, plastic smooth. By the appearance: a metal from
// half metallic up; else matt from a roughness of 0.5, where the library's
// woods and panels start and none of its plastics reaches.
enum class StockSurface { Metal = 0, Matt = 1, Smooth = 2 };
StockSurface stockSurface(const StockLook& look);
// Its highlights: how bright (0 to 1) and how sharp (0 to 1).
struct StockFinish {
  double shine = 0.85;
  double gloss = 0.78;
};
StockFinish stockFinish(const StockLook& look);
// "aluminium" without a material, else its id and its appearance's colour,
// "titanium #8a8d91": for the log.
QString stockLookName(const StockLook& look);
// Applies class runs (pairs of a class and a count, a negative count
// leaving that many as they are); false as applyRuns.
bool applyClassRuns(const QJsonArray& runs, std::vector<unsigned char>& classes);

// The stock's surface for the 3D view: its top over each cell of the grid
// that holds material (two triangles, split along the diagonal nearer in
// height), and its sides down to its bottom along the grid's edges;
// design coordinates, a normal and a shade per vertex. Sharp walls (S4c):
// a node's normal does not lean into a step beside it, and a triangle
// steeper than four of the grid's steps is a wall, with vertices of its
// own whose normals are level, turning smoothly round a curved wall.
struct StockMesh {
  std::vector<float> points;  // x, y, z per vertex
  std::vector<float> normals; // x, y, z per vertex
  // Per vertex: 0 the plain stock or nothing left over the part, from 0 to
  // 1 the material left from just over the tolerance to the thickest, -1
  // cut into the part.
  // Compared with the part (S6, `compared`): the vertex's StockClass.
  std::vector<float> shades;
  std::vector<int> triangles; // three vertices each, from 0
  bool remaining = false;     // shaded by the material left
  bool compared = false;      // coloured by the classes compared (S6)

  int vertices() const { return static_cast<int>(points.size() / 3); }
  int triangleCount() const { return static_cast<int>(triangles.size() / 3); }
  bool empty() const { return triangles.empty(); }
  // "CAM stock overlay: 2255 vertices, 4320 triangles, plain" (or "by the
  // material left"), "CAM stock overlay: none": the view's log line.
  QString log() const;
};

// The surface of `heights` (one per node). With `part` (the part's heights,
// one per node) the shades say the material left over it: a node more
// than `tolerance` above the part is shaded by its thickness up to
// `thickest`, one more than `tolerance` below the lowest part round it is
// cut into the part. With `classes` (one per node, S6) instead each vertex
// has its node's class; a wall's vertices the class of the highest node
// round them, so a wall reads as the column it is the side of.
StockMesh stockMesh(const StockGrid& grid, const std::vector<float>& heights, const WorkFrame& frame,
                    const std::vector<float>* part = nullptr, double tolerance = 0.01, double thickest = 0.0,
                    const std::vector<unsigned char>* classes = nullptr);

// Where a ray (work coordinates: from `origin` along `direction`) first
// meets the stock's surface as `heights` give it: its top between the
// nodes (bilinear) or its sides; none when it misses (S6-3, Stock to
// Model under the mouse). Within a hundredth of the grid's step.
std::optional<Point3> stockHit(const StockGrid& grid, const std::vector<float>& heights, const Point3& origin,
                               const Point3& direction);

// The grid cut in square tiles of cells for drawing (simulation S4c): a
// change of some nodes draws only the tiles it touches again, so a fine
// grid plays as fast as a coarse one. Tiles are numbered across first.
constexpr int kStockTile = 64; // cells a side
struct StockTiling {
  int nx = 0; // the grid's nodes
  int ny = 0;
  int size = kStockTile;
  int across = 0; // tiles
  int down = 0;

  static StockTiling of(const StockGrid& grid, int size = kStockTile);
  int count() const { return across * down; }
  // Marks in `dirty` (one per tile) the tiles whose cells the nodes
  // [first, last) (node order) touch, with the cells round them whose
  // normals they turn.
  void touch(std::size_t first, std::size_t last, std::vector<char>& dirty) const;
};

// The tiles a change's runs (applyRuns) touch, in order.
std::vector<int> changedTiles(const QJsonArray& runs, const StockTiling& tiling);

// The tiles given (by number; all of them when `tiles` is empty), built on
// the processor's cores side by side, in the order given.
std::vector<StockMesh> stockTileMeshes(const StockGrid& grid, const std::vector<float>& heights,
                                       const WorkFrame& frame, const StockTiling& tiling,
                                       const std::vector<int>& tiles, const std::vector<float>* part = nullptr,
                                       double tolerance = 0.01, double thickest = 0.0,
                                       const std::vector<unsigned char>* classes = nullptr);

// One tile's part of stockMesh: its cells and the sides along the grid's
// edges it reaches; the same surface stockMesh draws there.
StockMesh stockTileMesh(const StockGrid& grid, const std::vector<float>& heights, const WorkFrame& frame,
                        const StockTiling& tiling, int tile, const std::vector<float>* part = nullptr,
                        double tolerance = 0.01, double thickest = 0.0,
                        const std::vector<unsigned char>* classes = nullptr);

// A lathe setup's turned stock (mitcad#1869): the `stock` of its
// `cam_simulate` (`{z, inner, outer}`: per node along the work Z the ring
// between two radii) revolved about the work Z in `segments` steps: the
// outside and the bore as bands between the nodes where a radius changes,
// and the ends of each stretch of material as rings. Plain shades.
StockMesh turnedStockMesh(const QJsonObject& stock, const WorkFrame& frame, int segments = 48);

// A mill-turn's stock cut in 3D (mitcad#2319): the `solid` of a lathe
// setup's `cam_simulate` (`mesh`: `vertices` x, y, z in the design and
// `triangles` three vertices each), each triangle with its own corners and
// its face's normal. Plain shades; empty when the mesh does not read.
StockMesh solidStockMesh(const QJsonObject& solid);

// The uncut stock (mitcad#2552): a setup's stock before any cut, drawn
// see-through round the part from its `work` (the `cam_setups` query, the
// stock CAM computes with), with or without toolpaths. A mill setup's
// box from `stock_min` to `stock_max` in its work frame (six faces, twelve
// edges), or its round bar in that box (`stock_bar`: the work `axis` it lies
// along, its `diameter` and `length`); a lathe setup's bar about the spindle axis (`turning`: the part's
// `stock_radius`, `stock_inner_radius` and `stock_face`, and `stock_back`)
// from its back to its face, a tube when it has a bore, with a circle at
// each end of the outside and of the bore. Its surface (plain shades, every
// triangle wound round its normal) and its edges as segments (six numbers
// each) in the design; `kinds` names each setup's stock ("box", "bar",
// "tube").
struct UncutStock {
  StockMesh surface;
  std::vector<float> edges;
  QStringList kinds;

  bool empty() const { return surface.empty(); }
  int edgeCount() const { return static_cast<int>(edges.size() / 6); }
  // Another setup's stock drawn with this one.
  void add(const UncutStock& other);
  // "CAM uncut stock: 2 setup(s): box, tube; 284 vertices, 268 triangles,
  // 140 edge(s)", "CAM uncut stock: none": the view's log line.
  QString log() const;
};
// One setup's stock; empty when its work is in error or has no stock.
UncutStock uncutStock(const QJsonObject& work, int segments = 64);
// The stock of every setup shown (`cam_setups`' entries whose `visible` is
// not false), in their order.
UncutStock uncutStockOfSetups(const QJsonArray& setups, int segments = 64);

// A setup's work zero to mark in the view: its work frame, the setup's id
// (0 for a new one, the setup panel's), and whether it is a lathe's (X and
// Z drawn, not Y).
struct WorkZero {
  WorkFrame frame;
  int setup = 0;
  bool lathe = false;
};
// The work zero of a setup's `work` (`cam_setups`, `cam_setup_work`): none
// for a setup in error.
std::optional<WorkZero> workZeroOf(const QJsonObject& work, int setup);
// "CAM work zeros: Setup 1 (lathe) at (0, 0, 10)" with each one (the
// setup panel's new setup "new setup"), "CAM work zeros: none".
QString workZerosLog(const std::vector<WorkZero>& zeros);

// The snapshots' places along a playback of `points` places: at most
// `count`, evenly apart, the last place always one; ascending, each once.
std::vector<int> framePlaces(int points, int count);

// The snapshot to show at a playback place: the last whose place is not
// after it; -1 (the stock before the cut) when there is none.
int frameAt(const std::vector<int>& places, int index);

// "CAM stock: Setup 1, 55 x 41 nodes, 60 snapshots": the log line when
// Simulate reads the stock.
QString stockLog(const QString& setup, const StockGrid& grid, int snapshots);

// "CAM stock compare: Setup 1: leftover 0, tolerance 0.05, left 1.23,
// gouge 0.3, over none, not judged 0 mm2, accuracy 0.065": for the log.
QString compareLog(const QString& setup, const QJsonObject& compare);

// "CAM remaining material: Setup 1: max 0.5, mean 0.12, gouge 0, beside 0,
// 3 place(s)": the material left (`remaining` of the query) for the log.
QString remainingLog(const QString& setup, const QJsonObject& remaining);

// The same in words, under Simulate's slider, in the design's length `unit`:
// "Material is left over the part: up to 0.5 mm, 0.12 mm on average.", the
// deepest cut into the part and what is left beside it. A text to read: each
// number and its unit are joined with a nonbreaking space (mitcad#6779,
// framework/LengthUnits.hpp).
QString remainingText(const QJsonObject& remaining, const QString& unit);

} // namespace mitcad::cam
