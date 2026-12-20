// SPDX-License-Identifier: MIT
// Scroll bars on a card (mitcad#5571, framework/IconSizeStyle.hpp,
// docs/ui-conventions.md "Corners"): a scroll bar inside a Floating card
// paints no track, the card's material showing through it; the corner
// between a scroll area's two bars is not filled either; the handle is
// still drawn; on a bare card (the Browser's Rows background) the bar has a
// box of the card's material of its own; outside a card the style's own
// bar, track and all. Over Qt's portable style and over another style, on
// MitCad's dark and light palettes. And which bars count as on a card:
// GlassCard marks itself (kCardMaterialProperty), bare or not, and a
// window of its own under a card (a drop-down's list) is not on it.
#include "UnitTests.hpp"

#include <cstdio>
#include <initializer_list>
#include <memory>

#include <QApplication>
#include <QColor>
#include <QImage>
#include <QPainter>
#include <QPalette>
#include <QRect>
#include <QScrollArea>
#include <QScrollBar>
#include <QString>
#include <QStringList>
#include <QStyle>
#include <QStyleFactory>
#include <QStyleOption>
#include <QWidget>

#include "framework/GlassCard.hpp"
#include "framework/IconSizeStyle.hpp"
#include "framework/Theme.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line, const QString& what = QString()) {
  if (!condition) {
    std::fprintf(stderr, "card_scroll_bar.cpp:%d: check failed: %s %s\n", line, expression, qPrintable(what));
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)
#define CHECK_WHAT(expr, what) check((expr), #expr, __LINE__, (what))

// The key of Qt's portable style, found by its class (as WindowsTheme.cpp
// does); empty if Qt has none.
QString fusionKey() {
  const QStringList keys = QStyleFactory::keys();
  for (const QString& key : keys) {
    const std::unique_ptr<QStyle> style(QStyleFactory::create(key));
    if (style != nullptr && qstrcmp(style->metaObject()->className(), "QFusionStyle") == 0) {
      return key;
    }
  }
  return QString();
}

// A style other than the portable one that every platform's Qt has, else empty.
QString otherStyleKey() {
  const QStringList keys = QStyleFactory::keys();
  for (const QString& key : keys) {
    const std::unique_ptr<QStyle> style(QStyleFactory::create(key));
    if (style != nullptr && qstrcmp(style->metaObject()->className(), "QWindowsStyle") == 0) {
      return key;
    }
  }
  return QString();
}

constexpr int kBarWidth = 16;
constexpr int kBarHeight = 200;

// A vertical scroll bar's option over `rect` for `bar`, scrolled to the
// top, its handle a fifth of the whole.
QStyleOptionSlider barOption(const QWidget& bar, const QRect& rect, const QPalette& palette) {
  QStyleOptionSlider option;
  option.initFrom(&bar);
  option.rect = rect;
  option.palette = palette;
  option.state &= ~QStyle::State_Horizontal;
  option.orientation = Qt::Vertical;
  option.minimum = 0;
  option.maximum = 100;
  option.pageStep = 25;
  option.singleStep = 1;
  option.sliderPosition = 0;
  option.sliderValue = 0;
  option.upsideDown = false;
  option.subControls = QStyle::SC_All;
  option.activeSubControls = QStyle::SC_None;
  return option;
}

