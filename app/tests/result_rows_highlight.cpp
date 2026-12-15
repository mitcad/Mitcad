// SPDX-License-Identifier: MIT
// The result row highlighted from the 3D view (mitcad#4674, cloud report
// #1855): in the Floating layout's card on a dark panel, the row took the
// light theme's HoverFill under the dark theme's light text (the card's
// style sheet tinted its window a translucent mid gray, and fixed the
// palettes of the labels under it). Checked on what is drawn: the row's
// fill is HoverFill and both its labels' text is Text of the panel's
// theme, a grab of the row shows that fill and text in at least 3:1
// against it, for the main value and a group's value, on the decimal axis
// in a wide card and under its name in a narrow one; a theme change with
// the row highlighted paints the new theme's pair and the other rows take
// the new theme's text; no highlight gives the row its inherited colors
// again.
#include "UnitTests.hpp"
#include "framework/Command.hpp"
#include "framework/ResultRows.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cstdio>

#include <QApplication>
#include <QByteArray>
#include <QColor>
#include <QImage>
#include <QLabel>
#include <QLayout>
#include <QList>
#include <QPalette>
#include <QPixmap>
#include <QRect>
#include <QString>
#include <QVBoxLayout>
#include <QVariant>
#include <QWidget>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "result_rows_highlight.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QString s(const char* text) { return QString::fromUtf8(text); }

QLabel* valueLabel(const ResultRows& rows, const QString& key) {
  const QString place = QStringLiteral("Panel Test result %1").arg(key);
  for (QLabel* label : rows.findChildren<QLabel*>(QStringLiteral("commandResultValue"))) {
    if (label->property(kResultPlaceProperty).toString() == place) {
      return label;
    }
  }
  return nullptr;
}

// The row's name label: its line's other label.
QLabel* nameLabel(const QLabel* value) {
  for (QLabel* label : value->parentWidget()->findChildren<QLabel*>(QString(), Qt::FindDirectChildrenOnly)) {
    if (label != value) {
      return label;
    }
  }
  return nullptr;
}

Inspection::Value row(const QString& name, const QString& value, bool main = false) {
  Inspection::Value made;
  made.name = name;
  made.value = value;
  made.main = main;
  made.hover = true;
  return made;
}

// Measure's answer for a pair: the distance and a component, a straight
// edge's group with its length.
Inspection answer() {
  Inspection result;
  result.values = {row(s("Distance"), s("3845.493 mm"), true), row(s("\xce\x94x"), s("-120.5 mm"))};
  Inspection::Group edge;
  edge.title = s("Selection 1: straight edge");
  edge.values = {row(s("Length"), s("3845.493 mm"))};
  result.groups = {edge};
  return result;
}

void settle(QWidget& panel, int width) {
  panel.resize(width, 400);
  for (int i = 0; i < 4; ++i) {
    if (panel.layout() != nullptr) {
      panel.layout()->activate();
    }
    QApplication::processEvents();
  }
}

// The highest contrast against `fill` of any pixel of `image` inside
// `area` (in widget coordinates).
double strongestContrast(const QImage& image, const QRect& area, const QColor& fill, double ratio) {
  double best = 1.0;
  const QRect pixels(static_cast<int>(area.x() * ratio), static_cast<int>(area.y() * ratio),
                     static_cast<int>(area.width() * ratio), static_cast<int>(area.height() * ratio));
  const QRect inside = pixels.intersected(image.rect());
  for (int y = inside.top(); y <= inside.bottom(); ++y) {
    for (int x = inside.left(); x <= inside.right(); ++x) {
      QColor pixel = image.pixelColor(x, y);
      pixel.setAlpha(255);
      best = std::max(best, contrastRatio(pixel, fill));
    }
  }
  return best;
}

