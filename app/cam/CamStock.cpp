// SPDX-License-Identifier: MIT
// The stock in Simulate: the height grid's runs, its surface and shades,
// the snapshots' places (mitcad#1013; CamStock.hpp).
#include "../framework/LengthUnits.hpp"
#include "../framework/Theme.hpp"
#include "CamStock.hpp"

#include <algorithm>
#include <atomic>
#include <numeric>
#include <thread>
#include <array>
#include <cmath>
#include <limits>
#include <optional>
#include <utility>

#include <QCoreApplication>
#include <QJsonValue>
#include <QStringList>

namespace mitcad::cam {
namespace {

// A node at the stock's bottom this close holds no material (mm).
constexpr double kEmpty = 1e-6;
// Two slopes across a node further apart than this (rise per run: about
// 45 degrees) are a step, not a smooth surface (S4c).
constexpr double kSmoothTurn = 1.0;
// A triangle rising more than this many of the grid's steps across it
// (about 76 degrees) is a wall: drawn with level normals of its own.
constexpr double kWallSteps = 4.0;
// A wall's direction at a node reads the heights this many nodes round it,
// weighted by exp(-d^2 / (2 * 1.5^2)) for d^2 = 0 .. 2 * 3^2 nodes squared
// (S4d); its normal is the mean of the directions kWallEven nodes round it
// that turn less than about 25 degrees from its own, so a wall at an angle
// to the grid shines evenly instead of showing the grid's steps as upright
// lines, and a corner stays a corner.
constexpr int kWallReach = 3;
constexpr int kWallEven = 4;
constexpr double kWallAlike = 0.9;
constexpr double kWallBlur = 1.5; // the weights' reach (nodes)
constexpr double kWallShort = 0.94;
constexpr double kCornerGives = 0.3;
constexpr std::array<double, 2 * kWallReach * kWallReach + 1> kWallWeights = [] {
  std::array<double, 2 * kWallReach * kWallReach + 1> w{};
  // (constexpr exp: a series, exact enough for weights.)
  for (std::size_t d = 0; d < w.size(); ++d) {
    const double x = -static_cast<double>(d) / (2.0 * 1.5 * 1.5);
    double term = 1.0;
    double sum = 1.0;
    for (int k = 1; k < 40; ++k) {
      term *= x / k;
      sum += term;
    }
    w[d] = sum;
  }
  return w;
}();

void push3(std::vector<float>& out, const Point3& p) {
  out.push_back(static_cast<float>(p[0]));
  out.push_back(static_cast<float>(p[1]));
  out.push_back(static_cast<float>(p[2]));
}

// Where a bell curve of width 1 has the share `p` of itself below (a known
// approximation, good to 0.0005).
double normalQuantile(double p) {
  const double t = std::sqrt(-2.0 * std::log(p < 0.5 ? p : 1.0 - p));
  const double z = t - (2.515517 + t * (0.802853 + t * 0.010328)) /
                           (1.0 + t * (1.432788 + t * (0.189269 + t * 0.001308)));
  return p < 0.5 ? -z : z;
}

Point3 unitOr(const Point3& v, const Point3& fallback) {
  const double l = std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
  if (!(l > 1e-12)) {
    return fallback;
  }
  return {v[0] / l, v[1] / l, v[2] / l};
}

} // namespace

StockGrid StockGrid::of(const QJsonObject& grid) {
  StockGrid out;
  const QJsonArray origin = grid.value(QStringLiteral("origin")).toArray();
  const QJsonArray step = grid.value(QStringLiteral("step")).toArray();
  if (origin.size() != 2 || step.size() != 2) {
    return out;
  }
  out.originX = origin.at(0).toDouble();
  out.originY = origin.at(1).toDouble();
  out.stepX = step.at(0).toDouble(1.0);
  out.stepY = step.at(1).toDouble(1.0);
  out.nx = grid.value(QStringLiteral("nx")).toInt();
  out.ny = grid.value(QStringLiteral("ny")).toInt();
  out.bottom = grid.value(QStringLiteral("bottom")).toDouble();
  out.top = grid.value(QStringLiteral("top")).toDouble();
  if (out.nx < 0 || out.ny < 0) {
    out.nx = 0;
    out.ny = 0;
  }
  return out;
}

bool applyRuns(const QJsonArray& runs, std::vector<float>& heights, double perMm) {
  if (runs.size() % 2 != 0) {
    return false;
  }
  std::size_t at = 0;
  for (qsizetype k = 0; k + 1 < runs.size(); k += 2) {
    const double height = runs.at(k).toDouble();
    const double count = runs.at(k + 1).toDouble();
    const std::size_t n = static_cast<std::size_t>(std::llround(std::abs(count)));
    if (at + n > heights.size()) {
      return false;
    }
    if (count > 0.0) {
      const float z = static_cast<float>(height / perMm);
      std::fill(heights.begin() + static_cast<std::ptrdiff_t>(at),
                heights.begin() + static_cast<std::ptrdiff_t>(at + n), z);
    }
    at += n;
  }
  return at == heights.size();
}

namespace {

// A colour in CIE L*a*b* (D65), where a distance is one the eye sees.
struct Lab {
  double l = 0.0;
  double a = 0.0;
  double b = 0.0;
};

Lab labOf(const QColor& color) {
  const auto linear = [](double c) { return c <= 0.04045 ? c / 12.92 : std::pow((c + 0.055) / 1.055, 2.4); };
  const double r = linear(color.redF());
  const double g = linear(color.greenF());
  const double b = linear(color.blueF());
  const auto f = [](double t) { return t > 216.0 / 24389.0 ? std::cbrt(t) : (24389.0 / 27.0 * t + 16.0) / 116.0; };
  const double x = f((0.4124564 * r + 0.3575761 * g + 0.1804375 * b) / 0.95047);
  const double y = f(0.2126729 * r + 0.7151522 * g + 0.0721750 * b);
  const double z = f((0.0193339 * r + 0.1191920 * g + 0.9503041 * b) / 1.08883);
  return {116.0 * y - 16.0, 500.0 * (x - y), 200.0 * (y - z)};
}

QColor colorOf(const Lab& lab) {
  const double fy = (lab.l + 16.0) / 116.0;
  const auto back = [](double t) {
    return t * t * t > 216.0 / 24389.0 ? t * t * t : (116.0 * t - 16.0) * 27.0 / 24389.0;
  };
  const double x = 0.95047 * back(fy + lab.a / 500.0);
  const double y = back(fy);
  const double z = 1.08883 * back(fy - lab.b / 200.0);
  const auto srgb = [](double c) {
    c = std::clamp(c, 0.0, 1.0);
    return static_cast<float>(c <= 0.0031308 ? 12.92 * c : 1.055 * std::pow(c, 1.0 / 2.4) - 0.055);
  };
  QColor color;
  color.setRgbF(srgb(3.2404542 * x - 1.5371385 * y - 0.4985314 * z),
                srgb(-0.9692660 * x + 1.8760108 * y + 0.0415560 * z),
                srgb(0.0556434 * x - 0.2040259 * y + 1.0572252 * z));
  return color;
}

double apart(const Lab& a, const Lab& b) { return std::hypot(a.l - b.l, a.a - b.a, a.b - b.b); }

// Black hides the shade that shows a pocket's steps, and white its
// highlights.
constexpr double kDarkest = 38.0;
constexpr double kLightest = 86.0;
// How far (L*a*b*) the stock keeps from a colour that says something.
constexpr double kApart = 12.0;

} // namespace

StockLook stockLookOf(const QJsonValue& material) {
  const QJsonObject given = material.toObject();
  const QJsonObject look = given.value(QStringLiteral("look")).toObject();
  const QJsonArray color = look.value(QStringLiteral("color")).toArray();
  StockLook made;
  if (color.size() != 3) {
    return made;
  }
  const auto part = [&color](int k) { return static_cast<float>(std::clamp(color.at(k).toDouble(), 0.0, 1.0)); };
  made.material = given.value(QStringLiteral("id")).toString();
  made.color.setRgbF(part(0), part(1), part(2));
  made.metalness = std::clamp(look.value(QStringLiteral("metalness")).toDouble(0.0), 0.0, 1.0);
  made.roughness = std::clamp(look.value(QStringLiteral("roughness")).toDouble(0.5), 0.0, 1.0);
  return made;
}

QColor stockLookColor(const StockLook& look, bool dark) {
  if (!look.color.isValid()) {
    return viewColor(ColorRole::CamStockAluminium, dark);
  }
  std::vector<Lab> marks;
  for (const ColorRole role :
       {ColorRole::CamLeftThin, ColorRole::CamLeftThick, ColorRole::CamGouge, ColorRole::CamCompareLeft,
        ColorRole::CamCompareOver, ColorRole::CamCompareGouge, ColorRole::CamCompareNotJudged, ColorRole::SectionCap}) {
    marks.push_back(labOf(viewColor(role, dark)));
  }
  // The material's own hue, at the lightness nearest to its own that is far
  // enough from every mark; where none is, at the one farthest from them.
  Lab own = labOf(look.color);
  own.l = std::clamp(own.l, kDarkest, kLightest);
  QColor best;
  double bestApart = -1.0;
  for (int step = 0; step <= static_cast<int>(kLightest - kDarkest); ++step) {
    for (const double sign : {1.0, -1.0}) {
      const double l = own.l + sign * step;
      if (l < kDarkest || l > kLightest) {
        continue;
      }
      const QColor color = colorOf({l, own.a, own.b});
      const Lab shown = labOf(color);
      double nearest = std::numeric_limits<double>::max();
      for (const Lab& mark : marks) {
        nearest = std::min(nearest, apart(shown, mark));
      }
      if (nearest >= kApart) {
        return color;
      }
      if (nearest > bestApart) {
        bestApart = nearest;
        best = color;
      }
    }
  }
  return best;
}

StockSurface stockSurface(const StockLook& look) {
  if (look.metalness >= 0.5) {
    return StockSurface::Metal;
  }
  return look.roughness >= 0.5 ? StockSurface::Matt : StockSurface::Smooth;
}

StockFinish stockFinish(const StockLook& look) {
  const double metal = look.metalness;
  const double smooth = 1.0 - look.roughness;
  // A metal bright and sharp in its highlights, a plastic softer, wood
  // matte (S6-4).
  return {metal * 0.85 + (1.0 - metal) * 0.6 * smooth, metal * (0.55 + 0.4 * smooth) + (1.0 - metal) * 0.75 * smooth};
}

QString stockLookName(const StockLook& look) {
  return look.color.isValid() ? QStringLiteral("%1 %2").arg(look.material, look.color.name())
                              : QStringLiteral("aluminium");
}

bool applyClassRuns(const QJsonArray& runs, std::vector<unsigned char>& classes) {
  if (runs.size() % 2 != 0) {
    return false;
  }
  std::size_t at = 0;
  for (qsizetype k = 0; k + 1 < runs.size(); k += 2) {
    const int value = runs.at(k).toInt();
    const double count = runs.at(k + 1).toDouble();
    const std::size_t n = static_cast<std::size_t>(std::llround(std::abs(count)));
    if (at + n > classes.size() || (count > 0.0 && (value < 0 || value >= kStockClasses))) {
      return false;
    }
    if (count > 0.0) {
      std::fill(classes.begin() + static_cast<std::ptrdiff_t>(at), classes.begin() + static_cast<std::ptrdiff_t>(at + n),
                static_cast<unsigned char>(value));
    }
    at += n;
  }
  return at == classes.size();
}

QString StockMesh::log() const {
  if (empty()) {
    return QStringLiteral("CAM stock overlay: none");
  }
  return QStringLiteral("CAM stock overlay: %1 vertices, %2 triangles, %3")
      .arg(vertices())
      .arg(triangleCount())
      .arg(compared    ? QStringLiteral("compared with the part")
           : remaining ? QStringLiteral("by the material left")
                       : QStringLiteral("plain"));
}

namespace {

// The surface of the cells [ci0, ci1) x [cj0, cj1) of the grid (a tile, or
// the whole grid): the nodes' top vertices in node order, the walls'
// vertices after them, the sides where the cells reach the grid's edges.
StockMesh stockCells(const StockGrid& grid, const std::vector<float>& heights, const WorkFrame& frame,
                     const std::vector<float>* part, double tolerance, double thickest,
                     const std::vector<unsigned char>* classes, int ci0, int ci1, int cj0, int cj1) {
  StockMesh mesh;
  if (!grid.valid() || heights.size() != grid.nodes() || grid.nx < 2 || grid.ny < 2) {
    return mesh;
  }
  const bool compared = classes != nullptr && classes->size() == heights.size();
  const bool shaded = !compared && part != nullptr && part->size() == heights.size();
  mesh.remaining = shaded;
  mesh.compared = compared;
  const int nx = grid.nx;
  const int ny = grid.ny;
  ci0 = std::clamp(ci0, 0, nx - 1);
  ci1 = std::clamp(ci1, ci0, nx - 1);
  cj0 = std::clamp(cj0, 0, ny - 1);
  cj1 = std::clamp(cj1, cj0, ny - 1);
  if (ci1 <= ci0 || cj1 <= cj0) {
    return mesh;
  }
  const auto index = [nx](int i, int j) { return static_cast<std::size_t>(j) * static_cast<std::size_t>(nx) + static_cast<std::size_t>(i); };
  const auto height = [&heights, &index, nx, ny](int i, int j) {
    return static_cast<double>(heights[index(std::clamp(i, 0, nx - 1), std::clamp(j, 0, ny - 1))]);
  };
  const double span = std::max(thickest - tolerance, 1e-9);
  // The shade of a node (CamStock.hpp).
  const auto shadeOf = [&](int i, int j) -> float {
    if (compared) {
      return static_cast<float>((*classes)[index(i, j)]);
    }
    if (!shaded) {
      return 0.0f;
    }
    const double z = height(i, j);
    const double over = static_cast<double>((*part)[index(i, j)]);
    const double left = z - std::max(over, grid.bottom);
    if (left > tolerance) {
      return static_cast<float>(std::clamp((left - tolerance) / span, 1e-3, 1.0));
    }
    if (over > grid.bottom + kEmpty) {
      // Against the lowest part round it: a node on a wall the tool runs
      // along is cut to the wall's foot, which is no gouge.
      double low = over;
      for (int jj = std::max(0, j - 1); jj <= std::min(ny - 1, j + 1); ++jj) {
        for (int ii = std::max(0, i - 1); ii <= std::min(nx - 1, i + 1); ++ii) {
          low = std::min(low, static_cast<double>((*part)[index(ii, jj)]));
        }
      }
      if (low - z > tolerance) {
        return -1.0f;
      }
    }
    return 0.0f;
  };
  const Point3 up = unitOr(frame.directionToModel({0.0, 0.0, 1.0}), {0.0, 0.0, 1.0});
  // A slope across a node from its two sides: their mean on a smooth
  // surface, the gentler side's at a step (the floor at a wall's foot and
  // the top at its edge stay level instead of leaning into the wall).
  const auto slope = [](double back, double ahead, bool hasBack, bool hasAhead) {
    if (!hasBack) {
      return hasAhead ? ahead : 0.0;
    }
    if (!hasAhead) {
      return back;
    }
    if (std::abs(back - ahead) <= kSmoothTurn) {
      return 0.5 * (back + ahead);
    }
    return std::abs(back) <= std::abs(ahead) ? back : ahead;
  };
  const auto topNormal = [&](int i, int j) {
    const double h = height(i, j);
    const double dx = slope((h - height(i - 1, j)) / grid.stepX, (height(i + 1, j) - h) / grid.stepX, i > 0, i + 1 < nx);
    const double dy = slope((h - height(i, j - 1)) / grid.stepY, (height(i, j + 1) - h) / grid.stepY, j > 0, j + 1 < ny);
    return unitOr(frame.directionToModel({-dx, -dy, 1.0}), up);
  };
  // A wall's normal at a node: level, away from the higher side, from the
  // heights round it weighted by their distance (a Gaussian over 7 x 7
  // nodes, S4d), so that it turns smoothly round a curved wall drawn on
  // the grid's steps instead of jumping from one step to the next.
  struct Direction {
    double x = 0.0;
    double y = 0.0;
    double length = -1.0; // not worked out yet
  };
  const int wide = ci1 - ci0 + 1 + 2 * kWallEven;
  std::vector<Direction> directions; // made when the first wall is met
  const auto direction = [&](int i, int j) -> const Direction& {
    Direction& d = directions[static_cast<std::size_t>(j - cj0 + kWallEven) * static_cast<std::size_t>(wide) +
                              static_cast<std::size_t>(i - ci0 + kWallEven)];
    if (d.length < 0.0) {
      for (int dj = -kWallReach; dj <= kWallReach; ++dj) {
        for (int di = -kWallReach; di <= kWallReach; ++di) {
          const double w = kWallWeights[static_cast<std::size_t>(di * di + dj * dj)];
          const double h = height(i + di, j + dj);
          d.x -= w * di * h;
          d.y -= w * dj * h;
        }
      }
      d.x /= grid.stepX;
      d.y /= grid.stepY;
      d.length = std::hypot(d.x, d.y);
    }
    return d;
  };
  const auto wallNormal = [&](int i, int j) {
    if (directions.empty()) {
      directions.resize(static_cast<std::size_t>(wide) * static_cast<std::size_t>(cj1 - cj0 + 1 + 2 * kWallEven));
    }
    const Direction own = direction(i, j);
    double x = 0.0;
    double y = 0.0;
    for (int dj = -kWallEven; dj <= kWallEven; ++dj) {
      for (int di = -kWallEven; di <= kWallEven; ++di) {
        const Direction& d = direction(i + di, j + dj);
        if (d.x * own.x + d.y * own.y >= kWallAlike * d.length * own.length) {
          x += d.x;
          y += d.y;
        }
      }
    }
    return unitOr(frame.directionToModel({x, y, 0.0}), topNormal(i, j));
  };

  // Steeper than this across a triangle it is a wall (mm).
  const double cliff = kWallSteps * std::max(grid.stepX, grid.stepY);
  const auto wallAcross = [&](const std::array<std::array<int, 2>, 3>& corners) {
    double low = height(corners[0][0], corners[0][1]);
    double high = low;
    for (const auto& c : corners) {
      low = std::min(low, height(c[0], c[1]));
      high = std::max(high, height(c[0], c[1]));
    }
    return high - low > cliff;
  };
  const auto empty = [&](int i, int j) { return height(i, j) <= grid.bottom + kEmpty; };

  // Where a node at a wall's top or foot is drawn (in the grid's steps from
  // the node): on the line the wall's edge runs along, from which nodes
  // round it stand above the wall's middle and which below, so an edge at
  // an angle to the grid is a line instead of the grid's steps. Less than a
  // step, for the eye only: heights, comparison and pointing read the nodes.
  struct Shift {
    float x = 0.0f;
    float y = 0.0f;
    bool known = false;
  };
  const int acrossNodes = ci1 - ci0 + 1;
  std::vector<Shift> shifts(static_cast<std::size_t>(acrossNodes) * static_cast<std::size_t>(cj1 - cj0 + 1));
  const auto shift = [&](int i, int j) -> const Shift& {
    Shift& out = shifts[static_cast<std::size_t>(j - cj0) * static_cast<std::size_t>(acrossNodes) +
                        static_cast<std::size_t>(i - ci0)];
    if (out.known) {
      return out;
    }
    out.known = true;
    const double h = height(i, j);
    double low = h;
    double high = h;
    for (int dj = -1; dj <= 1; ++dj) {
      for (int di = -1; di <= 1; ++di) {
        low = std::min(low, height(i + di, j + dj));
        high = std::max(high, height(i + di, j + dj));
      }
    }
    const bool top = h - low > cliff;
    const bool foot = high - h > cliff;
    if (top == foot) {
      return out; // no wall here, or its middle
    }
    const double middle = 0.5 * (h + (top ? low : high));
    double above = 0.0;
    double all = 0.0;
    double gx = 0.0;
    double gy = 0.0;
    for (int dj = -kWallReach; dj <= kWallReach; ++dj) {
      for (int di = -kWallReach; di <= kWallReach; ++di) {
        const double w = kWallWeights[static_cast<std::size_t>(di * di + dj * dj)];
        all += w;
        if (height(i + di, j + dj) > middle) {
          above += w;
          gx += w * di;
          gy += w * dj;
        }
      }
    }
    const double length = std::hypot(gx, gy);
    if (!(length > 0.0)) {
      return out;
    }
    // How far inside the higher side the node is, from the share of its
    // surroundings that is higher: a straight edge's, blurred.
    const double share = std::clamp(above / all, 0.02, 0.98);
    const double inside = kWallBlur * normalQuantile(share);
    // Not all the way: a wall's top and foot do not pass each other. In a
    // corner, which the line cuts a little, a node gives way to it.
    const double move = kWallShort * (top ? -std::clamp(inside, -kCornerGives, 1.0) : std::clamp(-inside, -kCornerGives, 1.0));
    out.x = i > 0 && i + 1 < nx ? static_cast<float>(move * gx / length) : 0.0f;
    out.y = j > 0 && j + 1 < ny ? static_cast<float>(move * gy / length) : 0.0f;
    return out;
  };
  const auto offGrid = [&](int i, int j) {
    const Shift& s = shift(i, j);
    return s.x != 0.0f || s.y != 0.0f;
  };
  const auto drawn = [&](int i, int j, double z) -> Point3 {
    const Shift& s = shift(i, j);
    return {grid.originX + grid.stepX * (i + static_cast<double>(s.x)),
            grid.originY + grid.stepY * (j + static_cast<double>(s.y)), z};
  };
  // A cell's two triangles, counter-clockwise seen from above, split along
  // the diagonal whose ends are nearer in height: the triangles follow a
  // wall or a ridge instead of cutting across it.
  const auto cellTriangles = [&](int i, int j) {
    const std::array<int, 2> a{i, j};
    const std::array<int, 2> b{i + 1, j};
    const std::array<int, 2> c{i + 1, j + 1};
    const std::array<int, 2> d{i, j + 1};
    if (std::abs(height(i, j) - height(i + 1, j + 1)) <= std::abs(height(i + 1, j) - height(i, j + 1))) {
      return std::array<std::array<std::array<int, 2>, 3>, 2>{{{a, b, c}, {a, c, d}}};
    }
    return std::array<std::array<std::array<int, 2>, 3>, 2>{{{a, b, d}, {b, c, d}}};
  };

  // Flat areas (S4d): cells whose four nodes are at one height, level
  // (their normals straight up) and of one shade are drawn as rectangles
  // as large as they go, two triangles each, instead of two per cell. A
  // rectangle's edges pass through the nodes of the cells beside it at
  // the same height, so the surface stays closed and looks the same.
  const int across = ci1 - ci0 + 1;
  const int down = cj1 - cj0 + 1;
  const auto local = [ci0, cj0, across](int i, int j) { return (j - cj0) * across + (i - ci0); };
  const auto level = [&](int i, int j) {
    const double h = height(i, j);
    // Exactly level: the same height on every side the normal reads.
    return (i == 0 || height(i - 1, j) == h) && (i + 1 >= nx || height(i + 1, j) == h) &&
           (j == 0 || height(i, j - 1) == h) && (j + 1 >= ny || height(i, j + 1) == h);
  };
  const int cellsAcross = ci1 - ci0;
  const int cellsDown = cj1 - cj0;
  // Per cell: 1 flat, 0 drawn as two triangles, -1 empty (not drawn).
  std::vector<signed char> kind(static_cast<std::size_t>(cellsAcross) * static_cast<std::size_t>(cellsDown), 0);
  std::vector<float> cellShade(kind.size(), 0.0f);
  std::vector<char> nodeLevel(static_cast<std::size_t>(across) * static_cast<std::size_t>(down), 0);
  std::vector<float> nodeShade(nodeLevel.size(), 0.0f);
  for (int j = cj0; j <= cj1; ++j) {
    for (int i = ci0; i <= ci1; ++i) {
      nodeLevel[static_cast<std::size_t>(local(i, j))] = level(i, j) ? 1 : 0;
      nodeShade[static_cast<std::size_t>(local(i, j))] = shadeOf(i, j);
    }
  }
  const auto cellAt = [ci0, cj0, cellsAcross](int i, int j) {
    return static_cast<std::size_t>(j - cj0) * static_cast<std::size_t>(cellsAcross) + static_cast<std::size_t>(i - ci0);
  };
  for (int j = cj0; j < cj1; ++j) {
    for (int i = ci0; i < ci1; ++i) {
      const std::size_t c = cellAt(i, j);
      if (empty(i, j) && empty(i + 1, j) && empty(i, j + 1) && empty(i + 1, j + 1)) {
        kind[c] = -1;
        continue;
      }
      const double h = height(i, j);
      const float shade = nodeShade[static_cast<std::size_t>(local(i, j))];
      bool flat = true;
      for (const auto& [ii, jj] : {std::pair{i, j}, std::pair{i + 1, j}, std::pair{i, j + 1}, std::pair{i + 1, j + 1}}) {
        const auto n = static_cast<std::size_t>(local(ii, jj));
        flat = flat && height(ii, jj) == h && nodeLevel[n] != 0 && nodeShade[n] == shade && !offGrid(ii, jj);
      }
      kind[c] = flat ? 1 : 0;
      cellShade[c] = shade;
    }
  }
  // The rectangles, greedily: as far across as the flat cells of one
  // height and shade go, then down while the whole row does.
  struct Rect {
    int i0, j0, i1, j1;
  };
  const auto grow = [&](int i, int j, std::vector<char>& taken, const auto& same) {
    int i1 = i + 1;
    while (i1 < ci1 && same(i1, j)) {
      ++i1;
    }
    int j1 = j + 1;
    while (j1 < cj1) {
      bool row = true;
      for (int ii = i; ii < i1 && row; ++ii) {
        row = same(ii, j1);
      }
      if (!row) {
        break;
      }
      ++j1;
    }
    for (int jj = j; jj < j1; ++jj) {
      for (int ii = i; ii < i1; ++ii) {
        taken[cellAt(ii, jj)] = 1;
      }
    }
    return Rect{i, j, i1, j1};
  };
  std::vector<Rect> rects;
  std::vector<char> taken(kind.size(), 0);
  for (int j = cj0; j < cj1; ++j) {
    for (int i = ci0; i < ci1; ++i) {
      const std::size_t c = cellAt(i, j);
      if (kind[c] != 1 || taken[c] != 0) {
        continue;
      }
      const double h = height(i, j);
      const float shade = cellShade[c];
      const auto same = [&](int ii, int jj) {
        const std::size_t k = cellAt(ii, jj);
        return kind[k] == 1 && taken[k] == 0 && height(ii, jj) == h && cellShade[k] == shade;
      };
      rects.push_back(grow(i, j, taken, same));
    }
  }

  // The top: a vertex per node a triangle uses, in node order.
  std::vector<int> top(nodeLevel.size(), -1);
  const auto use = [&](int i, int j) { top[static_cast<std::size_t>(local(i, j))] = 0; };
  // The nodes any triangle has a corner at (a wall's too).
  std::vector<char> cornered(nodeLevel.size(), 0);
  for (const Rect& r : rects) {
    for (const auto& [i, j] : {std::pair{r.i0, r.j0}, std::pair{r.i1, r.j0}, std::pair{r.i1, r.j1}, std::pair{r.i0, r.j1}}) {
      use(i, j);
      cornered[static_cast<std::size_t>(local(i, j))] = 1;
    }
  }
  for (int j = cj0; j < cj1; ++j) {
    for (int i = ci0; i < ci1; ++i) {
      if (kind[cellAt(i, j)] != 0) {
        continue;
      }
      for (const auto& t : cellTriangles(i, j)) {
        const bool wall = wallAcross(t);
        for (const auto& c : t) {
          cornered[static_cast<std::size_t>(local(c[0], c[1]))] = 1;
          if (!wall) {
            use(c[0], c[1]);
          }
        }
      }
    }
  }
  // A rectangle's outline: its corners and every node on its edges where
  // a triangle beside it has a corner, or on the tile's edge (the tile
  // beside may), counter-clockwise seen from above. A rectangle with
  // more than its corners is a fan round its middle: no edge passes by a
  // corner of another triangle, which the view could leave a speck of
  // light through.
  const auto outline = [&](const Rect& r) {
    std::vector<std::array<int, 2>> out;
    const auto take = [&](int i, int j) {
      const bool corner = (i == r.i0 || i == r.i1) && (j == r.j0 || j == r.j1);
      if (corner || cornered[static_cast<std::size_t>(local(i, j))] != 0 || i == ci0 || i == ci1 || j == cj0 ||
          j == cj1) {
        out.push_back({i, j});
      }
    };
    for (int i = r.i0; i < r.i1; ++i) {
      take(i, r.j0);
    }
    for (int j = r.j0; j < r.j1; ++j) {
      take(r.i1, j);
    }
    for (int i = r.i1; i > r.i0; --i) {
      take(i, r.j1);
    }
    for (int j = r.j1; j > r.j0; --j) {
      take(r.i0, j);
    }
    return out;
  };
  std::vector<std::vector<std::array<int, 2>>> outlines;
  outlines.reserve(rects.size());
  for (const Rect& r : rects) {
    outlines.push_back(outline(r));
    for (const auto& c : outlines.back()) {
      use(c[0], c[1]);
    }
  }
  for (int j = cj0; j <= cj1; ++j) {
    for (int i = ci0; i <= ci1; ++i) {
      int& v = top[static_cast<std::size_t>(local(i, j))];
      if (v < 0) {
        continue;
      }
      v = mesh.vertices();
      push3(mesh.points, frame.toModel(drawn(i, j, height(i, j))));
      push3(mesh.normals, topNormal(i, j));
      mesh.shades.push_back(nodeShade[static_cast<std::size_t>(local(i, j))]);
    }
  }
  const auto topVertex = [&](int i, int j) { return top[static_cast<std::size_t>(local(i, j))]; };
  // Compared (S6): a wall is the side of the column above its foot, so
  // its vertices take the class of the highest node round them.
  const auto wallClass = [&](int i, int j) -> float {
    int hi = i;
    int hj = j;
    for (int jj = std::max(0, j - 1); jj <= std::min(ny - 1, j + 1); ++jj) {
      for (int ii = std::max(0, i - 1); ii <= std::min(nx - 1, i + 1); ++ii) {
        if (height(ii, jj) > height(hi, hj)) {
          hi = ii;
          hj = jj;
        }
      }
    }
    return shadeOf(hi, hj);
  };
  // A wall's vertex of a node, made the first time a wall needs it and
  // shared by the wall's triangles beside it.
  std::vector<int> walls(static_cast<std::size_t>(across) * static_cast<std::size_t>(down), -1);
  const auto wallVertex = [&](int i, int j) {
    int& v = walls[static_cast<std::size_t>(local(i, j))];
    if (v < 0) {
      v = mesh.vertices();
      push3(mesh.points, frame.toModel(drawn(i, j, height(i, j))));
      push3(mesh.normals, wallNormal(i, j));
      mesh.shades.push_back(compared ? wallClass(i, j) : nodeShade[static_cast<std::size_t>(local(i, j))]);
    }
    return v;
  };
  for (std::size_t k = 0; k < rects.size(); ++k) {
    const Rect& r = rects[k];
    const std::vector<std::array<int, 2>>& around = outlines[k];
    if (around.size() == 4) {
      const int a = topVertex(r.i0, r.j0);
      const int b = topVertex(r.i1, r.j0);
      const int c = topVertex(r.i1, r.j1);
      const int d = topVertex(r.i0, r.j1);
      mesh.triangles.insert(mesh.triangles.end(), {a, b, c, a, c, d});
      continue;
    }
    // The middle: at the rectangle's height, level, of its shade.
    const int middle = mesh.vertices();
    const double mi = 0.5 * (r.i0 + r.i1);
    const double mj = 0.5 * (r.j0 + r.j1);
    push3(mesh.points, frame.toModel({grid.originX + grid.stepX * mi, grid.originY + grid.stepY * mj, height(r.i0, r.j0)}));
    push3(mesh.normals, up);
    mesh.shades.push_back(nodeShade[static_cast<std::size_t>(local(r.i0, r.j0))]);
    for (std::size_t e = 0; e < around.size(); ++e) {
      const auto& p = around[e];
      const auto& q = around[(e + 1) % around.size()];
      mesh.triangles.insert(mesh.triangles.end(), {middle, topVertex(p[0], p[1]), topVertex(q[0], q[1])});
    }
  }
  for (int j = cj0; j < cj1; ++j) {
    for (int i = ci0; i < ci1; ++i) {
      if (kind[cellAt(i, j)] != 0) {
        continue;
      }
      for (const auto& t : cellTriangles(i, j)) {
        if (!wallAcross(t)) {
          for (const auto& c : t) {
            mesh.triangles.push_back(topVertex(c[0], c[1]));
          }
          continue;
        }
        // A wall's triangle faces the way its normals do (S4d): on a
        // wall drawn on the grid's steps about half of them are wound
        // facing in, and the view lights a triangle seen from its back
        // with its normals turned round: dark streaks down a curved wall.
        std::array<int, 3> v{wallVertex(t[0][0], t[0][1]), wallVertex(t[1][0], t[1][1]),
                             wallVertex(t[2][0], t[2][1])};
        const auto at = [&mesh](int k, int axis) { return static_cast<double>(mesh.points[static_cast<std::size_t>(k) * 3 + static_cast<std::size_t>(axis)]); };
        const auto normal = [&mesh](int k, int axis) { return static_cast<double>(mesh.normals[static_cast<std::size_t>(k) * 3 + static_cast<std::size_t>(axis)]); };
        double facing = 0.0;
        for (int axis = 0; axis < 3; ++axis) {
          const int a1 = (axis + 1) % 3;
          const int a2 = (axis + 2) % 3;
          const double cross = (at(v[1], a1) - at(v[0], a1)) * (at(v[2], a2) - at(v[0], a2)) -
                               (at(v[1], a2) - at(v[0], a2)) * (at(v[2], a1) - at(v[0], a1));
          facing += cross * (normal(v[0], axis) + normal(v[1], axis) + normal(v[2], axis));
        }
        if (facing < 0.0) {
          std::swap(v[1], v[2]);
        }
        mesh.triangles.insert(mesh.triangles.end(), v.begin(), v.end());
      }
    }
  }

  // The sides: along each edge of the grid, from the top down to the
  // bottom, facing out.
  const auto side = [&](int ia, int ja, int ib, int jb, const Point3& outward) {
    if (empty(ia, ja) && empty(ib, jb)) {
      return;
    }
    const Point3 normal = unitOr(frame.directionToModel(outward), up);
    const int first = mesh.vertices();
    const std::array<std::array<int, 2>, 2> nodes{{{ia, ja}, {ib, jb}}};
    for (const auto& node : nodes) {
      push3(mesh.points, frame.toModel(drawn(node[0], node[1], height(node[0], node[1]))));
      push3(mesh.points, frame.toModel(drawn(node[0], node[1], grid.bottom)));
      for (int k = 0; k < 2; ++k) {
        push3(mesh.normals, normal);
        mesh.shades.push_back(shadeOf(node[0], node[1]));
      }
    }
    // first: a's top, +1 a's foot, +2 b's top, +3 b's foot.
    mesh.triangles.insert(mesh.triangles.end(), {first, first + 1, first + 3, first, first + 3, first + 2});
  };
  for (int i = ci0; i < ci1; ++i) {
    if (cj0 == 0) {
      side(i, 0, i + 1, 0, {0.0, -1.0, 0.0});
    }
    if (cj1 == ny - 1) {
      side(i + 1, ny - 1, i, ny - 1, {0.0, 1.0, 0.0});
    }
  }
  for (int j = cj0; j < cj1; ++j) {
    if (ci0 == 0) {
      side(0, j + 1, 0, j, {-1.0, 0.0, 0.0});
    }
    if (ci1 == nx - 1) {
      side(nx - 1, j, nx - 1, j + 1, {1.0, 0.0, 0.0});
    }
  }

  // The underside: every cell not cut through, facing down, as large
  // rectangles, in the stock's own finish (the comparison looks from
  // above). Without it the stock seen from below is an empty shell.
  const Point3 underneath{-up[0], -up[1], -up[2]};
  std::vector<char> under(kind.size(), 0);
  for (int j = cj0; j < cj1; ++j) {
    for (int i = ci0; i < ci1; ++i) {
      const auto solid = [&](int ii, int jj) {
        const std::size_t k = cellAt(ii, jj);
        return kind[k] >= 0 && under[k] == 0;
      };
      if (!solid(i, j)) {
        continue;
      }
      // A cell at a wall's edge, whose nodes are drawn off the grid, is one
      // of its own.
      const auto moved = [&](int ii, int jj) {
        return offGrid(ii, jj) || offGrid(ii + 1, jj) || offGrid(ii, jj + 1) || offGrid(ii + 1, jj + 1);
      };
      Rect r{i, j, i + 1, j + 1};
      if (moved(i, j)) {
        under[cellAt(i, j)] = 1;
      } else {
        r = grow(i, j, under, [&](int ii, int jj) { return solid(ii, jj) && !moved(ii, jj); });
      }
      const int first = mesh.vertices();
      for (const auto& [ii, jj] : {std::pair{r.i0, r.j0}, std::pair{r.i0, r.j1}, std::pair{r.i1, r.j1}, std::pair{r.i1, r.j0}}) {
        push3(mesh.points, frame.toModel(drawn(ii, jj, grid.bottom)));
        push3(mesh.normals, underneath);
        mesh.shades.push_back(0.0f);
      }
      mesh.triangles.insert(mesh.triangles.end(), {first, first + 1, first + 2, first, first + 2, first + 3});
    }
  }
  return mesh;
}

} // namespace

StockMesh stockMesh(const StockGrid& grid, const std::vector<float>& heights, const WorkFrame& frame,
                    const std::vector<float>* part, double tolerance, double thickest,
                    const std::vector<unsigned char>* classes) {
  return stockCells(grid, heights, frame, part, tolerance, thickest, classes, 0, grid.nx - 1, 0, grid.ny - 1);
}

std::optional<Point3> stockHit(const StockGrid& grid, const std::vector<float>& heights, const Point3& origin,
                               const Point3& direction) {
  if (!grid.valid() || heights.size() != grid.nodes() || grid.nx < 2 || grid.ny < 2) {
    return std::nullopt;
  }
  const double length = std::sqrt(direction[0] * direction[0] + direction[1] * direction[1] + direction[2] * direction[2]);
  if (!(length > 0.0)) {
    return std::nullopt;
  }
  const Point3 d{direction[0] / length, direction[1] / length, direction[2] / length};
  double top = grid.bottom;
  for (const float h : heights) {
    top = std::max(top, static_cast<double>(h));
  }
  // The ray within the stock's box (slabs).
  const Point3 lo{grid.originX, grid.originY, grid.bottom};
  const Point3 hi{grid.originX + grid.stepX * (grid.nx - 1), grid.originY + grid.stepY * (grid.ny - 1), top};
  double enter = 0.0;
  double leave = std::numeric_limits<double>::infinity();
  for (std::size_t k = 0; k < 3; ++k) {
    if (std::abs(d[k]) < 1e-12) {
      if (origin[k] < lo[k] || origin[k] > hi[k]) {
        return std::nullopt;
      }
      continue;
    }
    double a = (lo[k] - origin[k]) / d[k];
    double b = (hi[k] - origin[k]) / d[k];
    if (a > b) {
      std::swap(a, b);
    }
    enter = std::max(enter, a);
    leave = std::min(leave, b);
  }
  if (!(enter <= leave)) {
    return std::nullopt;
  }
  const auto at = [&](double t) -> Point3 { return {origin[0] + d[0] * t, origin[1] + d[1] * t, origin[2] + d[2] * t}; };
  // The stock's top between the nodes, bilinear.
  const auto surface = [&](const Point3& p) {
    const double fx = std::clamp((p[0] - grid.originX) / grid.stepX, 0.0, static_cast<double>(grid.nx - 1));
    const double fy = std::clamp((p[1] - grid.originY) / grid.stepY, 0.0, static_cast<double>(grid.ny - 1));
    const int i = std::min(static_cast<int>(fx), grid.nx - 2);
    const int j = std::min(static_cast<int>(fy), grid.ny - 2);
    const double u = fx - i;
    const double v = fy - j;
    const auto h = [&](int ii, int jj) {
      return static_cast<double>(heights[static_cast<std::size_t>(jj) * static_cast<std::size_t>(grid.nx) +
                                         static_cast<std::size_t>(ii)]);
    };
    return (1 - u) * (1 - v) * h(i, j) + u * (1 - v) * h(i + 1, j) + (1 - u) * v * h(i, j + 1) + u * v * h(i + 1, j + 1);
  };
  const auto below = [&](double t) {
    const Point3 p = at(t);
    return p[2] <= surface(p);
  };
  if (below(enter)) {
    // Into a side of the stock (or from inside it).
    return at(enter);
  }
  const double step = 0.5 * std::min(grid.stepX, grid.stepY);
  double before = enter;
  for (double t = enter + step;; t += step) {
    const double now = std::min(t, leave);
    if (below(now)) {
      double a = before;
      double b = now;
      for (int k = 0; k < 40 && b - a > 0.01 * step; ++k) {
        const double m = 0.5 * (a + b);
        (below(m) ? b : a) = m;
      }
      return at(b);
    }
    if (now >= leave) {
      return std::nullopt;
    }
    before = now;
  }
}

StockTiling StockTiling::of(const StockGrid& grid, int size) {
  StockTiling out;
  if (!grid.valid() || grid.nx < 2 || grid.ny < 2 || size < 1) {
    return out;
  }
  out.nx = grid.nx;
  out.ny = grid.ny;
  out.size = size;
  out.across = (grid.nx - 1 + size - 1) / size;
  out.down = (grid.ny - 1 + size - 1) / size;
  return out;
}

void StockTiling::touch(std::size_t first, std::size_t last, std::vector<char>& dirty) const {
  if (count() == 0 || last <= first) {
    return;
  }
  dirty.resize(static_cast<std::size_t>(count()), 0);
  const auto row = static_cast<std::size_t>(nx);
  const int j0 = static_cast<int>(first / row);
  const int j1 = static_cast<int>((last - 1) / row);
  const int i0 = j0 == j1 ? static_cast<int>(first % row) : 0;
  const int i1 = j0 == j1 ? static_cast<int>((last - 1) % row) : nx - 1;
  // A node's height turns its neighbours' normals too, a wall's as far as
  // they read: the cells round them are drawn again.
  constexpr int reach = kWallReach + kWallEven;
  const int ci0 = std::max(0, i0 - reach - 1);
  const int ci1 = std::min(nx - 2, i1 + reach);
  const int cj0 = std::max(0, j0 - reach - 1);
  const int cj1 = std::min(ny - 2, j1 + reach);
  for (int tj = cj0 / size; tj <= cj1 / size; ++tj) {
    for (int ti = ci0 / size; ti <= ci1 / size; ++ti) {
      dirty[static_cast<std::size_t>(tj * across + ti)] = 1;
    }
  }
}

std::vector<int> changedTiles(const QJsonArray& runs, const StockTiling& tiling) {
  std::vector<char> dirty(static_cast<std::size_t>(tiling.count()), 0);
  std::size_t at = 0;
  for (qsizetype k = 0; k + 1 < runs.size(); k += 2) {
    const double count = runs.at(k + 1).toDouble();
    const auto n = static_cast<std::size_t>(std::llround(std::abs(count)));
    if (count > 0.0) {
      tiling.touch(at, at + n, dirty);
    }
    at += n;
  }
  std::vector<int> out;
  for (std::size_t t = 0; t < dirty.size(); ++t) {
    if (dirty[t] != 0) {
      out.push_back(static_cast<int>(t));
    }
  }
  return out;
}

StockMesh stockTileMesh(const StockGrid& grid, const std::vector<float>& heights, const WorkFrame& frame,
                        const StockTiling& tiling, int tile, const std::vector<float>* part, double tolerance,
                        double thickest, const std::vector<unsigned char>* classes) {
  if (tile < 0 || tile >= tiling.count()) {
    return {};
  }
  const int ci0 = (tile % tiling.across) * tiling.size;
  const int cj0 = (tile / tiling.across) * tiling.size;
  return stockCells(grid, heights, frame, part, tolerance, thickest, classes, ci0,
                    std::min(ci0 + tiling.size, grid.nx - 1),
                    cj0, std::min(cj0 + tiling.size, grid.ny - 1));
}

std::vector<StockMesh> stockTileMeshes(const StockGrid& grid, const std::vector<float>& heights,
                                       const WorkFrame& frame, const StockTiling& tiling,
                                       const std::vector<int>& tiles, const std::vector<float>* part,
                                       double tolerance, double thickest,
                                       const std::vector<unsigned char>* classes) {
  std::vector<int> wanted = tiles;
  if (wanted.empty()) {
    wanted.resize(static_cast<std::size_t>(std::max(0, tiling.count())));
    std::iota(wanted.begin(), wanted.end(), 0);
  }
  std::vector<StockMesh> out(wanted.size());
  // Each worker takes the next tile not yet taken; the heights are only
  // read meanwhile.
  std::atomic<std::size_t> next{0};
  const auto work = [&] {
    for (std::size_t k = next++; k < wanted.size(); k = next++) {
      out[k] = stockTileMesh(grid, heights, frame, tiling, wanted[k], part, tolerance, thickest, classes);
    }
  };
  const std::size_t cores = std::max(1u, std::thread::hardware_concurrency());
  const std::size_t helpers = std::min(cores, wanted.size()) - (wanted.empty() ? 0 : 1);
  std::vector<std::thread> threads;
  threads.reserve(helpers);
  for (std::size_t t = 0; t < helpers; ++t) {
    threads.emplace_back(work);
  }
  work();
  for (std::thread& thread : threads) {
    thread.join();
  }
  return out;
}

StockMesh turnedStockMesh(const QJsonObject& stock, const WorkFrame& frame, int segments) {
  StockMesh mesh;
  const QJsonArray zs = stock.value(QStringLiteral("z")).toArray();
  const QJsonArray inners = stock.value(QStringLiteral("inner")).toArray();
  const QJsonArray outers = stock.value(QStringLiteral("outer")).toArray();
  const qsizetype n = zs.size();
  if (n < 2 || inners.size() != n || outers.size() != n || segments < 3) {
    return mesh;
  }
  const auto z = [&zs](qsizetype i) { return zs.at(i).toDouble(); };
  const auto in = [&inners](qsizetype i) { return std::max(0.0, inners.at(i).toDouble()); };
  const auto out = [&outers](qsizetype i) { return outers.at(i).toDouble(); };
  const auto solid = [&](qsizetype i) { return out(i) > in(i) + kEmpty; };
  // The nodes where a radius changes (and the ends): the bands run
  // between them.
  std::vector<qsizetype> kept;
  for (qsizetype i = 0; i < n; ++i) {
    const bool same = i > 0 && i + 1 < n && solid(i - 1) == solid(i) && solid(i + 1) == solid(i) &&
                      std::abs(out(i - 1) - out(i)) < 1e-6 && std::abs(out(i + 1) - out(i)) < 1e-6 &&
                      std::abs(in(i - 1) - in(i)) < 1e-6 && std::abs(in(i + 1) - in(i)) < 1e-6;
    if (!same) {
      kept.push_back(i);
    }
  }
  const Point3 axis = unitOr(frame.directionToModel({0.0, 0.0, 1.0}), {0.0, 0.0, 1.0});
  const auto at = [&frame](double r, double angle, double h) {
    return frame.toModel({r * std::cos(angle), r * std::sin(angle), h});
  };
  const double step = 2.0 * 3.14159265358979323846 / segments;
  // A band of the surface of revolution from (ra, za) to (rb, zb), its
  // normal out from the axis (`sign` +1) or towards it (-1).
  const auto band = [&](double ra, double za, double rb, double zb, double sign) {
    if (ra < kEmpty && rb < kEmpty) {
      return;
    }
    const int first = mesh.vertices();
    const double dz = zb - za;
    const double dr = rb - ra;
    for (int k = 0; k <= segments; ++k) {
      const double angle = step * k;
      const Point3 radial{std::cos(angle), std::sin(angle), 0.0};
      // Perpendicular to the band in its plane through the axis.
      const Point3 normal{sign * radial[0] * dz, sign * radial[1] * dz, -sign * dr};
      for (const auto& [r, h] : {std::pair<double, double>{ra, za}, std::pair<double, double>{rb, zb}}) {
        push3(mesh.points, at(r, angle, h));
        push3(mesh.normals, unitOr(frame.directionToModel(normal), axis));
        mesh.shades.push_back(0.0f);
      }
    }
    for (int k = 0; k < segments; ++k) {
      const int a = first + 2 * k;
      // Wound round the normal: (a, a + 2, a + 3) turns about the outward
      // one, the bore's (towards the axis) the other way.
      if (sign > 0.0) {
        mesh.triangles.insert(mesh.triangles.end(), {a, a + 2, a + 3, a, a + 3, a + 1});
      } else {
        mesh.triangles.insert(mesh.triangles.end(), {a, a + 3, a + 2, a, a + 1, a + 3});
      }
    }
  };
  // A flat ring at `h` from `r0` to `r1`, facing along the axis (`sign`).
  const auto ring = [&](double h, double r0, double r1, double sign) {
    if (r1 - r0 < kEmpty) {
      return;
    }
    const int first = mesh.vertices();
    const Point3 normal = unitOr(frame.directionToModel({0.0, 0.0, sign}), axis);
    for (int k = 0; k <= segments; ++k) {
      for (const double r : {r0, r1}) {
        push3(mesh.points, at(r, step * k, h));
        push3(mesh.normals, normal);
        mesh.shades.push_back(0.0f);
      }
    }
    for (int k = 0; k < segments; ++k) {
      const int a = first + 2 * k;
      // Wound round the normal: (a, a + 1, a + 3) turns about the work +Z.
      if (sign > 0.0) {
        mesh.triangles.insert(mesh.triangles.end(), {a, a + 1, a + 3, a, a + 3, a + 2});
      } else {
        mesh.triangles.insert(mesh.triangles.end(), {a, a + 3, a + 1, a, a + 2, a + 3});
      }
    }
  };
  for (std::size_t k = 0; k < kept.size(); ++k) {
    const qsizetype i = kept[k];
    if (!solid(i)) {
      continue;
    }
    // Where material starts or ends along Z: a ring.
    const bool startsHere = k == 0 || !solid(kept[k - 1]);
    const bool endsHere = k + 1 == kept.size() || !solid(kept[k + 1]);
    if (startsHere) {
      ring(z(i), in(i), out(i), -1.0);
    }
    if (endsHere) {
      ring(z(i), in(i), out(i), 1.0);
      continue;
    }
    const qsizetype j = kept[k + 1];
    band(out(i), z(i), out(j), z(j), 1.0);
    band(in(i), z(i), in(j), z(j), -1.0);
  }
  return mesh;
}

std::optional<WorkZero> workZeroOf(const QJsonObject& work, int setup) {
  if (work.contains(QStringLiteral("error"))) {
    return std::nullopt;
  }
  const WorkFrame frame = WorkFrame::of(work);
  if (!frame.valid) {
    return std::nullopt;
  }
  return WorkZero{frame, setup, work.contains(QStringLiteral("turning"))};
}

QString workZerosLog(const std::vector<WorkZero>& zeros) {
  if (zeros.empty()) {
    return QStringLiteral("CAM work zeros: none");
  }
  QStringList each;
  for (const WorkZero& zero : zeros) {
    const auto n = [](double v) { return QString::number(std::abs(v) < 5e-7 ? 0.0 : v, 'g', 6); };
    // The setup panel's new setup has no id yet.
    const QString setup = zero.setup > 0 ? QStringLiteral("Setup %1").arg(zero.setup) : QStringLiteral("new setup");
    each << QStringLiteral("%1%2 at (%3, %4, %5)")
                .arg(setup, zero.lathe ? QStringLiteral(" (lathe)") : QString(), n(zero.frame.origin[0]),
                     n(zero.frame.origin[1]), n(zero.frame.origin[2]));
  }
  return QStringLiteral("CAM work zeros: %1").arg(each.join(QStringLiteral(", ")));
}

std::vector<int> framePlaces(int points, int count) {
  std::vector<int> out;
  if (points <= 0 || count <= 0) {
    return out;
  }
  const int n = std::min(points, count);
  for (int k = 1; k <= n; ++k) {
    // The k-th of n evenly to the last place.
    const long long place = (static_cast<long long>(k) * (points - 1) + n / 2) / n;
    const int at = static_cast<int>(place);
    if (out.empty() || out.back() < at) {
      out.push_back(at);
    }
  }
  if (out.empty() || out.back() != points - 1) {
    out.push_back(points - 1);
  }
  return out;
}

int frameAt(const std::vector<int>& places, int index) {
  const auto after = std::upper_bound(places.begin(), places.end(), index);
  return static_cast<int>(after - places.begin()) - 1;
}

StockMesh solidStockMesh(const QJsonObject& solid) {
  StockMesh mesh;
  const QJsonObject surface = solid.value(QStringLiteral("mesh")).toObject();
  const QJsonArray coords = surface.value(QStringLiteral("vertices")).toArray();
  const QJsonArray corners = surface.value(QStringLiteral("triangles")).toArray();
  const qsizetype count = coords.size() / 3;
  if (coords.size() % 3 != 0 || corners.size() % 3 != 0) {
    return mesh;
  }
  const auto point = [&coords](qsizetype v) {
    return Point3{coords.at(3 * v).toDouble(), coords.at(3 * v + 1).toDouble(), coords.at(3 * v + 2).toDouble()};
  };
  // Each triangle with its own corners, its face's normal on them: the
  // cubes' faces are flat.
  for (qsizetype t = 0; t + 2 < corners.size(); t += 3) {
    std::array<qsizetype, 3> ids{};
    bool inside = true;
    for (qsizetype k = 0; k < 3; ++k) {
      ids[static_cast<std::size_t>(k)] = corners.at(t + k).toInteger(-1);
      inside = inside && ids[static_cast<std::size_t>(k)] >= 0 && ids[static_cast<std::size_t>(k)] < count;
    }
    if (!inside) {
      return StockMesh{};
    }
    const Point3 a = point(ids[0]);
    const Point3 b = point(ids[1]);
    const Point3 c = point(ids[2]);
    const Point3 u{b[0] - a[0], b[1] - a[1], b[2] - a[2]};
    const Point3 w{c[0] - a[0], c[1] - a[1], c[2] - a[2]};
    const Point3 normal = unitOr({u[1] * w[2] - u[2] * w[1], u[2] * w[0] - u[0] * w[2], u[0] * w[1] - u[1] * w[0]},
                                 {0.0, 0.0, 1.0});
    const int first = mesh.vertices();
    for (const Point3& p : {a, b, c}) {
      push3(mesh.points, p);
      push3(mesh.normals, normal);
      mesh.shades.push_back(0.0f);
    }
    mesh.triangles.insert(mesh.triangles.end(), {first, first + 1, first + 2});
  }
  return mesh;
}

QString stockLog(const QString& setup, const StockGrid& grid, int snapshots) {
  return QStringLiteral("CAM stock: %1, %2 x %3 nodes, %4 snapshots").arg(setup).arg(grid.nx).arg(grid.ny).arg(snapshots);
}

QString remainingLog(const QString& setup, const QJsonObject& remaining) {
  const auto value = [&remaining](const char* key) {
    return shortNumber(remaining.value(QLatin1String(key)).toDouble());
  };
  return QStringLiteral("CAM remaining material: %1: max %2, mean %3, gouge %4, beside %5, %6 place(s)")
      .arg(setup, value("max"), value("mean"), value("gouge"), value("beside"))
      .arg(remaining.value(QStringLiteral("thickest")).toArray().size());
}

// The words are the main window's in the catalogues, where they were first.
QString remainingText(const QJsonObject& remaining, const QString& unit) {
  const double tolerance = remaining.value(QStringLiteral("tolerance")).toDouble(0.01);
  const double most = remaining.value(QStringLiteral("max")).toDouble();
  const double gouge = remaining.value(QStringLiteral("gouge")).toDouble();
  const double beside = remaining.value(QStringLiteral("beside")).toDouble();
  const auto length = [&unit](double millimetres) { return lengthToRead(millimetres, unit); };
  QStringList sentences;
  if (most > tolerance) {
    sentences << QCoreApplication::translate("mitcad::MainWindow",
                                             "Material is left over the part: up to %1, %2 on average.")
                     .arg(length(most), length(remaining.value(QStringLiteral("mean")).toDouble()));
  } else {
    sentences << QCoreApplication::translate("mitcad::MainWindow", "Nothing is left over the part.");
  }
  if (gouge > 0.0) {
    sentences << QCoreApplication::translate("mitcad::MainWindow", "The part is cut into by up to %1.")
                     .arg(length(gouge));
  }
  if (beside > tolerance) {
    sentences << QCoreApplication::translate("mitcad::MainWindow", "Material is left beside the part: up to %1.")
                     .arg(length(beside));
  }
  return sentences.join(QLatin1Char(' '));
}

QString compareLog(const QString& setup, const QJsonObject& compare) {
  const QJsonObject report = compare.value(QStringLiteral("report")).toObject();
  const auto worst = [&report](const char* key) {
    const QJsonValue place = report.value(QLatin1String(key));
    return place.isObject() ? shortNumber(place.toObject().value(QStringLiteral("value")).toDouble())
                            : QStringLiteral("none");
  };
  return QStringLiteral(
             "CAM stock compare: %1: leftover %2, tolerance %3, left %4, gouge %5, over %6, not judged %7 mm2, accuracy %8")
      .arg(setup, shortNumber(compare.value(QStringLiteral("leftover")).toDouble()),
           shortNumber(compare.value(QStringLiteral("tolerance")).toDouble()), worst("worst_left"), worst("worst_gouge"),
           worst("worst_over"),
           shortNumber(report.value(QStringLiteral("area")).toObject().value(QStringLiteral("not_judged")).toDouble()),
           shortNumber(compare.value(QStringLiteral("accuracy")).toDouble()));
}

UncutStock uncutStock(const QJsonObject& work, int segments) {
  UncutStock stock;
  const WorkFrame frame = WorkFrame::of(work);
  if (!frame.valid || segments < 3) {
    return stock;
  }
  const auto segment = [&stock](const WorkFrame& at, const Point3& a, const Point3& b) {
    push3(stock.edges, at.toModel(a));
    push3(stock.edges, at.toModel(b));
  };
  // A bar about the Z of `about` from `back` to `face`: the same section
  // turnedStockMesh revolves for Simulate, before any cut (one ring from the
  // back to the face).
  const auto bar = [&stock, &segment, segments](const WorkFrame& about, double outer, double inner, double back,
                                                double face) {
    if (!(outer > inner + kEmpty) || !(face > back + kEmpty)) {
      return;
    }
    stock.surface = turnedStockMesh({{QStringLiteral("z"), QJsonArray{back, face}},
                                     {QStringLiteral("inner"), QJsonArray{inner, inner}},
                                     {QStringLiteral("outer"), QJsonArray{outer, outer}}},
                                    about, segments);
    if (stock.surface.empty()) {
      return;
    }
    stock.kinds << (inner > kEmpty ? QStringLiteral("tube") : QStringLiteral("bar"));
    const double step = 2.0 * 3.14159265358979323846 / segments;
    for (const double h : {back, face}) {
      for (const double r : {outer, inner}) {
        if (r < kEmpty) {
          continue;
        }
        for (int k = 0; k < segments; ++k) {
          segment(about, {r * std::cos(step * k), r * std::sin(step * k), h},
                  {r * std::cos(step * (k + 1)), r * std::sin(step * (k + 1)), h});
        }
      }
    }
  };
  if (work.contains(QStringLiteral("turning"))) {
    // A lathe's bar.
    const QJsonObject turning = work.value(QStringLiteral("turning")).toObject();
    const QJsonObject part = turning.value(QStringLiteral("part")).toObject();
    bar(frame, part.value(QStringLiteral("stock_radius")).toDouble(),
        std::max(0.0, part.value(QStringLiteral("stock_inner_radius")).toDouble()),
        turning.value(QStringLiteral("stock_back")).toDouble(), part.value(QStringLiteral("stock_face")).toDouble());
    return stock;
  }
  // A mill's box, its bounds in the work frame.
  const QJsonArray lo = work.value(QStringLiteral("stock_min")).toArray();
  const QJsonArray hi = work.value(QStringLiteral("stock_max")).toArray();
  if (lo.size() != 3 || hi.size() != 3) {
    return stock;
  }
  const Point3 min{lo.at(0).toDouble(), lo.at(1).toDouble(), lo.at(2).toDouble()};
  const Point3 max{hi.at(0).toDouble(), hi.at(1).toDouble(), hi.at(2).toDouble()};
  for (std::size_t k = 0; k < 3; ++k) {
    if (!(max[k] > min[k] + kEmpty)) {
      return stock;
    }
  }
  if (const QJsonObject given = work.value(QStringLiteral("stock_bar")).toObject(); !given.isEmpty()) {
    // A mill's round bar (GitHub #2061) in that box: a frame on its axis,
    // the box's axes in turn, so that it stays right-handed.
    const QString axis = given.value(QStringLiteral("axis")).toString();
    const std::size_t along = axis == QLatin1String("x") ? 0 : axis == QLatin1String("y") ? 1 : 2;
    Point3 middle{};
    for (std::size_t k = 0; k < 3; ++k) {
      middle[k] = (min[k] + max[k]) / 2.0;
    }
    const std::array<Point3, 3> axes{frame.x, frame.y, frame.z};
    WorkFrame about = frame;
    about.origin = frame.toModel(middle);
    about.x = axes[(along + 1) % 3];
    about.y = axes[(along + 2) % 3];
    about.z = axes[along];
    const double half = (max[along] - min[along]) / 2.0;
    bar(about, given.value(QStringLiteral("diameter")).toDouble() / 2.0, 0.0, -half, half);
    return stock;
  }
  // A corner by its bits: 1 at the most X, 2 at the most Y, 4 at the most Z.
  const auto corner = [&min, &max](int bits) {
    return Point3{(bits & 1) != 0 ? max[0] : min[0], (bits & 2) != 0 ? max[1] : min[1],
                  (bits & 4) != 0 ? max[2] : min[2]};
  };
  StockMesh& mesh = stock.surface;
  // Each face across an axis, on its least (side 0) or most side: its
  // corners base, +a, +a+b, +b turn about the axis's + direction (a, b
  // the next two axes in turn), so the least side takes them the other
  // way round to face out.
  for (int axis = 0; axis < 3; ++axis) {
    const int a = 1 << ((axis + 1) % 3);
    const int b = 1 << ((axis + 2) % 3);
    for (int side = 0; side < 2; ++side) {
      const int base = side != 0 ? (1 << axis) : 0;
      Point3 normal{0.0, 0.0, 0.0};
      normal[static_cast<std::size_t>(axis)] = side != 0 ? 1.0 : -1.0;
      const Point3 n = unitOr(frame.directionToModel(normal), {0.0, 0.0, 1.0});
      const int first = mesh.vertices();
      const std::array<int, 4> corners = side != 0 ? std::array<int, 4>{base, base | a, base | a | b, base | b}
                                                   : std::array<int, 4>{base, base | b, base | a | b, base | a};
      for (const int bits : corners) {
        push3(mesh.points, frame.toModel(corner(bits)));
        push3(mesh.normals, n);
        mesh.shades.push_back(0.0f);
      }
      mesh.triangles.insert(mesh.triangles.end(), {first, first + 1, first + 2, first, first + 2, first + 3});
    }
  }
  // The twelve edges: from each corner to the corner one bit higher.
  for (int bits = 0; bits < 8; ++bits) {
    for (int axis = 0; axis < 3; ++axis) {
      if ((bits & (1 << axis)) == 0) {
        segment(frame, corner(bits), corner(bits | (1 << axis)));
      }
    }
  }
  stock.kinds << QStringLiteral("box");
  return stock;
}

UncutStock uncutStockOfSetups(const QJsonArray& setups, int segments) {
  UncutStock all;
  for (const QJsonValue& value : setups) {
    const QJsonObject setup = value.toObject();
    // Its eye off: its stock is not drawn.
    if (!setup.value(QStringLiteral("visible")).toBool(true)) {
      continue;
    }
    all.add(uncutStock(setup.value(QStringLiteral("work")).toObject(), segments));
  }
  return all;
}

void UncutStock::add(const UncutStock& other) {
  const int first = surface.vertices();
  surface.points.insert(surface.points.end(), other.surface.points.begin(), other.surface.points.end());
  surface.normals.insert(surface.normals.end(), other.surface.normals.begin(), other.surface.normals.end());
  surface.shades.insert(surface.shades.end(), other.surface.shades.begin(), other.surface.shades.end());
  for (const int v : other.surface.triangles) {
    surface.triangles.push_back(first + v);
  }
  edges.insert(edges.end(), other.edges.begin(), other.edges.end());
  kinds << other.kinds;
}

QString UncutStock::log() const {
  if (empty()) {
    return QStringLiteral("CAM uncut stock: none");
  }
  return QStringLiteral("CAM uncut stock: %1 setup(s): %2; %3 vertices, %4 triangles, %5 edge(s)")
      .arg(kinds.size())
      .arg(kinds.join(QStringLiteral(", ")))
      .arg(surface.vertices())
      .arg(surface.triangleCount())
      .arg(edgeCount());
}

} // namespace mitcad::cam
