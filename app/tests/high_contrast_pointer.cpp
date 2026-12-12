// SPDX-License-Identifier: MIT
// Preferences › Display › High-contrast pointer (mitcad#3368;
// view/PointerPreference.hpp, framework/Cursors.hpp):
// - the setting: off when nothing is saved, on and off saved and read back,
//   every window told once per change, nothing told when nothing changes;
// - Sketch pen pointer's setting beside it (mitcad#3911): off when nothing
//   is saved (mitcad#4442), saved and told the same way, independent of
//   the contrast; Sketch precision cross's (mitcad#4442) the same;
// - the 3D view's cursor choice: with the preference off the system's
//   arrow, hand and move cursor and the precision cross as before; on, the
//   high-contrast arrow at rest, the hand and the move cursor unchanged,
//   the precision cross in its high-contrast form with the same hot spot;
//   with Sketch precision cross off the arrow of the contrast in a tool;
// - the high-contrast arrow at ratio 1 and 2: 24 x 24 logical pixels drawn
//   at the ratio, its tip the hot spot at 2,2, a dark outline, the accent's
//   fill and a white halo, nothing cut off at the picture's edges;
// - the high-contrast cross at ratio 1 and 2: the same layout, gap, badge
//   and snap square as the plain one, each arm an accent core in a dark
//   rim and an opaque white halo.
#include "UnitTests.hpp"

#include <cstdio>
#include <vector>

#include <QColor>
#include <QCoreApplication>
#include <QCursor>
#include <QImage>
#include <QObject>
#include <QPixmap>
#include <QSettings>
#include <QString>
#include <QTemporaryDir>
#include <QVariant>

#include "framework/Cursors.hpp"
#include "framework/Theme.hpp"
#include "view/PointerPreference.hpp"

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "high_contrast_pointer.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kKey = QStringLiteral("view/highContrastPointer");
const QColor kDark(0x1b, 0x1e, 0x23);
const QColor kWhite(255, 255, 255);

QImage argb(const QPixmap& pixmap) { return pixmap.toImage().convertToFormat(QImage::Format_ARGB32); }

// The opaque pixels of `image` within `rect`.
int opaquePixels(const QImage& image, const QRect& rect) {
  int count = 0;
  const QRect inside = rect.intersected(image.rect());
  for (int y = inside.top(); y <= inside.bottom(); ++y) {
    for (int x = inside.left(); x <= inside.right(); ++x) {
      count += image.pixelColor(x, y).alpha() > 0 ? 1 : 0;
    }
  }
  return count;
}

void settingTests() {
  const QVariant before = QSettings().value(kKey);
  QSettings().remove(kKey);
  std::vector<bool> told;
  const QMetaObject::Connection counting = QObject::connect(
      &PointerNotifier::instance(), &PointerNotifier::changed, [&told](bool on) { told.push_back(on); });

  // Off by default; saving off changes nothing.
  CHECK(!savedHighContrastPointer());
  CHECK(!saveHighContrastPointer(false));
  CHECK(told.empty());
  // On: saved, read back, the windows told once.
  CHECK(saveHighContrastPointer(true));
  CHECK(QSettings().value(kKey).toBool());
  CHECK(savedHighContrastPointer());
  CHECK(told.size() == 1 && told.back());
  CHECK(!saveHighContrastPointer(true));
  CHECK(told.size() == 1);
  // Off again (Restore Defaults saves off).
  CHECK(saveHighContrastPointer(false));
  CHECK(!savedHighContrastPointer());
  CHECK(told.size() == 2 && !told.back());

  QObject::disconnect(counting);
  if (before.isValid()) {
    QSettings().setValue(kKey, before);
  } else {
    QSettings().remove(kKey);
  }
}

