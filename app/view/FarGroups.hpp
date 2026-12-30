// SPDX-License-Identifier: MIT
#pragma once

// A design shown in groups that no view can show together (mitcad#7093):
// an assembly may place a few parts 25 000 km from the rest. Which things
// make a group is the model's rule (mitcad_model::far_groups, over the
// bridge mitcad_bridge/view_groups.h); here is what a camera makes of the
// groups' boxes: how large it draws one, which one it looks at, and the
// depth range it gets.
//
// The depth range: a camera's reaches everything shown, and with a part
// 25 000 km away one step of the depth buffer is longer than a machine, so
// edges are drawn through the faces in front of them. While the camera
// looks at one group and draws nothing of the others that could be seen,
// its range is that group's (BodyStencilView::ZFitAllBounds). Zoomed out
// until the group is too small to see, or with another one in sight, it
// reaches everything again.
//
// The renderer (mitcad#7852): which box of bodies the render worker places an
// orthographic camera and the ground by, for the same camera.
//
// Plain OCCT, for app.unit (tests/far_groups.cpp).

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <limits>
#include <optional>
#include <vector>

#include <Bnd_Box.hxx>
#include <Graphic3d_Camera.hxx>
#include <gp_Dir.hxx>
#include <gp_Pnt.hxx>
#include <gp_XYZ.hxx>

#include "FarOrigin.hpp"

