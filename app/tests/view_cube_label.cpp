// SPDX-License-Identifier: MIT
// The orientation cube's face names and their height (mitcad#3131, GitHub
// mitcad/Mitcad#1075): viewCubeLabelPath in view/ViewCubeLabel.hpp, the
// outline the cube's face texture fills. At 100 % (the default) it is the
// outline the cube drew before the setting; at 110, 125 and 150 % the
// letters are taller by that much, as wide as at 100 %, centred, and within
// the face. The texture is the same at every Cube Size (75 %, 100 %,
// 150 %: the face's 512 texels are drawn smaller or larger), and in the
// light and the dark glass alike (only its colours differ), so the outline
// on the texture is what every size and glass shows.
#include "UnitTests.hpp"
#include "view/ViewCubeLabel.hpp"

#include <cmath>
#include <cstdio>

#include <QFont>
#include <QPainterPath>
#include <QRectF>
#include <QString>
#include <QStringList>

namespace {

int failures = 0;

// A failed check names its file and line, then what was expected.
void check(bool condition, const QString& message, int line) {
  if (!condition) {
    std::fprintf(stderr, "view_cube_label.cpp:%d: check failed: %s\n", line, qPrintable(message));
    ++failures;
  }
}

#define CHECK(condition, message) check((condition), (message), __LINE__)

// The outline the cube drew before mitcad#3131 (app/view/ViewCube.cpp's
// faceImage until then), for the comparison at 100 %.
QPainterPath outlineBefore(const QString& label, int n) {
  QFont font;
  font.setFamilies({QStringLiteral("Segoe UI"), QStringLiteral("Helvetica Neue"), QStringLiteral("Inter"),
                    QStringLiteral("DejaVu Sans")});
  font.setStyleHint(QFont::SansSerif);
  font.setWeight(QFont::Bold);
  font.setLetterSpacing(QFont::PercentageSpacing, 106);
  constexpr double kLetters = 0.20;
  font.setPixelSize(qRound(n * kLetters));
  QPainterPath path;
  path.addText(0, 0, font, label);
  QRectF bounds = path.boundingRect();
  const double room = n * 0.86;
  if (bounds.width() > room) {
    font.setPixelSize(qRound(n * kLetters * room / bounds.width()));
    path = QPainterPath();
    path.addText(0, 0, font, label);
    bounds = path.boundingRect();
  }
  path.translate(n / 2.0 - bounds.center().x(), n / 2.0 - bounds.center().y());
  return path;
}

bool closeTo(double a, double b, double tolerance) { return std::abs(a - b) <= tolerance; }

QString describe(const QRectF& r) {
  return QStringLiteral("%1,%2 %3 x %4").arg(r.x(), 0, 'f', 2).arg(r.y(), 0, 'f', 2).arg(r.width(), 0, 'f', 2)
      .arg(r.height(), 0, 'f', 2);
}

} // namespace