// Preferences › Display › Sketch pen pointer (mitcad#3911): off when
// nothing is saved (since mitcad#4442); on and off saved and read back (a
// new window and the next start read it), every window told once per
// change, nothing told when nothing changes, High-contrast pointer neither
// changed nor told.
void sketchPenSettingTests() {
  const QString key = QStringLiteral("view/sketchPenPointer");
  const QVariant before = QSettings().value(key);
  QSettings().remove(key);
  std::vector<bool> told;
  int contrastTold = 0;
  const QMetaObject::Connection counting = QObject::connect(
      &PointerNotifier::instance(), &PointerNotifier::sketchPenChanged, [&told](bool on) { told.push_back(on); });
  const QMetaObject::Connection contrast = QObject::connect(&PointerNotifier::instance(), &PointerNotifier::changed,
                                                            [&contrastTold](bool) { ++contrastTold; });
  const bool highContrast = savedHighContrastPointer();

  CHECK(!savedSketchPenPointer());
  CHECK(!saveSketchPenPointer(false));
  CHECK(told.empty());
  CHECK(saveSketchPenPointer(true));
  CHECK(QSettings().contains(key) && QSettings().value(key).toBool());
  CHECK(savedSketchPenPointer());
  CHECK(told.size() == 1 && told.back());
  CHECK(!saveSketchPenPointer(true));
  CHECK(told.size() == 1);
  // Off again (Restore Defaults saves off).
  CHECK(saveSketchPenPointer(false));
  CHECK(!savedSketchPenPointer());
  CHECK(told.size() == 2 && !told.back());
  CHECK(contrastTold == 0);
  CHECK(savedHighContrastPointer() == highContrast);

  QObject::disconnect(counting);
  QObject::disconnect(contrast);
  if (before.isValid()) {
    QSettings().setValue(key, before);
  } else {
    QSettings().remove(key);
  }
}

// Preferences › Display › Sketch precision cross (mitcad#4442): off when
// nothing is saved; on and off saved and read back, every window told once
// per change, nothing told when nothing changes; neither High-contrast
// pointer nor Sketch pen pointer changed or told.
void sketchCrossSettingTests() {
  const QString key = QStringLiteral("view/sketchPrecisionCross");
  const QVariant before = QSettings().value(key);
  QSettings().remove(key);
  std::vector<bool> told;
  int othersTold = 0;
  const QMetaObject::Connection counting = QObject::connect(
      &PointerNotifier::instance(), &PointerNotifier::sketchCrossChanged, [&told](bool on) { told.push_back(on); });
  const QMetaObject::Connection contrast = QObject::connect(&PointerNotifier::instance(), &PointerNotifier::changed,
                                                            [&othersTold](bool) { ++othersTold; });
  const QMetaObject::Connection pen = QObject::connect(
      &PointerNotifier::instance(), &PointerNotifier::sketchPenChanged, [&othersTold](bool) { ++othersTold; });
  const bool highContrast = savedHighContrastPointer();
  const bool penPointer = savedSketchPenPointer();

  CHECK(!savedSketchPrecisionCross());
  CHECK(!saveSketchPrecisionCross(false));
  CHECK(told.empty());
  CHECK(saveSketchPrecisionCross(true));
  CHECK(QSettings().contains(key) && QSettings().value(key).toBool());
  CHECK(savedSketchPrecisionCross());
  CHECK(told.size() == 1 && told.back());
  CHECK(!saveSketchPrecisionCross(true));
  CHECK(told.size() == 1);
  // Off again (Restore Defaults saves off).
  CHECK(saveSketchPrecisionCross(false));
  CHECK(!savedSketchPrecisionCross());
  CHECK(told.size() == 2 && !told.back());
  CHECK(othersTold == 0);
  CHECK(savedHighContrastPointer() == highContrast);
  CHECK(savedSketchPenPointer() == penPointer);

  QObject::disconnect(counting);
  QObject::disconnect(contrast);
  QObject::disconnect(pen);
  if (before.isValid()) {
    QSettings().setValue(key, before);
  } else {
    QSettings().remove(key);
  }
}

