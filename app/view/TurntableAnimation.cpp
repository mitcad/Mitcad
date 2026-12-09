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
    // The frame's right and up, square to the camera's direction.
    const gp_Vec direction(camera->Direction());
    gp_Vec right = direction.Crossed(gp_Vec(camera->Up()));
    if (right.Magnitude() < 1e-12) {
      right = direction.Crossed(gp_Vec(0.0, 0.0, 1.0));
      if (right.Magnitude() < 1e-12) {
        right = direction.Crossed(gp_Vec(0.0, 1.0, 0.0));
      }
    }
    right.Normalize();
    const gp_Vec up = right.Crossed(direction).Normalized();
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

TurntableFraming turntableFramingAt(const TurntableFraming& first, const TurntableFraming& last, int index,
                                    int frames) {
  if (frames < 2 || index <= 0) {
    return first;
  }
  if (index >= frames - 1) {
    return last;
  }
  const double share = static_cast<double>(index) / static_cast<double>(frames - 1);
  const gp_XYZ target = first.target.XYZ() + (last.target.XYZ() - first.target.XYZ()) * share;
  return TurntableFraming{gp_Pnt(target), first.height + (last.height - first.height) * share};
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