namespace mitcad {

// A group drawn smaller than this is too small to see (pixels):
// mitcad_model::far_groups::VISIBLE_PIXELS.
inline constexpr double kVisibleGroupPixels = 10.0;
// One drawn smaller than this is not drawn at all, for the depth range.
inline constexpr double kDrawnGroupPixels = 1.0;
// How far the bodies a render is made about may reach (mm): the renderer is
// in single precision, whose steps are 0.06 mm there.
inline constexpr double kRenderedReach = 1.0e6;

inline BoxCorners cornersOf(const Bnd_Box& box) {
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  return {gp_XYZ(x0, y0, z0), gp_XYZ(x1, y1, z1)};
}

// The vector from a point to the nearest point of the box.
inline gp_XYZ toBox(const gp_XYZ& from, const BoxCorners& box) {
  gp_XYZ to;
  for (int k = 1; k <= 3; ++k) {
    to.SetCoord(k, std::clamp(from.Coord(k), box.low.Coord(k), box.high.Coord(k)) - from.Coord(k));
  }
  return to;
}

// A box as a camera draws it.
struct DrawnBox {
  double pixels = 0.0; // its longer side on the screen
  bool inView = false; // some of its outline's bounds lie in the view
};

// `box` in `camera`'s view, `viewHeight` pixels tall.
inline DrawnBox drawnBox(const Graphic3d_Camera& camera, const Bnd_Box& box, double viewHeight) {
  if (box.IsVoid()) {
    return {};
  }
  const BoxCorners corners = cornersOf(box);
  const gp_XYZ eye = camera.Eye().XYZ();
  const gp_XYZ forward = camera.Direction().XYZ();
  const gp_XYZ up = camera.OrthogonalizedUp().XYZ();
  const gp_XYZ right = forward.Crossed(up);
  const bool perspective = !camera.IsOrthographic();
  bool ahead = false;
  bool behind = false;
  // In halves of the view, from its middle.
  double left = std::numeric_limits<double>::max();
  double bottom = left;
  double rightmost = -left;
  double top = -left;
  for (int corner = 0; corner < 8; ++corner) {
    const gp_XYZ at((corner & 1) != 0 ? corners.high.X() : corners.low.X(),
                    (corner & 2) != 0 ? corners.high.Y() : corners.low.Y(),
                    (corner & 4) != 0 ? corners.high.Z() : corners.low.Z());
    const gp_XYZ from = at - eye;
    const double depth = from.Dot(forward);
    if (perspective && !(depth > 0.0)) {
      behind = true;
      continue;
    }
    ahead = true;
    const gp_XYZ shown = camera.ViewDimensions(depth);
    const double x = 2.0 * from.Dot(right) / shown.X();
    const double y = 2.0 * from.Dot(up) / shown.Y();
    left = std::min(left, x);
    rightmost = std::max(rightmost, x);
    bottom = std::min(bottom, y);
    top = std::max(top, y);
  }
  if (!ahead) {
    return {}; // all of it behind the eye
  }
  if (behind) {
    // The eye is beside it or in it: by how near it comes.
    const double nearest = toBox(eye, corners).Modulus();
    const double size = (corners.high - corners.low).Modulus();
    const double shown = camera.ViewDimensions(nearest).Y();
    return {shown > 0.0 ? viewHeight * size / shown : viewHeight, true};
  }
  DrawnBox drawn;
  drawn.pixels = 0.5 * viewHeight * std::max((rightmost - left) * camera.Aspect(), top - bottom);
  drawn.inView = left <= 1.0 && rightmost >= -1.0 && bottom <= 1.0 && top >= -1.0;
  return drawn;
}

// The group the camera looks at: the one nearest its target. `groups` is
// not empty.
inline std::size_t groupLookedAt(const Graphic3d_Camera& camera, const std::vector<Bnd_Box>& groups) {
  std::size_t found = 0;
  double least = std::numeric_limits<double>::max();
  for (std::size_t i = 0; i < groups.size(); ++i) {
    const double distance = toBox(camera.Center().XYZ(), cornersOf(groups[i])).Modulus();
    if (distance < least) {
      least = distance;
      found = i;
    }
  }
  return found;
}

// The group whose box the camera's depth range follows, none where it
// reaches everything shown: with one group, with the one looked at too
// small to see (zoomed far out), or with another one in sight.
inline std::optional<std::size_t> depthGroup(const Graphic3d_Camera& camera, const std::vector<Bnd_Box>& groups,
                                             double viewHeight) {
  if (groups.size() < 2 || !(viewHeight > 0.0)) {
    return std::nullopt;
  }
  const std::size_t looked = groupLookedAt(camera, groups);
  if (!(drawnBox(camera, groups[looked], viewHeight).pixels >= kVisibleGroupPixels)) {
    return std::nullopt;
  }
  for (std::size_t i = 0; i < groups.size(); ++i) {
    if (i == looked) {
      continue;
    }
    const DrawnBox other = drawnBox(camera, groups[i], viewHeight);
    if (other.inView && other.pixels >= kDrawnGroupPixels) {
      return std::nullopt;
    }
  }
  return looked;
}

// What the depth range takes of `graphic`, the box of everything drawn
// (with the grid, the handles and other helpers), while it follows `group`:
// its part within the group's size, or four times the height the view
// shows, of the group.
inline Bnd_Box depthBounds(const Graphic3d_Camera& camera, const Bnd_Box& graphic, const Bnd_Box& group) {
  if (graphic.IsVoid()) {
    return group;
  }
  const BoxCorners own = cornersOf(group);
  const BoxCorners all = cornersOf(graphic);
  const double reach = std::max((own.high - own.low).Modulus(), 4.0 * camera.ViewDimensions().Y());
  gp_XYZ low;
  gp_XYZ high;
  for (int k = 1; k <= 3; ++k) {
    // The group itself is in it, whatever the bounds of what is drawn say.
    low.SetCoord(k, std::min(own.low.Coord(k), std::max(all.low.Coord(k), own.low.Coord(k) - reach)));
    high.SetCoord(k, std::max(own.high.Coord(k), std::min(all.high.Coord(k), own.high.Coord(k) + reach)));
  }
  return Bnd_Box(gp_Pnt(low), gp_Pnt(high));
}

// What the renderer is told of a view of a design in several groups: the box
// of the bodies it places the camera and the ground by (render::ViewBounds),
// and the camera's eye and target.
struct RenderedGroup {
  BoxCorners box;
  gp_XYZ eye;
  gp_XYZ target;
};

// The group `camera` looks at, for a picture `viewHeight` pixels tall; with
// it another one in sight that is near enough to be rendered with it, such as
// two screws a few metres apart. None with one group: all bodies then.
//
// An orthographic view along the line to the far parts fits all of them, and
// its target is halfway to them. The picture does not depend on where along
// its axis the camera stands, so eye and target come to the group: from
// halfway single precision would not even tell the one from the other.
inline std::optional<RenderedGroup> renderedGroup(const Graphic3d_Camera& camera, const std::vector<Bnd_Box>& groups,
                                                  double viewHeight) {
  if (groups.size() < 2) {
    return std::nullopt;
  }
  const std::size_t looked = groupLookedAt(camera, groups);
  Bnd_Box box = groups[looked];
  for (std::size_t i = 0; i < groups.size(); ++i) {
    if (i == looked) {
      continue;
    }
    const DrawnBox other = drawnBox(camera, groups[i], viewHeight);
    if (!other.inView || !(other.pixels >= kDrawnGroupPixels)) {
      continue;
    }
    Bnd_Box both = box;
    both.Add(groups[i]);
    const BoxCorners reach = cornersOf(both);
    if ((reach.high - reach.low).Modulus() <= kRenderedReach) {
      box = both;
    }
  }
  RenderedGroup group{cornersOf(box), camera.Eye().XYZ(), camera.Center().XYZ()};
  if (camera.IsOrthographic()) {
    const gp_XYZ forward = camera.Direction().XYZ();
    const double along = ((group.box.low + group.box.high) * 0.5 - group.target).Dot(forward);
    if (std::abs(along) > kRenderedReach || camera.Distance() > kRenderedReach) {
      const double size = (group.box.high - group.box.low).Modulus();
      group.target += forward * along;
      group.eye = group.target - forward * std::clamp(camera.Distance(), 1.0, std::max(size, 1.0));
    }
  }
  return group;
}

} // namespace mitcad
