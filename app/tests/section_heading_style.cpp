// SPDX-License-Identifier: MIT
// Measure's result group headers and its History header as flat section
// headings (mitcad#5665): a checkable tool button styled by
// setSectionHeadingStyle, and the result rows' group headers, are drawn the
// same unfolded (checked), folded and with the pointer over them, so no box
// or fill in any state, in the light and the dark theme; their text at 0.85
// of the card's font, DemiBold, in the quiet text's color (quietTextRole:
// TextSecondary in the Docked layout, TextHidden on the Floating one's
// see-through cards, mitcad#6416); a click still folds a group.
#include "UnitTests.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/Command.hpp"
#include "framework/ResultRows.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>

#include <QApplication>
#include <QColor>
#include <QFont>
#include <QFontMetrics>
#include <QImage>
#include <QLayout>
#include <QPalette>
#include <QPoint>
#include <QRect>
#include <QString>
#include <QToolButton>
#include <QVBoxLayout>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "section_heading_style.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QString s(const char* text) { return QString::fromUtf8(text); }

void settle(QWidget& widget) {
  for (int i = 0; i < 4; ++i) {
    if (widget.layout() != nullptr) {
      widget.layout()->activate();
    }
    QApplication::processEvents();
  }
}

// `button` as drawn on `panel` (an opaque window behind it).
QImage drawn(QWidget& panel, QToolButton* button) {
  settle(panel);
  const QRect area(button->mapTo(&panel, QPoint(0, 0)), button->size());
  return panel.grab(area).toImage();
}

int distance(const QColor& a, const QColor& b) {
  return std::abs(a.red() - b.red()) + std::abs(a.green() - b.green()) + std::abs(a.blue() - b.blue());
}

// The pixel of `image`'s text (its right part, after the arrow) that
// stands out most from `fill`.
QColor strongestText(const QImage& image, int textWidth, const QColor& fill) {
  QColor best = fill;
  double ratio = 1.0;
  const int from = std::max(0, image.width() - static_cast<int>(textWidth * image.devicePixelRatio()));
  for (int y = 0; y < image.height(); ++y) {
    for (int x = from; x < image.width(); ++x) {
      QColor pixel = image.pixelColor(x, y);
      pixel.setAlpha(255);
      const double contrast = contrastRatio(pixel, fill);
      if (contrast > ratio) {
        ratio = contrast;
        best = pixel;
      }
    }
  }
  return best;
}

// `button` a flat heading on `panel` in `dark`'s theme: drawn alike folded,
// unfolded and hovered; its text at 0.85 of `base`, DemiBold, its strongest
// pixel nearer the quiet text's color than Text.
void checkFlat(QWidget& panel, QToolButton* button, const QFont& base, bool dark, int line) {
  check(button != nullptr, "the heading", line);
  if (button == nullptr) {
    return;
  }
  const bool wasChecked = button->isChecked();
  button->setChecked(false);
  const QImage folded = drawn(panel, button);
  button->setChecked(true);
  const QImage unfolded = drawn(panel, button);
  button->setAttribute(Qt::WA_UnderMouse, true);
  const QImage hovered = drawn(panel, button);
  button->setAttribute(Qt::WA_UnderMouse, false);
  button->setChecked(wasChecked);
  check(!folded.isNull() && folded.size() == unfolded.size(), "the heading drawn", line);
  check(folded == unfolded, "no box while unfolded", line);
  check(folded == hovered, "no box under the pointer", line);

  const QFont font = button->font();
  check(font.weight() == QFont::DemiBold, "DemiBold", line);
  if (base.pointSizeF() > 0) {
    check(std::abs(font.pointSizeF() - base.pointSizeF() * 0.85) < 0.01, "0.85 of the card's size", line);
  }

  const QColor fill = panel.palette().color(QPalette::Window);
  const QColor quiet = themeColor(quietTextRole(), dark);
  const QColor text = themeColor(ColorRole::Text, dark);
  const int textWidth = QFontMetrics(font).horizontalAdvance(button->text());
  const QColor seen = strongestText(unfolded, textWidth, fill);
  check(distance(seen, quiet) < distance(seen, text), "its text in the quiet text's color", line);
  if (distance(seen, quiet) >= distance(seen, text)) {
    std::fprintf(stderr, "  %s theme: text %s, quiet %s, Text %s\n", dark ? "dark" : "light",
                 seen.name().toUtf8().constData(), quiet.name().toUtf8().constData(),
                 text.name().toUtf8().constData());
  }
}

Inspection twoGroups() {
  Inspection result;
  Inspection::Value distanceRow;
  distanceRow.name = s("Distance");
  distanceRow.value = s("40 mm");
  distanceRow.main = true;
  result.values = {distanceRow};
  for (const char* title : {"Selection 1: cylindrical face", "Selection 2: cylindrical face"}) {
    Inspection::Group group;
    group.title = s(title);
    Inspection::Value radius;
    radius.name = s("Radius");
    radius.value = s("5 mm");
    group.values = {radius};
    result.groups.push_back(group);
  }
  return result;
}

void headingTests(bool dark) {
  QApplication::setPalette(themePalette(dark));
  QWidget panel;
  panel.setAutoFillBackground(true);
  auto* column = new QVBoxLayout(&panel);

  // A bare heading, as the History's header is made.
  auto* history = new QToolButton(&panel);
  history->setText(s("History (2)"));
  history->setCheckable(true);
  history->setArrowType(Qt::DownArrow);
  setSectionHeadingStyle(history);
  column->addWidget(history, 0, Qt::AlignLeft);

  // The result rows' group headers, unfolded as they start.
  auto* rows = new ResultRows(QStringLiteral("Test"), &panel);
  rows->set(twoGroups());
  column->addWidget(rows);
  panel.resize(600, 400);
  panel.show();
  settle(panel);

  checkFlat(panel, history, panel.font(), dark, __LINE__);
  for (const char* name : {"commandResultGroup1", "commandResultGroup2"}) {
    QToolButton* header = rows->findChild<QToolButton*>(QString::fromLatin1(name));
    CHECK(header != nullptr && header->isChecked());
    checkFlat(panel, header, rows->font(), dark, __LINE__);
  }

  // A click still folds a group and opens it again.
  QToolButton* first = rows->findChild<QToolButton*>(QStringLiteral("commandResultGroup1"));
  if (first != nullptr) {
    first->click();
    settle(panel);
    CHECK(!first->isChecked() && first->arrowType() == Qt::RightArrow);
    checkFlat(panel, first, rows->font(), dark, __LINE__);
    first->click();
    settle(panel);
    CHECK(first->isChecked() && first->arrowType() == Qt::DownArrow);
  }
}

} // namespace

int sectionHeadingStyleTests() {
  failures = 0;
  const QPalette before = QApplication::palette();
  const ChromeStyle style = chromeStyle();
  for (const ChromeStyle layout : {ChromeStyle::Floating, ChromeStyle::Docked}) {
    setChromeStyle(layout);
    headingTests(false);
    headingTests(true);
  }
  setChromeStyle(style);
  QApplication::setPalette(before);
  return failures;
}

MITCAD_UNIT_TEST(sectionHeadingStyleTests);
