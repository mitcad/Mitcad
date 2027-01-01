// SPDX-License-Identifier: MIT
//
// How the 3D view puts the depth of its framebuffer back within a frame
// (mitcad#8086, GitHub mitcad/Mitcad#2133; view/BodyStencil.hpp,
// BodyStencilFrame::copyDepth).
//
// A full frame of shaded bodies copies the view's depth aside twice and back
// again, and goes on drawing against it. The copy back is a
// glBlitFramebuffer into the depth that is drawn on. With NVIDIA's driver
// 470.256.02 on a Quadro K4100M a reported frame had dark blocks over a body in
// the upper part of the view, with four samples and with none alike; what both
// share are these copies. A graphics card keeps a coarse depth of each block of
// pixels to reject what lies behind it. Were that left as it was before the
// blit, the faces drawn next would be rejected in whole blocks, and the depth
// there would let through what lies behind the body. That is an inference from
// the report and the code: no card here has that driver.
//
// So on Linux with NVIDIA's driver of that branch or an older one (470 is the
// last for those cards) the depth is put back by drawing it: a triangle over
// the view whose fragments write the kept depth of their sample, the way every
// driver has to keep its coarse depth right. The values are the same. Every
// other driver copies as before.
//
// MITCAD_VIEWPORT_DEPTH=drawn or copied decides when set, on any driver.
//
// Plain Qt Core (app.unit, tests/viewport_depth.cpp).
#pragma once

#include <QRegularExpression>
#include <QString>

namespace mitcad {

// The last branch of NVIDIA's driver for Linux whose depth is drawn back.
inline constexpr int kLastDrawnNvidiaBranch = 470;

// The branch of NVIDIA's driver in a GL_VERSION ("4.6.0 NVIDIA 470.256.02":
// 470); 0 for any other driver.
inline int nvidiaDriverBranch(const QString& version) {
  static const QRegularExpression named(QStringLiteral("\\bNVIDIA (\\d+)\\."));
  const QRegularExpressionMatch match = named.match(version);
  return match.hasMatch() ? match.captured(1).toInt() : 0;
}

struct ViewportDepth {
  // Whether the depth is put back by drawing it.
  bool drawn = false;
  // MITCAD_VIEWPORT_DEPTH was unset, empty or one of its values.
  bool knownValue = true;
  // The session log's line; empty where nothing is out of the ordinary.
  QString line;
};

// The way for MITCAD_VIEWPORT_DEPTH's value `asked` (empty when unset) and the
// driver's GL_VERSION; `onLinux` is the platform the rule is for.
inline ViewportDepth viewportDepth(const QString& asked, const QString& version, bool onLinux) {
  ViewportDepth chosen;
  const QString value = asked.trimmed().toLower();
  if (value == QLatin1String("drawn") || value == QLatin1String("copied")) {
    chosen.drawn = value == QLatin1String("drawn");
    chosen.line = QStringLiteral("Viewport depth put back by %1 (MITCAD_VIEWPORT_DEPTH=%2)")
                      .arg(chosen.drawn ? QStringLiteral("drawing it") : QStringLiteral("copying it"), value);
    return chosen;
  }
  chosen.knownValue = value.isEmpty();
  const int branch = nvidiaDriverBranch(version);
  if (onLinux && branch > 0 && branch <= kLastDrawnNvidiaBranch) {
    chosen.drawn = true;
    chosen.line = QStringLiteral("Viewport depth put back by drawing it on NVIDIA's driver %1 (mitcad#8086); "
                                 "MITCAD_VIEWPORT_DEPTH=copied copies it")
                      .arg(branch);
  }
  return chosen;
}

} // namespace mitcad
