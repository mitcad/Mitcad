// SPDX-License-Identifier: MIT
#pragma once

// Point Cloud Display (mitcad#3533, app/COMMANDS.md "Point Cloud Display"):
// how the view draws one point cloud for the window's session, never
// written to the design: the points' size in the framebuffer's own pixels,
// their colors (the file's, the theme's neutral or one chosen color) and
// opacity, and a clip that shows only the points inside a box, within a
// slab about a plane, or within a distance of the open 2D sketch's plane.
// The cloud's points are never changed: the clip picks which of them are
// handed to the view, the look how they are drawn. Plain Qt: the window
// (MainWindowPointCloudDisplay.cpp), the panel (commands/PointCloudTools.cpp)
// and the unit test point_cloud_display share it.

#include <array>
#include <cstddef>
#include <optional>
#include <vector>

#include <QColor>
#include <QJsonValue>
#include <QRgb>
#include <QString>

#include "PointClouds.hpp"

namespace mitcad {

struct PointCloudLook {
  enum class Colors {
    File,   // the file's colors; a cloud without them in the theme's neutral
    Theme,  // every point in the theme's neutral
    Custom, // every point in `custom`
  };
  // In the framebuffer's pixels (device pixels): 1 draws each point as a
  // single pixel on a normal and a high-DPI screen alike. 2, as the view
  // drew every cloud before the setting (mitcad#2240).
  double size = 2.0;
  Colors colors = Colors::File;
  // Invalid until chosen: the window starts the panel's Color at a view
  // color (ColorRole::PreviewTarget for the view's background).
  QColor custom;
  // 0 (not drawn) to 1 (solid).
  double opacity = 1.0;
  bool operator==(const PointCloudLook& other) const {
    return size == other.size && colors == other.colors && custom == other.custom && opacity == other.opacity;
  }
  bool operator!=(const PointCloudLook& other) const { return !(*this == other); }
};

// The smallest and largest point size the panel takes (framebuffer pixels).
// One pixel is the floor: OpenGL rasterizes a point that is not smoothed at
// its size rounded to a whole pixel and at least one, so a smaller size
// would draw the same as 1 (opacity thins dense points instead). OpenGL
// clamps the size to the context's point size range, and a multisampled
// framebuffer (the view's) may cover part of a pixel: what 0.5 draws on
// each platform is recorded by the point sizes UI test (mitcad#3761,
// app/COMMANDS.md "Point sizes in the framebuffer").
constexpr double kPointSizeMin = 1.0;
constexpr double kPointSizeMax = 20.0;

struct PointCloudClip {
  enum class Source {
    Box,    // the points inside an axis-aligned box of the design
    Plane,  // those within half the thickness of a plane moved by offset
    Sketch, // those within a distance of the open 2D sketch's plane
  };
  // Clipping off: every point shown, the clip's settings kept.
  bool on = false;
  Source source = Source::Box;
  // The box in the design's coordinates (mm); unset until given.
  bool boxSet = false;
  std::array<double, 3> low{};
  std::array<double, 3> high{};
  // The picked plane in the design's coordinates, before `offset`; unset
  // until picked. Its reference and occurrence fill the panel's pick again.
  bool planeSet = false;
  std::array<double, 3> planeOrigin{};
  std::array<double, 3> planeNormal{{0.0, 0.0, 1.0}};
  QJsonValue planeRef;
  QString planeOccurrence;
  double offset = 0.0;    // along the plane's normal (mm)
  double thickness = 2.0; // the slab's whole thickness (mm)
  // Either side of the sketch's plane (mm).
  double sketchDistance = 1.0;
};

struct PointCloudDisplay {
  PointCloudLook look;
  PointCloudClip clip;
};

// What the view shows of a cloud with a display's settings, for the panel:
// `drawn` false while the cloud is hidden (its points not read); else the
// points shown of those the view has, and whether the clip waits for a 2D
// sketch (every point shown meanwhile).
struct PointCloudDisplayShown {
  bool drawn = false;
  std::size_t shown = 0;
  std::size_t total = 0;
  bool waitsForSketch = false;
};

// A plane in the design's coordinates: a point on it and its normal.
struct ClipPlane {
  std::array<double, 3> origin{};
  std::array<double, 3> normal{{0.0, 0.0, 1.0}};
};

// What a clip keeps, in the design's coordinates.
struct ClipRegion {
  enum class Kind { Box, Slab };
  Kind kind = Kind::Box;
  std::array<double, 3> low{};
  std::array<double, 3> high{};
  // Slab: the points whose distance from the plane is at most `half`.
  ClipPlane plane;
  double half = 0.0;
  bool keeps(double x, double y, double z) const;
};

// The region a clip keeps, given the open 2D sketch's placed plane (none
// while no 2D sketch is edited); none when every point is shown: clipping
// off, a box or plane not given yet, a degenerate normal, or the sketch's
// clip while no sketch is open (it waits for one, `waitsForSketch`).
std::optional<ClipRegion> clipRegionOf(const PointCloudClip& clip, const std::optional<ClipPlane>& sketch);
bool waitsForSketch(const PointCloudClip& clip, const std::optional<ClipPlane>& sketch);

// The cloud's points the region keeps, as their own cloud to draw: the same
// name, transform, colors and flags, each kept point as it was (from the
// cloud's origin). The region is tested in the design, through the cloud's
// transform. The cloud itself is not changed.
PointCloudDrawn clippedCloud(const PointCloudDrawn& cloud, const ClipRegion& region);

// Point Cloud Deviation's measured points (design coordinates), their
// colors and distances, those the region keeps (mitcad#2240's overlay
// clipped with its cloud).
void clipDeviationPoints(std::vector<float>& points, std::vector<QRgb>& colors, std::vector<float>& distances,
                         const ClipRegion& region);

// The look applied to a cloud the view draws: its size, opacity and, for a
// cloud's own points (not a deviation's dimmed remainder), its colors.
void applyLook(PointCloudDrawn& cloud, const PointCloudLook& look);

// For the panel's log line (UI tests): "1 px, file colors, 100% opaque,
// clip box on" and the like.
QString pointCloudDisplayLog(const PointCloudDisplay& display);

} // namespace mitcad