// The row of `key` highlighted in `dark`'s pair, as drawn.
void checkHighlighted(const ResultRows& rows, const QString& key, bool dark, int line) {
  QLabel* value = valueLabel(rows, key);
  check(value != nullptr, "the row's value label", line);
  if (value == nullptr) {
    return;
  }
  const int failed = failures;
  QLabel* name = nameLabel(value);
  QWidget* row = value->parentWidget();
  const QColor fill = themeColor(ColorRole::HoverFill, dark);
  const QColor text = themeColor(ColorRole::Text, dark);
  check(row->autoFillBackground(), "the row filled", line);
  check(row->palette().color(QPalette::Window) == fill, "the row's fill is the theme's HoverFill", line);
  check(value->palette().color(value->foregroundRole()) == text, "the value's text is the theme's Text", line);
  check(name != nullptr && name->palette().color(name->foregroundRole()) == text,
        "the name's text is the theme's Text", line);
  // What is drawn: the fill where no text is, and text that reads on it.
  const QPixmap grabbed = row->grab();
  const QImage image = grabbed.toImage();
  check(!image.isNull(), "the row grabbed", line);
  if (image.isNull()) {
    return;
  }
  const double ratio = grabbed.devicePixelRatio();
  QColor corner = image.pixelColor(image.width() - 1, 0);
  corner.setAlpha(255);
  check(corner == fill, "the row drawn in its fill", line);
  check(strongestContrast(image, value->geometry(), fill, ratio) >= 3.0, "the value's text reads on the fill",
        line);
  check(name != nullptr && strongestContrast(image, name->geometry(), fill, ratio) >= 3.0,
        "the name's text reads on the fill", line);
  if (failures != failed) {
    // What was drawn instead, and the palettes the theme was read from.
    const auto shown = [](const QColor& color) { return color.name(QColor::HexArgb).toUtf8(); };
    const QWidget* card = &rows;
    const QWidget* panel = rows.parentWidget();
    std::fprintf(stderr,
                 "result_rows_highlight.cpp:%d: wanted fill %s text %s; row fill %s (filled %d), value text %s, "
                 "name text %s, drawn corner %s; card window %s (own palette %d), panel window %s, "
                 "application window %s\n",
                 line, shown(fill).constData(), shown(text).constData(),
                 shown(row->palette().color(QPalette::Window)).constData(), row->autoFillBackground() ? 1 : 0,
                 shown(value->palette().color(value->foregroundRole())).constData(),
                 name != nullptr ? shown(name->palette().color(name->foregroundRole())).constData() : "none",
                 shown(corner).constData(), shown(card->palette().color(QPalette::Window)).constData(),
                 card->testAttribute(Qt::WA_SetPalette) ? 1 : 0,
                 panel != nullptr ? shown(panel->palette().color(QPalette::Window)).constData() : "none",
                 shown(QApplication::palette().color(QPalette::Window)).constData());
  }
}

void highlightTests() {
  const QPalette before = QApplication::palette();
  QApplication::setPalette(themePalette(true));
  {
    // A dark panel, opaque, the Floating card on it.
    QWidget panel;
    panel.setAutoFillBackground(true);
    auto* column = new QVBoxLayout(&panel);
    auto* rows = new ResultRows(QStringLiteral("Test"), &panel);
    rows->setFloatingStyle(true);
    column->addWidget(rows);
    column->addStretch(1);
    rows->set(answer());
    panel.show();
    settle(panel, 900);

    // The straight edge's length, on the decimal axis.
    CHECK(rows->valuePlace(s("1 Length")).has_value());
    rows->setHighlighted(s("1 Length"));
    QApplication::processEvents();
    checkHighlighted(*rows, s("1 Length"), true, __LINE__);
    // The pair's distance, the main value in its larger type.
    rows->setHighlighted(s("Distance"));
    QApplication::processEvents();
    checkHighlighted(*rows, s("Distance"), true, __LINE__);
    // The edge's row again, not highlighted: its inherited colors.
    QLabel* length = valueLabel(*rows, s("1 Length"));
    CHECK(length != nullptr && !length->parentWidget()->autoFillBackground());
    CHECK(length != nullptr && !length->parentWidget()->testAttribute(Qt::WA_SetPalette));

    // A theme change with the row highlighted: the light theme's pair.
    QApplication::setPalette(themePalette(false));
    settle(panel, 900);
    checkHighlighted(*rows, s("Distance"), false, __LINE__);
    // The rows not highlighted follow the theme too: the panel's text.
    CHECK(length != nullptr &&
          length->palette().color(length->foregroundRole()) == panel.palette().color(QPalette::WindowText));

    // Narrow: every value under its name, a component highlighted.
    settle(panel, 110);
    CHECK(!rows->valuePlace(s("\xce\x94x")).has_value());
    rows->setHighlighted(s("\xce\x94x"));
    QApplication::processEvents();
    checkHighlighted(*rows, s("\xce\x94x"), false, __LINE__);
    // And dark again while it stays highlighted.
    QApplication::setPalette(themePalette(true));
    settle(panel, 110);
    checkHighlighted(*rows, s("\xce\x94x"), true, __LINE__);

    // The pointer leaves the callout: every row as it was.
    rows->setHighlighted(QString());
    QApplication::processEvents();
    for (const QString& key : {s("Distance"), s("\xce\x94x"), s("1 Length")}) {
      QLabel* value = valueLabel(*rows, key);
      CHECK(value != nullptr && !value->parentWidget()->autoFillBackground());
      CHECK(value != nullptr && !value->parentWidget()->testAttribute(Qt::WA_SetPalette));
      CHECK(value != nullptr &&
            value->palette().color(value->foregroundRole()) == panel.palette().color(QPalette::WindowText));
    }
  }
  QApplication::setPalette(before);
}

} // namespace

int resultRowsHighlightTests() {
  failures = 0;
  highlightTests();
  return failures;
}

MITCAD_UNIT_TEST(resultRowsHighlightTests);
