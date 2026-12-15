// SPDX-License-Identifier: MIT
#include "view/TurntableAnimation.hpp"

#include <algorithm>
#include <cmath>
#include <initializer_list>

#include <gp_Dir.hxx>
#include <gp_Vec.hxx>
#include <gp_XYZ.hxx>

#include "view/Turntable.hpp"

namespace mitcad {
namespace {

// The frame's right and up, square to the camera's direction.
void frameAxes(const occ::handle<Graphic3d_Camera>& camera, gp_Vec& right, gp_Vec& up) {
  const gp_Vec direction(camera->Direction());
  right = direction.Crossed(gp_Vec(camera->Up()));
  if (right.Magnitude() < 1e-12) {
    right = direction.Crossed(gp_Vec(0.0, 0.0, 1.0));
    if (right.Magnitude() < 1e-12) {
      right = direction.Crossed(gp_Vec(0.0, 1.0, 0.0));
    }
  }
  right.Normalize();
  up = right.Crossed(direction).Normalized();
}

} // namespace

QString turntableAnimateKey(TurntableAnimate animate) {
  switch (animate) {
  case TurntableAnimate::Explode:
    return QStringLiteral("explode");
  case TurntableAnimate::Study:
    return QStringLiteral("study");
  case TurntableAnimate::Camera:
    break;
  }
  return QStringLiteral("camera");
}

std::optional<TurntableAnimate> turntableAnimateOf(const QString& key) {
  for (const TurntableAnimate animate : {TurntableAnimate::Camera, TurntableAnimate::Explode, TurntableAnimate::Study}) {
    if (turntableAnimateKey(animate) == key) {
      return animate;
    }
  }
  return std::nullopt;
}

double turntableContentTime(double from, double to, int index, int frames) {
  if (frames < 2 || index <= 0) {
    return from;
  }
  if (index >= frames - 1) {
    return to; // exactly, without the sum's rounding
  }
  return from + (to - from) * static_cast<double>(index) / static_cast<double>(frames - 1);
}

int turntableSpanFrames(double seconds, double fps) {
  if (!std::isfinite(seconds) || !std::isfinite(fps) || fps <= 0.0) {
    return 2;
  }
  const double frames = std::round(std::abs(seconds) * fps);
  return static_cast<int>(std::clamp(frames, 2.0, static_cast<double>(kTurntableMaxFrames)));
}

int turntableStudyFrames(double from, double to) {
  if (!std::isfinite(from) || !std::isfinite(to)) {
    return 2;
  }
  const double frames = std::round(std::abs(to - from)) + 1.0;
  return static_cast<int>(std::clamp(frames, 2.0, static_cast<double>(kTurntableMaxFrames)));
}

std::optional<TurntableFraming> turntableFit(const occ::handle<Graphic3d_Camera>& camera, const Bnd_Box& box,
                                             double aspect, bool anyDirection) {
  if (camera.IsNull() || box.IsVoid() || !(aspect > 0.0)) {
    return std::nullopt;
  }
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  const gp_XYZ middle((x0 + x1) / 2.0, (y0 + y1) / 2.0, (z0 + z1) / 2.0);
  double halfWidth = 0.0;
  double halfHeight = 0.0;
  if (anyDirection) {
    // Seen from any side the box stays inside its circumscribed sphere.
    halfWidth = halfHeight = gp_XYZ(x1 - x0, y1 - y0, z1 - z0).Modulus() / 2.0;
  } else {
    gp_Vec right;
    gp_Vec up;
    frameAxes(camera, right, up);
    for (const double x : {x0, x1}) {
      for (const double y : {y0, y1}) {
        for (const double z : {z0, z1}) {
          const gp_Vec corner(gp_XYZ(x, y, z) - middle);
          halfWidth = std::max(halfWidth, std::abs(corner.Dot(right)));
          halfHeight = std::max(halfHeight, std::abs(corner.Dot(up)));
        }
      }
    }
  }
  double height = std::max(2.0 * halfHeight, 2.0 * halfWidth / aspect) * (1.0 + 2.0 * kTurntableFitMargin);
  if (!(height > 1e-6)) {
    height = 1.0; // a point: a millimetre around it
  }
  return TurntableFraming{gp_Pnt(middle), height};
}

std::vector<TurntableFitPlace> turntableFitPlaces(TurntableAnimate animate, double from, double to, int frames,
                                                  const std::vector<double>& marks) {
  std::vector<TurntableFitPlace> places;
  places.push_back({0.0, from});
  if (frames < 2) {
    return places;
  }
  const double last = static_cast<double>(frames - 1);
  if (animate == TurntableAnimate::Study) {
    for (int index = kTurntableFitEvery; index < frames - 1; index += kTurntableFitEvery) {
      places.push_back({static_cast<double>(index), turntableContentTime(from, to, index, frames)});
    }
  } else if (std::isfinite(from) && std::isfinite(to) && to != from) {
    // The step ends inside the span, at their places between the frames
    // (the span played either way).
    std::vector<TurntableFitPlace> inside;
    for (const double mark : marks) {
      const double position = (mark - from) / (to - from) * last;
      if (std::isfinite(position) && position > 1e-9 && position < last - 1e-9) {
        inside.push_back({position, mark});
      }
    }
    std::sort(inside.begin(), inside.end(),
              [](const TurntableFitPlace& a, const TurntableFitPlace& b) { return a.position < b.position; });
    for (const TurntableFitPlace& place : inside) {
      if (place.position - places.back().position > 1e-9) {
        places.push_back(place);
      }
    }
  }
  places.push_back({last, to});
  return places;
}

TurntableFraming turntableFramingAt(const std::vector<TurntableFitSample>& fits, double position) {
  if (fits.empty()) {
    return TurntableFraming{};
  }
  if (!(position > fits.front().position)) {
    return fits.front().fit;
  }
  for (std::size_t i = 1; i < fits.size(); ++i) {
    const TurntableFitSample& before = fits[i - 1];
    const TurntableFitSample& after = fits[i];
    if (position > after.position) {
      continue;
    }
    const double span = after.position - before.position;
    const double share = span > 0.0 ? (position - before.position) / span : 1.0;
    if (share >= 1.0) {
      return after.fit; // exactly, without the sum's rounding
    }
    const gp_XYZ target = before.fit.target.XYZ() + (after.fit.target.XYZ() - before.fit.target.XYZ()) * share;
    return TurntableFraming{gp_Pnt(target), before.fit.height + (after.fit.height - before.fit.height) * share};
  }
  return fits.back().fit;
}

double turntableHeightNeeded(const occ::handle<Graphic3d_Camera>& camera, const Bnd_Box& box, const gp_Pnt& target,
                             double aspect) {
  if (camera.IsNull() || box.IsVoid() || !(aspect > 0.0)) {
    return 0.0;
  }
  double x0 = 0.0, y0 = 0.0, z0 = 0.0, x1 = 0.0, y1 = 0.0, z1 = 0.0;
  box.Get(x0, y0, z0, x1, y1, z1);
  gp_Vec right;
  gp_Vec up;
  frameAxes(camera, right, up);
  const gp_Vec direction(camera->Direction());
  // A perspective frame shows a corner at the depth z beyond the target as
  // big as one at the target scaled by D / (D + z), D the eye's distance;
  // D = H / (2 s), s the half height a millimetre of distance sees (read
  // from the camera framed at the target, as the frames are).
  double slope = 0.0;
  if (!camera->IsOrthographic()) {
    const occ::handle<Graphic3d_Camera> framed = turntableFramed(camera, TurntableFraming{target, 100.0}, aspect);
    if (framed->Distance() > 0.0) {
      slope = framed->ViewDimensions().Y() / (2.0 * framed->Distance());
    }
  }
  const double grown = 1.0 + 2.0 * kTurntableFitMargin;
  double height = 0.0;
  for (const double x : {x0, x1}) {
    for (const double y : {y0, y1}) {
      for (const double z : {z0, z1}) {
        const gp_Vec corner(gp_XYZ(x, y, z) - target.XYZ());
        const double across = std::abs(corner.Dot(right));
        const double upward = std::abs(corner.Dot(up));
        const double depth = corner.Dot(direction);
        // Inside the frame less its margin: grown * upward * D / (D + depth)
        // <= H / 2, that is H >= 2 (grown * upward - depth * s); the width
        // shows H * aspect.
        height = std::max({height, 2.0 * (grown * upward - depth * slope),
                           2.0 * (grown * across / aspect - depth * slope)});
      }
    }
  }
  return height;
}

std::vector<double> turntableWidened(const std::vector<double>& heights, const std::vector<double>& needed) {
  const int count = static_cast<int>(std::min(heights.size(), needed.size()));
  std::vector<double> extra(heights.size(), 0.0);
  for (int at = 0; at < count; ++at) {
    const std::size_t here = static_cast<std::size_t>(at);
    const double shortfall = needed[here] - heights[here];
    if (!(shortfall > 1e-9 * std::max(1.0, std::abs(heights[here])))) {
      continue; // the frame holds its bodies
    }
    extra[here] = std::max(extra[here], shortfall);
    for (const int side : {-1, 1}) {
      // A ramp toward the first or the last frame ends there.
      const int ramp = std::min(kTurntableWidenFrames, side < 0 ? at : count - 1 - at);
      for (int k = 1; k < ramp; ++k) {
        const std::size_t frame = static_cast<std::size_t>(at + side * k);
        extra[frame] = std::max(extra[frame], shortfall * (1.0 - static_cast<double>(k) / ramp));
      }
    }
  }
  std::vector<double> widened = heights;
  for (std::size_t i = 0; i < widened.size(); ++i) {
    widened[i] += extra[i];
  }
  return widened;
}

occ::handle<Graphic3d_Camera> turntableFramed(const occ::handle<Graphic3d_Camera>& camera,
                                              const TurntableFraming& framing, double aspect) {
  occ::handle<Graphic3d_Camera> framed = new Graphic3d_Camera(camera);
  if (!(framing.height > 0.0) || !(aspect > 0.0)) {
    return framed;
  }
  framed->SetAspect(aspect);
  const gp_Vec back = gp_Vec(camera->Direction()) * -camera->Distance();
  framed->SetEyeAndCenter(framing.target.Translated(back), framing.target);
  // OCCT's scale is the view's height in a frame wider than tall, else its
  // width (Graphic3d_Camera::ViewDimensions); a perspective camera's turns
  // into its eye's distance.
  framed->SetScale(aspect >= 1.0 ? framing.height : framing.height * aspect);
  return framed;
}

} // namespace mitcad