void choiceTests() {
  for (const qreal dpr : {1.0, 2.0}) {
    std::fprintf(stderr, "view cursor at ratio %g\n", dpr);
    ViewCursorState state;
    // Off: the system's cursors and the plain cross, as before.
    CHECK(viewCursor(state, dpr).shape() == Qt::ArrowCursor);
    state.drag = true;
    CHECK(viewCursor(state, dpr).shape() == Qt::SizeAllCursor);
    state.hand = ViewHand::Open;
    CHECK(viewCursor(state, dpr).shape() == Qt::OpenHandCursor);
    state.hand = ViewHand::Closed;
    CHECK(viewCursor(state, dpr).shape() == Qt::ClosedHandCursor);
    state = ViewCursorState();
    state.sketchInput = true;
    state.toolIcon = QStringLiteral("line");
    // Sketch precision cross off (the default, mitcad#4442): the arrow in
    // a sketch tool too, never Qt's cross.
    CHECK(viewCursor(state, dpr).shape() == Qt::ArrowCursor);
    state.sketchCross = true;
    const QCursor plain = viewCursor(state, dpr);
    CHECK(plain.shape() == Qt::BitmapCursor);
    CHECK(plain.pixmap().cacheKey() == precisionCursor(QStringLiteral("line"), dpr).pixmap().cacheKey());
    // On: the high-contrast arrow at rest, the same hand and move cursor.
    state = ViewCursorState();
    state.highContrast = true;
    const QCursor arrow = viewCursor(state, dpr);
    CHECK(arrow.shape() == Qt::BitmapCursor);
    CHECK(arrow.hotSpot() == pointerArrowLayout(dpr, pointerScale()).hotSpot);
    CHECK(arrow.pixmap().devicePixelRatio() == dpr);
    CHECK(arrow.pixmap().cacheKey() == pointerArrowCursor(dpr).pixmap().cacheKey()); // built once
    state.drag = true;
    CHECK(viewCursor(state, dpr).shape() == Qt::SizeAllCursor);
    state.hand = ViewHand::Closed;
    CHECK(viewCursor(state, dpr).shape() == Qt::ClosedHandCursor);
    // On in a sketch tool: without the cross the high-contrast arrow
    // (mitcad#4442); with it the high-contrast cross, the same hot spot.
    state = ViewCursorState();
    state.highContrast = true;
    state.sketchInput = true;
    state.toolIcon = QStringLiteral("line");
    CHECK(viewCursor(state, dpr).pixmap().cacheKey() == arrow.pixmap().cacheKey());
    state.sketchCross = true;
    const QCursor cross = viewCursor(state, dpr);
    CHECK(cross.shape() == Qt::BitmapCursor);
    CHECK(cross.hotSpot() == plain.hotSpot());
    CHECK(cross.pixmap().size() == plain.pixmap().size());
    CHECK(cross.pixmap().cacheKey() != plain.pixmap().cacheKey());
    state.snapping = true;
    CHECK(viewCursor(state, dpr).hotSpot() == plain.hotSpot());
    CHECK(viewCursor(state, dpr).pixmap().cacheKey() != cross.pixmap().cacheKey());
  }
}

void arrowTests() {
  const QColor accent = themeColor(ColorRole::Action, false);
  CHECK(accent == QColor(0x1a, 0x6e, 0xe0));
  for (const int ratio : {1, 2}) {
    const qreal dpr = ratio;
    std::fprintf(stderr, "high-contrast arrow at ratio %d\n", ratio);
    const PointerArrowLayout layout = pointerArrowLayout(dpr);
    const QPixmap pixmap = pointerArrowPixmap(dpr);
    const QImage image = argb(pixmap);
    // 24 x 24 logical pixels drawn at the ratio; the tip at 2,2.
    CHECK(layout.size == 24 * ratio);
    CHECK(pixmap.width() == layout.size && pixmap.height() == layout.size);
    CHECK(pixmap.devicePixelRatio() == dpr);
    CHECK(pixmap.deviceIndependentSize() == QSizeF(24, 24));
    CHECK(layout.hotSpot == QPoint(2, 2));
    // The tip pixel: the outline's, dark and opaque.
    const QColor tip = image.pixelColor(2 * ratio, 2 * ratio);
    CHECK(tip.alpha() == 255 && tip.lightness() < 160);
    // Nothing in the corner above and left of the tip's halo.
    CHECK(image.pixelColor(0, 0).alpha() == 0);
    // Down the left edge: the white halo, the dark outline, the accent.
    const int y = 10 * ratio;
    CHECK(image.pixelColor(1 * ratio, y) == kWhite);
    CHECK(image.pixelColor(2 * ratio, 6 * ratio) == kDark);
    CHECK(image.pixelColor(2 * ratio, y) == kDark);
    CHECK(image.pixelColor(5 * ratio, y) == accent);
    // Right of the diagonal: transparent past the halo.
    CHECK(image.pixelColor(20 * ratio, 5 * ratio).alpha() == 0);
    // Not cut off: the last logical row and column are empty.
    CHECK(opaquePixels(image, QRect(0, layout.size - ratio, layout.size, ratio)) == 0);
    CHECK(opaquePixels(image, QRect(layout.size - ratio, 0, ratio, layout.size)) == 0);
    // Compact: the arrow with its halo within 16 x 23 logical pixels.
    CHECK(opaquePixels(image, QRect(16 * ratio, 0, layout.size, layout.size)) == 0);
    CHECK(opaquePixels(image, QRect(0, 23 * ratio, layout.size, layout.size)) == 0);
  }
  // A larger system pointer makes a larger arrow, the tip scaled with it.
  const PointerArrowLayout large = pointerArrowLayout(1.0, 1.5);
  CHECK(large.size == 36 && large.hotSpot == QPoint(3, 3));
}

