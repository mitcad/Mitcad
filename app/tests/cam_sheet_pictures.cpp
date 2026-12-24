// SPDX-License-Identifier: MIT
// The setup sheet's pictures (setup sheets SS4, cam/CamSheetPictures.hpp):
// the top picture looks down the work Z with the work Y up, the other from
// the front right above with the work Z up, in a turned work frame too;
// the pictures go into their places in the page as PNG data, and the
// places come out whole when there are none.
#include "UnitTests.hpp"
#include "cam/CamSheetPictures.hpp"

#include <cmath>
#include <cstdio>

#include <QByteArray>
#include <QString>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "cam_sheet_pictures.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

namespace cam = mitcad::cam;

bool near(const cam::Point3& a, const cam::Point3& b) {
  return std::abs(a[0] - b[0]) < 1e-9 && std::abs(a[1] - b[1]) < 1e-9 && std::abs(a[2] - b[2]) < 1e-9;
}

} // namespace

int camSheetPicturesTests() {
  failures = 0;
  cam::WorkFrame plain;
  plain.valid = true;
  const cam::SheetView top = cam::sheetView(plain, true);
  CHECK(near(top.direction, {0.0, 0.0, -1.0}));
  CHECK(near(top.up, {0.0, 1.0, 0.0}));
  const cam::SheetView iso = cam::sheetView(plain, false);
  const double third = 1.0 / std::sqrt(3.0);
  CHECK(near(iso.direction, {-third, third, -third}));
  CHECK(near(iso.up, {0.0, 0.0, 1.0}));

  // A work frame turned a quarter about Z: the work X along the design's Y.
  cam::WorkFrame turned;
  turned.valid = true;
  turned.x = {0.0, 1.0, 0.0};
  turned.y = {-1.0, 0.0, 0.0};
  turned.z = {0.0, 0.0, 1.0};
  const cam::SheetView turnedTop = cam::sheetView(turned, true);
  CHECK(near(turnedTop.direction, {0.0, 0.0, -1.0}));
  CHECK(near(turnedTop.up, {-1.0, 0.0, 0.0}));
  const cam::SheetView turnedIso = cam::sheetView(turned, false);
  CHECK(near(turnedIso.direction, {-third, -third, -third}));

  const QString page = QStringLiteral(
      "<h1>Plate</h1>\n<!--mitcad pictures 1--><div class=\"pictures\"><img data-mitcad-picture=\"iso-1\" alt=\"a\">"
      "<img data-mitcad-picture=\"top-1\" alt=\"b\"></div><!--/mitcad pictures 1-->\n<table></table>\n"
      "<!--mitcad pictures 2--><img data-mitcad-picture=\"iso-2\" alt=\"c\"><!--/mitcad pictures 2-->\n");
  int filled = 0;
  const QString withIso = cam::putSheetPicture(page, QStringLiteral("iso-1"), QByteArray("PNG"), &filled);
  CHECK(filled == 1);
  CHECK(withIso.contains(QStringLiteral("<img src=\"data:image/png;base64,UE5H\" alt=\"a\">")));
  CHECK(withIso.contains(QStringLiteral("data-mitcad-picture=\"top-1\"")));
  CHECK(withIso.contains(QStringLiteral("data-mitcad-picture=\"iso-2\"")));
  cam::putSheetPicture(page, QStringLiteral("side-1"), QByteArray("PNG"), &filled);
  CHECK(filled == 0);
  // One setup's places out, the other's kept.
  const QString without = cam::dropSheetPictures(page, 1);
  CHECK(without.startsWith(QStringLiteral("<h1>Plate</h1>\n<table></table>\n<!--mitcad pictures 2-->")));
  CHECK(cam::dropSheetPictures(without, 2) == QStringLiteral("<h1>Plate</h1>\n<table></table>\n"));
  CHECK(cam::dropSheetPictures(page, 7) == page);
  return failures;
}
MITCAD_UNIT_TEST(camSheetPicturesTests);