int viewCubeLabelTests() {
  using namespace mitcad;
  failures = 0;

  // The choices: 100 (the default), 110, 125 and 150; nothing else.
  for (const int percent : {100, 110, 125, 150}) {
    CHECK(isCubeLabelHeight(percent), QStringLiteral("%1 % is a label height").arg(percent));
  }
  for (const int percent : {0, 50, 75, 99, 101, 120, 175, 200, -100}) {
    CHECK(!isCubeLabelHeight(percent), QStringLiteral("%1 % is not a label height").arg(percent));
  }

  // The face's texture (ViewCube.cpp's kTexture), and the room a name may
  // fill on it across and up and down.
  constexpr int face = 512;
  const double room = face * kCubeLabelRoom;
  const double margin = (face - room) / 2.0;
  constexpr double kTolerance = 0.01; // texels
  // The six names, and a long one as a translation may be (made smaller
  // to fit across, as before).
  const QStringList names{QStringLiteral("FRONT"),  QStringLiteral("BACK"), QStringLiteral("LEFT"),
                          QStringLiteral("RIGHT"),  QStringLiteral("TOP"),  QStringLiteral("BOTTOM"),
                          QStringLiteral("ABCDEFGHIJKLMNOP")};
  for (const QString& name : names) {
    const QPainterPath plain = viewCubeLabelPath(name, face, 100);
    const QRectF base = plain.boundingRect();
    CHECK(!base.isEmpty(), QStringLiteral("%1: an outline at 100 %").arg(name));
    if (base.isEmpty()) {
      continue;
    }
    // 100 %: exactly the outline drawn before the setting.
    CHECK(plain == outlineBefore(name, face), QStringLiteral("%1: at 100 % the outline as before").arg(name));
    // A value that is not a choice reads as 100 %.
    for (const int other : {0, 120, 300}) {
      CHECK(viewCubeLabelPath(name, face, other) == plain,
            QStringLiteral("%1: %2 % draws as 100 %").arg(name).arg(other));
    }
    // Across, the width fitting as before (a long name smaller, to about
    // kCubeLabelRoom of the face: its font size is rounded to a pixel).
    CHECK(base.left() >= 0.0 && base.right() <= face && base.width() <= room * 1.05,
          QStringLiteral("%1: at 100 % within the face across (%2)").arg(name, describe(base)));
    for (const int percent : {110, 125, 150}) {
      const QRectF tall = viewCubeLabelPath(name, face, percent).boundingRect();
      const QString what = QStringLiteral("%1 at %2 % (%3; at 100 % %4)").arg(name).arg(percent).arg(describe(tall),
                                                                                                    describe(base));
      // Taller by the percentage, the width as it was.
      CHECK(closeTo(tall.height(), base.height() * percent / 100.0, kTolerance),
            QStringLiteral("%1: taller by the percentage").arg(what));
      CHECK(closeTo(tall.width(), base.width(), kTolerance), QStringLiteral("%1: as wide as at 100 %").arg(what));
      CHECK(closeTo(tall.left(), base.left(), kTolerance), QStringLiteral("%1: in the same place across").arg(what));
      // Centred on the face.
      CHECK(closeTo(tall.center().x(), face / 2.0, kTolerance) && closeTo(tall.center().y(), face / 2.0, kTolerance),
            QStringLiteral("%1: centred on the face").arg(what));
      // Within the face: up and down within its room, across where it was.
      CHECK(tall.left() >= 0.0 && tall.right() <= face && tall.top() >= margin - kTolerance &&
                tall.bottom() <= face - margin + kTolerance,
            QStringLiteral("%1: within the face").arg(what));
    }
  }

  // Every face in capitals whatever case its translation has (mitcad#4264,
  // GitHub mitcad/Mitcad#1477): a lower-case or mixed one is upper-cased with
  // its accents, one in capitals and one in a script without case stay.
  const QString faces[][2] = {
      {QStringLiteral("V\u00e4nster"), QStringLiteral("V\u00c4NSTER")},
      {QStringLiteral("Botten"), QStringLiteral("BOTTEN")},
      {QStringLiteral("Kairė"), QStringLiteral("KAIRĖ")},
      {QStringLiteral("ľavá"), QStringLiteral("ĽAVÁ")},
      {QStringLiteral("\u00d6VER"), QStringLiteral("\u00d6VER")},
      {QStringLiteral("FRONT"), QStringLiteral("FRONT")},
      {QStringLiteral("ΠΙΣΩ"), QStringLiteral("ΠΙΣΩ")},
      {QStringLiteral("前"), QStringLiteral("前")},
      {QStringLiteral("오른쪽"), QStringLiteral("오른쪽")},
  };
  for (const auto& [translated, shown] : faces) {
    CHECK(viewCubeFaceName(translated) == shown,
          QStringLiteral("%1 is shown as %2, not %3").arg(translated, shown, viewCubeFaceName(translated)));
  }
  // Upper-casing makes no other outline of a name already in capitals.
  CHECK(viewCubeLabelPath(viewCubeFaceName(QStringLiteral("FRONT")), face, 100) ==
            viewCubeLabelPath(QStringLiteral("FRONT"), face, 100),
        QStringLiteral("FRONT keeps its outline"));
  return failures;
}
MITCAD_UNIT_TEST(viewCubeLabelTests);