void crossTests() {
  const QColor accent = themeColor(ColorRole::Action, false);
  const QString line = QStringLiteral("line");
  for (const int ratio : {1, 2}) {
    const qreal dpr = ratio;
    std::fprintf(stderr, "high-contrast cross at ratio %d\n", ratio);
    const PrecisionCursorLayout layout = precisionCursorLayout(dpr);
    const QImage plain = argb(precisionCursorPixmap(line, dpr, false));
    const QPixmap pixmap = precisionCursorPixmap(line, dpr, false, 1.0, true);
    const QImage image = argb(pixmap);
    // The same size and layout: the hot spot in the middle of the gap.
    CHECK(pixmap.size() == QSize(layout.size, layout.size));
    CHECK(pixmap.deviceIndependentSize() == QSizeF(32, 32));
    const int w = ratio; // a layer's width
    const QPoint hot(layout.hotSpot.x() * ratio, layout.hotSpot.y() * ratio);
    CHECK(layout.gap.contains(hot));
    CHECK(opaquePixels(image, layout.gap) == 0);
    // The badge as before.
    int badgeChanged = 0;
    for (int by = layout.badge.top(); by <= layout.badge.bottom(); ++by) {
      for (int bx = layout.badge.left(); bx <= layout.badge.right(); ++bx) {
        badgeChanged += image.pixelColor(bx, by) != plain.pixelColor(bx, by) ? 1 : 0;
      }
    }
    CHECK(badgeChanged == 0);
    // The left arm across: halo, rim, core, rim, halo; its end the halo,
    // then the rim, then the core.
    const int x = layout.arms.left() + 3 * w;
    CHECK(image.pixelColor(x, hot.y()) == accent);
    CHECK(image.pixelColor(x, hot.y() - w) == kDark);
    CHECK(image.pixelColor(x, hot.y() + w) == kDark);
    CHECK(image.pixelColor(x, hot.y() - 2 * w) == kWhite);
    CHECK(image.pixelColor(x, hot.y() + 2 * w) == kWhite);
    CHECK(image.pixelColor(x, hot.y() - 3 * w).alpha() == 0);
    CHECK(image.pixelColor(layout.arms.left(), hot.y()) == kWhite);
    CHECK(image.pixelColor(layout.arms.left() + w, hot.y()) == kDark);
    CHECK(image.pixelColor(layout.arms.left() + 2 * w, hot.y()) == accent);
    // The upper arm the same way.
    const int top = layout.arms.top() + 3 * w;
    CHECK(image.pixelColor(hot.x(), top) == accent);
    CHECK(image.pixelColor(hot.x() - w, top) == kDark);
    CHECK(image.pixelColor(hot.x() + 2 * w, top) == kWhite);
    // Nothing outside the plain cross's square but the badge.
    CHECK(opaquePixels(image, QRect(0, layout.arms.bottom() + 1, layout.badge.left(), layout.size)) == 0);
    // Snapping: the hollow square in the gap as in the plain cross.
    const QImage snapped = argb(precisionCursorPixmap(line, dpr, true, 1.0, true));
    const QImage plainSnapped = argb(precisionCursorPixmap(line, dpr, true));
    CHECK(snapped.pixelColor(layout.gap.topLeft()) == plainSnapped.pixelColor(layout.gap.topLeft()));
    CHECK(snapped.pixelColor(layout.gap.bottomRight()) == kDark);
    CHECK(snapped.pixelColor(hot).alpha() == 0);
  }
}

} // namespace

int highContrastPointerTests() {
  failures = 0;
  // A settings scope of the test's own, an ini file in a temporary folder,
  // as the other settings tests have: app.unit names no organization, and
  // QSettings' Windows registry then keeps nothing (0.81.0-rc1 on Windows).
  QTemporaryDir directory;
  CHECK(directory.isValid());
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  const QSettings::Format format = QSettings::defaultFormat();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadHighContrastPointerTest"));
  QCoreApplication::setApplicationName(QStringLiteral("MitcadHighContrastPointerTest"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());
  settingTests();
  sketchPenSettingTests();
  sketchCrossSettingTests();
  choiceTests();
  arrowTests();
  crossTests();
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  QSettings::setDefaultFormat(format);
  return failures;
}
MITCAD_UNIT_TEST(highContrastPointerTests);