// The bar as `style` draws it for `bar` over a transparent image.
QImage drawnBar(const QStyle& style, const QWidget& bar, const QPalette& palette) {
  QImage image(kBarWidth, kBarHeight, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  const QStyleOptionSlider option = barOption(bar, image.rect(), palette);
  style.drawComplexControl(QStyle::CC_ScrollBar, &option, &painter, &bar);
  painter.end();
  return image;
}

// The opacity `style` leaves in the middle of a scroll area's corner drawn
// for `area` over a transparent image.
int drawnCornerAlpha(const QStyle& style, const QWidget& area, const QPalette& palette) {
  QImage image(16, 16, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  QStyleOption option;
  option.initFrom(&area);
  option.rect = image.rect();
  option.palette = palette;
  style.drawPrimitive(QStyle::PE_PanelScrollAreaCorner, &option, &painter, &area);
  painter.end();
  return qAlpha(image.pixel(8, 8));
}

// Places on the track, away from the handle (at the top) and the arrows
// (at the ends): its middle and its edge.
const QPoint kTrack[] = {QPoint(kBarWidth / 2, kBarHeight * 3 / 4), QPoint(1, kBarHeight / 2)};

// `style` (an IconSizeStyle over `base`) on `palette`: a bar on a card,
// on a bare card and on no card.
void drawingTests(const QString& base, const QPalette& palette, bool portable) {
  const QString name = QStringLiteral("%1, %2").arg(base, mitcad::isDarkPalette(palette)
                                                              ? QStringLiteral("dark")
                                                              : QStringLiteral("light"));
  mitcad::IconSizeStyle style(QStyleFactory::create(base));
  CHECK_WHAT(mitcad::popupBorderStyle(&style) == portable, name);

  QWidget card;
  card.setProperty(mitcad::kCardMaterialProperty, true);
  QScrollBar onCard(Qt::Vertical, &card);
  QScrollArea areaOnCard(&card);
  QWidget plain;
  QScrollBar offCard(Qt::Vertical, &plain);
  QScrollArea areaOffCard(&plain);

  // On the card's material: no track, the handle drawn.
  {
    const QImage image = drawnBar(style, onCard, palette);
    for (const QPoint& point : kTrack) {
      CHECK_WHAT(qAlpha(image.pixel(point)) == 0,
                 QStringLiteral("%1: the track at (%2, %3) on a card is painted").arg(name).arg(point.x()).arg(point.y()));
    }
    const QStyleOptionSlider option = barOption(onCard, image.rect(), palette);
    const QRect handle = style.subControlRect(QStyle::CC_ScrollBar, &option, QStyle::SC_ScrollBarSlider, &onCard);
    CHECK_WHAT(!handle.isEmpty() && qAlpha(image.pixel(handle.center())) > 0,
               name + QStringLiteral(": no handle on a card"));
    CHECK_WHAT(drawnCornerAlpha(style, areaOnCard, palette) == 0, name + QStringLiteral(": the corner on a card is filled"));
  }

  // On a bare card: a box of the material behind the bar, translucent as
  // the card's material is.
  card.setProperty(mitcad::kCardMaterialProperty, false);
  {
    const QImage image = drawnBar(style, onCard, palette);
    const int alpha = qAlpha(image.pixel(kTrack[0]));
    CHECK_WHAT(alpha > 0 && alpha < 255,
               QStringLiteral("%1: the bare card's box behind the bar has opacity %2").arg(name).arg(alpha));
    CHECK_WHAT(drawnCornerAlpha(style, areaOnCard, palette) == 0,
               name + QStringLiteral(": the corner on a bare card is filled"));
  }

  // On no card: the style's own track and corner.
  {
    const QImage image = drawnBar(style, offCard, palette);
    CHECK_WHAT(qAlpha(image.pixel(kTrack[0])) > 0, name + QStringLiteral(": the style's track is not drawn off a card"));
    CHECK_WHAT(drawnCornerAlpha(style, areaOffCard, palette) > 0,
               name + QStringLiteral(": the style's corner is not drawn off a card"));
  }
}

// Which widgets are on a card: a GlassCard's, bare or not; a window of its
// own under it is not.
void markTests() {
  QWidget plain;
  QScrollBar offCard(Qt::Vertical, &plain);
  CHECK(mitcad::cardScrollBarBack(&offCard) == mitcad::CardScrollBarBack::None);
  CHECK(mitcad::cardScrollBarBack(nullptr) == mitcad::CardScrollBarBack::None);

  mitcad::GlassCard card;
  auto* content = new QWidget;
  auto* bar = new QScrollBar(Qt::Vertical, content);
  card.setContent(content);
  CHECK(mitcad::cardScrollBarBack(bar) == mitcad::CardScrollBarBack::Material);
  CHECK(mitcad::cardScrollBarBack(&card) == mitcad::CardScrollBarBack::Material);
  card.setBare(true);
  CHECK(mitcad::cardScrollBarBack(bar) == mitcad::CardScrollBarBack::Box);
  card.setBare(false);
  CHECK(mitcad::cardScrollBarBack(bar) == mitcad::CardScrollBarBack::Material);

  // A popup under the card (a drop-down's list) paints its own panel.
  QWidget popup(content, Qt::Popup);
  QScrollBar inPopup(Qt::Vertical, &popup);
  CHECK(mitcad::cardScrollBarBack(&inPopup) == mitcad::CardScrollBarBack::None);
}

} // namespace

int cardScrollBarTests() {
  const QPalette keptPalette = QApplication::palette();
  markTests();
  const QString portable = fusionKey();
  CHECK(!portable.isEmpty());
  for (const bool dark : {true, false}) {
    const QPalette palette = mitcad::themePalette(dark);
    QApplication::setPalette(palette);
    if (!portable.isEmpty()) {
      drawingTests(portable, palette, true);
    }
    const QString other = otherStyleKey();
    if (!other.isEmpty()) {
      drawingTests(other, palette, false);
    }
  }
  QApplication::setPalette(keptPalette);
  return failures;
}
MITCAD_UNIT_TEST(cardScrollBarTests);
