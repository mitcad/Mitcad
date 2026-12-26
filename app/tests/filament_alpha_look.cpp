// SPDX-License-Identifier: MIT
// A translucent filament's look in the rendered view (mitcad#6675): the
// appearance of an imported #F5DBAB80 colour, as the `appearances` query
// lists it, is drawn at its alpha's opacity (render::materialOf), an
// opaque and a clear one at theirs, and one without an alpha opaque.
#include "UnitTests.hpp"
#include "framework/Appearances.hpp"
#include "render/RenderBatch.hpp"
#include "render/RenderScene.hpp"

#include <cmath>
#include <cstdio>

#include <QJsonArray>
#include <QJsonObject>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "filament_alpha_look.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

// The imported filament's appearance as the query lists it; an alpha below
// 0 for a colour without one.
QJsonObject listed(int alpha) {
  QJsonObject look{{QStringLiteral("id"), QStringLiteral("translucent_colour")},
                   {QStringLiteral("name"), QStringLiteral("Translucent color")},
                   {QStringLiteral("library"), false},
                   {QStringLiteral("base_color"), QJsonArray{245.0 / 255.0, 219.0 / 255.0, 171.0 / 255.0}},
                   {QStringLiteral("opacity"), alpha < 0 ? 1.0 : alpha / 255.0}};
  if (alpha >= 0) {
    look.insert(QStringLiteral("filament_rgba"), true);
  }
  return look;
}

float drawnOpacity(int alpha) { return mitcad::render::materialOf(mitcad::appearanceOf(listed(alpha))).opacity; }

bool sameAs(float a, double b) { return std::abs(static_cast<double>(a) - b) < 1e-6; }

} // namespace

int filamentAlphaLookTests() {
  failures = 0;
  CHECK(sameAs(drawnOpacity(0x80), 128.0 / 255.0));
  CHECK(sameAs(drawnOpacity(0x00), 0.0));
  CHECK(sameAs(drawnOpacity(0xFF), 1.0));
  CHECK(sameAs(drawnOpacity(-1), 1.0));
  // An edited opacity is another look, so the view draws it again.
  CHECK(!mitcad::appearanceOf(listed(0x80)).sameLook(mitcad::appearanceOf(listed(0x40))));
  // The renderer's process gets the same opacity.
  const mitcad::render::MaterialData sent = mitcad::render::materialOf(
      mitcad::render::materialJson(mitcad::render::materialOf(mitcad::appearanceOf(listed(0x80)))));
  CHECK(sameAs(sent.opacity, 128.0 / 255.0));
  return failures;
}
MITCAD_UNIT_TEST(filamentAlphaLookTests);
