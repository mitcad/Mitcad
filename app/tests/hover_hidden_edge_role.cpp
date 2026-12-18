// SPDX-License-Identifier: MIT
// Shaded with Hidden Edges on Hover's hidden edges (mitcad#5425, GitHub
// mitcad/Mitcad#1712, docs/ui-conventions.md's role table, HoverHiddenEdge):
// the revealed body's edges behind its faces read at least 3:1 on the
// body's faces and on the hovered face's tint, with the default Hover color
// and with light ones, on the light and the dark view backgrounds (the
// body's faces are the same on both); apart from the edges in sight (Edge,
// the default Body edge color) and from the selection's blue. The
// Solid Line hidden edges' role (HiddenEdgeSolid) read only 2.7:1 on the
// default Hover color's tint.
#include "UnitTests.hpp"
#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

#include <QColor>
#include <QString>

#include "framework/Theme.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& what = QString()) {
  if (!condition) {
    std::fprintf(stderr, "hover_hidden_edge_role.cpp:%d: check failed: %s %s\n", line, expression,
                 qPrintable(what));
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// How far apart two hues are, in degrees (0 to 180).
double hueDistance(const QColor& a, const QColor& b) {
  const double d = std::abs(a.hsvHueF() - b.hsvHueF()) * 360.0;
  return std::min(d, 360.0 - d);
}

// `over` blended over `under` at `opacity`, channel by channel.
QColor blend(const QColor& under, const QColor& over, double opacity) {
  const auto mix = [opacity](int a, int b) { return static_cast<int>(std::lround(a + (b - a) * opacity)); };
  return QColor(mix(under.red(), over.red()), mix(under.green(), over.green()), mix(under.blue(), over.blue()));
}

void hoverHiddenEdgeContrast() {
  const QColor edge = viewColor(ColorRole::HoverHiddenEdge, false);
  // One value: the lines lie on the body's faces, which keep their colour
  // on either background.
  CHECK(viewColor(ColorRole::HoverHiddenEdge, true) == edge);
  CHECK(viewColor(ColorRole::Body, true) == viewColor(ColorRole::Body, false));
  for (const bool dark : {false, true}) {
    const QColor faces = viewColor(ColorRole::Body, dark);
    check(contrastRatio(edge, faces) >= 3.0, "contrastRatio(edge, faces) >= 3.0", __LINE__, faces.name());
    // The hovered face: the face's hover over it at half opacity
    // (OcctViewer's kHoverTransparency, 0.5), in the default Hover color
    // and in light ones a user may choose in Preferences › Display.
    const std::vector<QColor> hovers = {viewColor(ColorRole::Hover, dark), QColor(0xff, 0xc8, 0xff),
                                        QColor(0xff, 0xf5, 0x9d), QColor(0xb9, 0xf6, 0xca), QColor(0xff, 0xff, 0xff)};
    for (const QColor& hover : hovers) {
      const QColor tint = blend(faces, hover, 0.5);
      check(contrastRatio(edge, tint) >= 3.0, "contrastRatio(edge, tint) >= 3.0", __LINE__,
            hover.name() + QStringLiteral(" over ") + tint.name());
    }
  }
  // The role it replaces there did not reach it on the default Hover
  // color's tint: the reason for a role of its own.
  const QColor defaultTint = blend(viewColor(ColorRole::Body, false), viewColor(ColorRole::Hover, false), 0.5);
  CHECK(contrastRatio(viewColor(ColorRole::HiddenEdgeSolid, false), defaultTint) < 3.0);
}

void hoverHiddenEdgeApart() {
  const QColor hidden = viewColor(ColorRole::HoverHiddenEdge, false);
  for (const bool dark : {false, true}) {
    // From the edges in sight (the default Body edge color): in hue and
    // saturation, and in colour.
    const QColor inSight = viewColor(ColorRole::Edge, dark);
    CHECK(hidden.hsvSaturationF() >= 0.5 && inSight.hsvSaturationF() < 0.2);
    const double apart = std::hypot(std::hypot(hidden.red() - inSight.red(), hidden.green() - inSight.green()),
                                     hidden.blue() - inSight.blue());
    CHECK(apart >= 50.0);
    // From the Hover color's magenta and the selection's blue.
    CHECK(hueDistance(hidden, viewColor(ColorRole::Hover, dark)) >= 45.0);
    CHECK(hueDistance(hidden, viewColor(ColorRole::Select, dark)) >= 25.0);
    CHECK(hueDistance(hidden, viewColor(ColorRole::SelectLine, dark)) >= 25.0);
  }
  // Not one of the other hidden-edge looks.
  CHECK(hidden != viewColor(ColorRole::HiddenEdgeSolid, false));
  CHECK(hidden != viewColor(ColorRole::HiddenEdge, false));
}

} // namespace

int hoverHiddenEdgeRoleTests() {
  failures = 0;
  hoverHiddenEdgeContrast();
  hoverHiddenEdgeApart();
  return failures;
}
MITCAD_UNIT_TEST(hoverHiddenEdgeRoleTests);
