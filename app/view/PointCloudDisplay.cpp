// SPDX-License-Identifier: MIT
#include "PointCloudDisplay.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>

#include <QStringList>
#include <QtGlobal>

namespace mitcad {
namespace {

// The unit normal, none when it has no length.
std::optional<std::array<double, 3>> unit(const std::array<double, 3>& v) {
  const double length = std::sqrt(v[0] * v[0] + v[1] * v[1] + v[2] * v[2]);
  if (!std::isfinite(length) || length < 1e-12) {
    return std::nullopt;
  }
  return std::array<double, 3>{{v[0] / length, v[1] / length, v[2] / length}};
}

std::optional<ClipRegion> slab(const ClipPlane& plane, double offset, double half) {
  const auto normal = unit(plane.normal);
  if (!normal || !std::isfinite(offset) || !std::isfinite(half) || half < 0.0) {
    return std::nullopt;
  }
  ClipRegion region;
  region.kind = ClipRegion::Kind::Slab;
  region.plane.normal = *normal;
  for (std::size_t k = 0; k < 3; ++k) {
    region.plane.origin[k] = plane.origin[k] + offset * (*normal)[k];
  }
  region.half = half;
  return region;
}

} // namespace

bool ClipRegion::keeps(double x, double y, double z) const {
  if (kind == Kind::Box) {
    return x >= low[0] && x <= high[0] && y >= low[1] && y <= high[1] && z >= low[2] && z <= high[2];
  }
  const double distance = (x - plane.origin[0]) * plane.normal[0] + (y - plane.origin[1]) * plane.normal[1] +
                          (z - plane.origin[2]) * plane.normal[2];
  return std::abs(distance) <= half;
}

std::optional<ClipRegion> clipRegionOf(const PointCloudClip& clip, const std::optional<ClipPlane>& sketch) {
  if (!clip.on) {
    return std::nullopt;
  }
  switch (clip.source) {
  case PointCloudClip::Source::Box: {
    if (!clip.boxSet) {
      return std::nullopt;
    }
    ClipRegion region;
    for (std::size_t k = 0; k < 3; ++k) {
      if (!std::isfinite(clip.low[k]) || !std::isfinite(clip.high[k])) {
        return std::nullopt;
      }
      // Either way round, as the values may be typed.
      region.low[k] = std::min(clip.low[k], clip.high[k]);
      region.high[k] = std::max(clip.low[k], clip.high[k]);
    }
    return region;
  }
  case PointCloudClip::Source::Plane:
    if (!clip.planeSet) {
      return std::nullopt;
    }
    return slab({clip.planeOrigin, clip.planeNormal}, clip.offset, 0.5 * clip.thickness);
  case PointCloudClip::Source::Sketch:
    if (!sketch) {
      return std::nullopt; // waits for a sketch
    }
    return slab(*sketch, 0.0, clip.sketchDistance);
  }
  return std::nullopt;
}

bool waitsForSketch(const PointCloudClip& clip, const std::optional<ClipPlane>& sketch) {
  return clip.on && clip.source == PointCloudClip::Source::Sketch && !sketch;
}

PointCloudDrawn clippedCloud(const PointCloudDrawn& cloud, const ClipRegion& region) {
  PointCloudDrawn kept;
  kept.name = cloud.name;
  kept.linear = cloud.linear;
  kept.translation = cloud.translation;
  kept.unmeasured = cloud.unmeasured;
  kept.pointSize = cloud.pointSize;
  kept.themeColor = cloud.themeColor;
  kept.color = cloud.color;
  kept.opacity = cloud.opacity;
  const std::size_t count = cloud.count();
  const bool colored = cloud.colors.size() == count * 3;
  kept.points.reserve(cloud.points.size());
  if (colored) {
    kept.colors.reserve(cloud.colors.size());
  }
  const auto& m = cloud.linear;
  const auto& t = cloud.translation;
  for (std::size_t i = 0; i < count; ++i) {
    // Into the design in double precision, as the view places the points.
    const double px = cloud.points[i * 3];
    const double py = cloud.points[i * 3 + 1];
    const double pz = cloud.points[i * 3 + 2];
    const double x = m[0][0] * px + m[0][1] * py + m[0][2] * pz + t[0];
    const double y = m[1][0] * px + m[1][1] * py + m[1][2] * pz + t[1];
    const double z = m[2][0] * px + m[2][1] * py + m[2][2] * pz + t[2];
    if (!region.keeps(x, y, z)) {
      continue;
    }
    kept.points.insert(kept.points.end(), cloud.points.begin() + static_cast<std::ptrdiff_t>(i * 3),
                       cloud.points.begin() + static_cast<std::ptrdiff_t>(i * 3 + 3));
    if (colored) {
      kept.colors.insert(kept.colors.end(), cloud.colors.begin() + static_cast<std::ptrdiff_t>(i * 3),
                         cloud.colors.begin() + static_cast<std::ptrdiff_t>(i * 3 + 3));
    }
  }
  kept.clipped = cloud.clipped || kept.count() < count;
  return kept;
}

void clipDeviationPoints(std::vector<float>& points, std::vector<QRgb>& colors, std::vector<float>& distances,
                         const ClipRegion& region) {
  const std::size_t count = points.size() / 3;
  std::size_t next = 0;
  for (std::size_t i = 0; i < count; ++i) {
    if (!region.keeps(points[i * 3], points[i * 3 + 1], points[i * 3 + 2])) {
      continue;
    }
    for (std::size_t k = 0; k < 3; ++k) {
      points[next * 3 + k] = points[i * 3 + k];
    }
    if (i < colors.size()) {
      colors[next] = colors[i];
    }
    if (i < distances.size()) {
      distances[next] = distances[i];
    }
    ++next;
  }
  points.resize(next * 3);
  colors.resize(std::min(colors.size(), next));
  distances.resize(std::min(distances.size(), next));
}

void applyLook(PointCloudDrawn& cloud, const PointCloudLook& look) {
  cloud.pointSize = std::clamp(look.size, kPointSizeMin, kPointSizeMax);
  cloud.opacity = std::clamp(look.opacity, 0.0, 1.0);
  if (cloud.unmeasured) {
    return; // a deviation's remainder keeps its dimmed color (mitcad#2265)
  }
  cloud.themeColor = look.colors == PointCloudLook::Colors::Theme;
  cloud.color = look.colors == PointCloudLook::Colors::Custom ? look.custom : QColor();
}

QString pointCloudDisplayLog(const PointCloudDisplay& display) {
  const PointCloudLook& look = display.look;
  const PointCloudClip& clip = display.clip;
  const QString colors = look.colors == PointCloudLook::Colors::File    ? QStringLiteral("file colors")
                         : look.colors == PointCloudLook::Colors::Theme ? QStringLiteral("theme color")
                                                                        : look.custom.name();
  const QString source = clip.source == PointCloudClip::Source::Box     ? QStringLiteral("box")
                         : clip.source == PointCloudClip::Source::Plane ? QStringLiteral("plane")
                                                                        : QStringLiteral("sketch plane");
  return QStringLiteral("%1 px, %2, %3% opaque, clip %4 %5")
      .arg(look.size)
      .arg(colors)
      .arg(qRound(look.opacity * 100.0))
      .arg(source, clip.on ? QStringLiteral("on") : QStringLiteral("off"));
}

} // namespace mitcad
