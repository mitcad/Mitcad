// SPDX-License-Identifier: MIT
// The texts the shared pick list paints in its rows (mitcad#5797, GitHub
// mitcad/Mitcad#1822: three equal sketch rows read "L…e", their middles
// elided together, as the list was sized by the widest row's advance
// rounded to whole pixels while its rows elide by the exact advance). The
// list of sketch editing, the 3D view's and a drawing's are one widget
// (view/PickList). Every row fits whole at many text sizes, fractional and
// whole, hinted and not: equal "Line" rows, sketch points and curves mixed
// with their qualifiers, the 3D view's names and translated labels; the
// hovered row too. Only a row longer than the 420 px cap or a narrow view's
// room is elided in its middle. On Qt's offscreen platform.
#include "UnitTests.hpp"
#include "view/PickList.hpp"

#include <QFont>
#include <QFontMetrics>
#include <QFontMetricsF>
#include <QImage>
#include <QPoint>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QWidget>

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <vector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& context) {
  if (!condition) {
    std::fprintf(stderr, "pick_list_text.cpp:%d: check failed: %s (%s)\n", line, expression,
                 context.toUtf8().constData());
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__, context)

QString describe(const QFont& font) {
  return QStringLiteral("%1 %2 %3")
      .arg(font.family(),
           font.pixelSize() > 0 ? QStringLiteral("%1px").arg(font.pixelSize())
                                : QStringLiteral("%1pt").arg(font.pointSizeF()),
           font.hintingPreference() == QFont::PreferNoHinting ? QStringLiteral("unhinted")
                                                              : QStringLiteral("hinted"));
}

// The fonts of the checks: the interface's sizes, fractional ones that the
// interface's scales give, and the larger pixel sizes of scaled screens.
std::vector<QFont> fonts(const QFont& base) {
  std::vector<QFont> all;
  for (const QFont::HintingPreference hinting : {QFont::PreferDefaultHinting, QFont::PreferNoHinting}) {
    for (int quarter = 28; quarter <= 64; ++quarter) {
      QFont font(base);
      font.setPointSizeF(quarter / 4.0);
      font.setHintingPreference(hinting);
      all.push_back(font);
    }
    for (int pixels = 11; pixels <= 32; ++pixels) {
      QFont font(base);
      font.setPixelSize(pixels);
      font.setHintingPreference(hinting);
      all.push_back(font);
    }
  }
  return all;
}

const std::vector<QStringList>& rowSets() {
  static const std::vector<QStringList> sets = {
      // The report's rows: three and then two lines over each other.
      {QStringLiteral("Line"), QStringLiteral("Line"), QStringLiteral("Line")},
      {QStringLiteral("Line"), QStringLiteral("Line")},
      // A sketch's points and curves mixed, with their qualifiers.
      {QStringLiteral("Line end"), QStringLiteral("Point (projected)"), QStringLiteral("Line"),
       QStringLiteral("Line (projected)"), QStringLiteral("Line (construction)")},
      {QStringLiteral("Line (projected)"), QStringLiteral("Line (construction)")},
      {QStringLiteral("Arc center"), QStringLiteral("Centerline"), QStringLiteral("Control Point Spline")},
      // The 3D view's and a drawing's names.
      {QStringLiteral("Body1: Face"), QStringLiteral("Sketch2: Profile"), QStringLiteral("Bracket:1: Body2: Edge"),
       QStringLiteral("Origin: XY")},
      // Translated labels.
      {QString::fromUtf16(u"Linie (Konstruktion)"), QString::fromUtf16(u"Ligne (projetée)"),
       QString::fromUtf16(u"Linia (konstrukcyjna)"), QString::fromUtf16(u"直線 (補助線)")},
  };
  return sets;
}

int pickListTextTests() {
  failures = 0;
  QWidget view;
  view.resize(1000, 800);
  const QRect area(0, 0, 1000, 800);
  const QPoint pointer(200, 200);
  mitcad::PickList list(&view);
  int widthRoundedDown = 0; // rows whose advance has a fraction under a half
  int cutBefore = 0;        // lists where the whole-pixel sizing elided a fitting row
  for (const QFont& font : fonts(view.font())) {
    list.setFont(font);
    const QFontMetricsF exact(font, &list);
    const QFontMetrics whole(font, &list);
    for (const QStringList& rows : rowSets()) {
      const QString context = QStringLiteral("%1: %2").arg(describe(font), rows.join(QStringLiteral(", ")));
      const int count = static_cast<int>(rows.size());
      list.open(rows, pointer, area, {});
      CHECK(list.rowCount() == count);
      CHECK(list.width() <= 420);
      int widest = 0;
      for (int row = 0; row < count; ++row) {
        CHECK(list.shownText(row) == rows.at(row));
        const double advance = exact.horizontalAdvance(rows.at(row));
        if (advance - std::floor(advance) > 0.0 && advance - std::floor(advance) < 0.5) {
          ++widthRoundedDown;
        }
        widest = std::max(widest, whole.horizontalAdvance(rows.at(row)));
      }
      // The sizing before (the widest whole-pixel advance), for the record:
      // the case this test guards.
      for (const QString& row : rows) {
        if (whole.elidedText(row, Qt::ElideMiddle, widest) != row) {
          ++cutBefore;
          break;
        }
      }
      // The hovered row is painted with the same text.
      list.hoverRow(count - 1);
      CHECK(list.hoveredRow() == count - 1);
      CHECK(list.shownText(count - 1) == rows.last());
      const QImage painted = list.grab().toImage();
      CHECK(!painted.isNull());
      list.dismiss();
    }
  }
  std::printf("pick_list_text: %d rows with an advance rounding down, %d lists the whole-pixel sizing cut\n",
              widthRoundedDown, cutBefore);
#ifdef Q_OS_LINUX
  // The reported case did occur. Not asked where the unit tests' font may
  // have whole-pixel advances (Windows, mitcad#6024), which round nothing.
  {
    const QString context = QStringLiteral("the whole-pixel sizing");
    CHECK(cutBefore > 0);
  }
#endif

  // A row longer than the cap: the list is 420 px wide and the row's middle
  // elided; a short row beside it stays whole.
  {
    QFont font(view.font());
    font.setPixelSize(14);
    list.setFont(font);
    const QString longName = QStringLiteral("Assembly1: Subassembly2: Bracket:1: Body2: Face").repeated(3);
    const QStringList rows = {longName, QStringLiteral("Line")};
    const QString context = QStringLiteral("long row");
    list.open(rows, pointer, area, {});
    CHECK(list.width() == 420);
    CHECK(list.shownText(0) != longName);
    // Qt elides with U+2026 when the font's first face has it, else with
    // three dots (the Windows unit tests' font).
    CHECK(list.shownText(0).contains(QChar(0x2026)) || list.shownText(0).contains(QStringLiteral("...")));
    CHECK(list.shownText(0).startsWith(QStringLiteral("Assembly1")));
    CHECK(QFontMetricsF(font, &list).horizontalAdvance(list.shownText(0)) <= 420 - 2 * (4 + 10));
    CHECK(list.shownText(1) == QStringLiteral("Line"));
    list.dismiss();
  }

  // A narrow view: the list as wide as the view lets it be, the rows that
  // do not fit there elided, those that do whole.
  {
    QFont font(view.font());
    font.setPixelSize(20);
    list.setFont(font);
    const QStringList rows = {QStringLiteral("Line (construction)"), QStringLiteral("Line")};
    const QString context = QStringLiteral("narrow view");
    const QRect narrow(0, 0, 130, 800);
    list.open(rows, QPoint(20, 200), narrow, {});
    CHECK(list.width() == 130);
    CHECK(narrow.contains(list.geometry()));
    CHECK(QFontMetricsF(font, &list).horizontalAdvance(rows.at(0)) > 130 - 2 * (4 + 10)); // too long for it
    CHECK(list.shownText(0) != rows.at(0));
    // U+2026 or three dots, as in the long row above.
    CHECK(list.shownText(0).contains(QChar(0x2026)) || list.shownText(0).contains(QStringLiteral("...")));
    CHECK(list.shownText(1) == QStringLiteral("Line"));
    list.dismiss();
  }
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(pickListTextTests);
