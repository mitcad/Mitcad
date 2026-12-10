// SPDX-License-Identifier: MIT
// A hidden Browser row's faded icon (mitcad#4126, GitHub mitcad/Mitcad#1410):
// a BrowserPanel with a shown and a hidden body in its Bodies folder, in the
// Docked and the Floating layout, on the light and the dark theme. The
// hidden body's row paints its item icon at 40% opacity, as the dimmed
// light bulb, and keeps its name's TextHidden and its closed eye unfaded;
// the shown body's row paints its icon whole. The History list's rows,
// which borrow the Browser's painting (browserRows::installDelegate), keep
// their icons whole.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/BrowserRows.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/Icons.hpp"
#include "framework/Theme.hpp"

#include <algorithm>
#include <cstdio>

#include <QAbstractItemModel>
#include <QAbstractItemView>
#include <QApplication>
#include <QColor>
#include <QIcon>
#include <QImage>
#include <QModelIndex>
#include <QPainter>
#include <QPalette>
#include <QPixmap>
#include <QRect>
#include <QSize>
#include <QStyleOptionViewItem>
#include <QStyledItemDelegate>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QtGlobal>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_hidden_icon.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

constexpr int kSide = 16;

// The delegates' protected initStyleOption, named through a class that
// makes it public; called on the browser's delegate, it is that delegate's
// own (virtual).
struct StyleOptionAccess : QStyledItemDelegate {
  using QStyledItemDelegate::initStyleOption;
};
using InitStyleOption = void (QStyledItemDelegate::*)(QStyleOptionViewItem*, const QModelIndex&) const;

// A row's decoration as its delegate paints it: the option's icon (the
// light bulb and the item's icon after it, Classic) painted at 16 px on a
// transparent image, and the name's colour.
struct Painted {
  QImage decoration;
  QColor text;
  QString bulb;
};

Painted paintedRow(const QAbstractItemView* view, const QModelIndex& index) {
  Painted found;
  const auto* delegate = qobject_cast<const QStyledItemDelegate*>(view->itemDelegate());
  CHECK(delegate != nullptr);
  if (delegate == nullptr || !index.isValid()) {
    return found;
  }
  QStyleOptionViewItem option;
  option.initFrom(view);
  option.widget = view;
  option.decorationSize = QSize(kSide, kSide);
  const InitStyleOption initStyleOption = &StyleOptionAccess::initStyleOption;
  (delegate->*initStyleOption)(&option, index);
  found.text = option.palette.color(QPalette::Text);
  found.bulb = option.icon.name();
  found.decoration = QImage(option.decorationSize, QImage::Format_ARGB32_Premultiplied);
  found.decoration.fill(Qt::transparent);
  QPainter painter(&found.decoration);
  option.icon.paint(&painter, QRect(QPoint(), option.decorationSize), Qt::AlignCenter, QIcon::Normal, QIcon::Off);
  painter.end();
  return found;
}

// The most opaque pixel's alpha in the columns [left, left + width) of an
// image.
int maxAlpha(const QImage& image, int left, int width) {
  int best = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = std::max(0, left); x < std::min(image.width(), left + width); ++x) {
      best = std::max(best, image.pixelColor(x, y).alpha());
    }
  }
  return best;
}

// The item's icon: the decoration's last 16 px; the light bulb: its first.
int iconAlpha(const Painted& row) { return maxAlpha(row.decoration, row.decoration.width() - kSide, kSide); }
int bulbAlpha(const Painted& row) { return maxAlpha(row.decoration, 0, kSide); }

// An icon theme or none: an opaque square, so that the fade is measured.
QIcon solidIcon() {
  QPixmap square(kSide, kSide);
  square.fill(QColor(200, 60, 40));
  return QIcon(square);
}

// A themed icon painted alone at 16 px, as the light bulb paints it.
int themedAlpha(const QString& name) {
  QImage image(kSide, kSide, QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  QPainter painter(&image);
  themeIcon(name).paint(&painter, image.rect(), Qt::AlignCenter, QIcon::Normal, QIcon::Off);
  painter.end();
  return maxAlpha(image, 0, kSide);
}

// The first row with this name, anywhere in the tree.
QModelIndex rowNamed(const QTreeWidget* tree, const QString& name) {
  const QAbstractItemModel* model = tree->model();
  const QModelIndexList found =
      model->match(model->index(0, 0), Qt::DisplayRole, name, 1, Qt::MatchExactly | Qt::MatchRecursive);
  return found.isEmpty() ? QModelIndex() : found.first();
}

DocumentSnapshot::Body body(const QString& uid, const QString& name, bool visible) {
  DocumentSnapshot::Body made;
  made.uid = uid;
  made.name = name;
  made.component = QStringLiteral("C0");
  made.visible = visible;
  return made;
}

// The reporter's case: the root's Bodies folder with Bracket shown and
// Bracket split hidden.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F1.b0") << QStringLiteral("F2.b0");
  snapshot.components.append(root);
  snapshot.bodies.insert(QStringLiteral("F1.b0"), body(QStringLiteral("F1.b0"), QStringLiteral("Bracket"), true));
  snapshot.bodies.insert(QStringLiteral("F2.b0"),
                         body(QStringLiteral("F2.b0"), QStringLiteral("Bracket split"), false));
  snapshot.activeComponent = QStringLiteral("C0");
  return snapshot;
}

void report(const char* layout, bool dark, const char* what, int value) {
  std::fprintf(stderr, "browser_hidden_icon.cpp: %s, %s theme: %s (%d)\n", layout, dark ? "dark" : "light", what,
               value);
  ++failures;
}

void panelTests(ChromeStyle style, const char* layout, bool dark) {
  const ChromeStyle was = chromeStyle();
  const QPalette before = QApplication::palette();
  setChromeStyle(style);
  QApplication::setPalette(themePalette(dark));
  {
    BrowserPanel panel;
    panel.rebuild(design(), false);
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree != nullptr) {
      const QModelIndex shownRow = rowNamed(tree, QStringLiteral("Bracket"));
      const QModelIndex hiddenRow = rowNamed(tree, QStringLiteral("Bracket split"));
      CHECK(shownRow.isValid());
      CHECK(hiddenRow.isValid());
      // The real icons, then an opaque square in their place, whose 40% is
      // exact whatever the icon theme draws.
      const int realShown = iconAlpha(paintedRow(tree, shownRow));
      const int realHidden = iconAlpha(paintedRow(tree, hiddenRow));
      if (realShown > 0 && realHidden >= realShown) {
        report(layout, dark, "the hidden body's own icon is not fainter than the shown one's", realHidden);
      }
      tree->model()->setData(shownRow, solidIcon(), Qt::DecorationRole);
      tree->model()->setData(hiddenRow, solidIcon(), Qt::DecorationRole);
      const Painted shown = paintedRow(tree, shownRow);
      const Painted hidden = paintedRow(tree, hiddenRow);

      // The shown body: the icon whole, the open eye, the plain name.
      if (iconAlpha(shown) != 255) {
        report(layout, dark, "the shown body's icon is not whole", iconAlpha(shown));
      }
      CHECK(shown.bulb == QStringLiteral("eye"));
      // The hidden body: the icon at 40% (255 * 0.4 = 102), the closed eye
      // as it is, the name in TextHidden, apart from the shown name.
      if (qAbs(iconAlpha(hidden) - 102) > 3) {
        report(layout, dark, "the hidden body's icon is not faded to 40%", iconAlpha(hidden));
      }
      CHECK(hidden.bulb == QStringLiteral("eye-off"));
      if (bulbAlpha(hidden) != themedAlpha(QStringLiteral("eye-off"))) {
        report(layout, dark, "the hidden body's eye is faded", bulbAlpha(hidden));
      }
      CHECK(hidden.text != shown.text);
      CHECK(hidden.text.rgb() == themeColor(ColorRole::TextHidden, dark).rgb());
    }
  }
  QApplication::setPalette(before);
  setChromeStyle(was);
}

// The History list's rows (installDelegate, mitcad#2427): a gray
// (rolled-back) row's icon as it was, whole.
void historyListTests(ChromeStyle style, const char* layout) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    QTreeWidget list;
    browserRows::installDelegate(&list);
    auto* row = new QTreeWidgetItem(&list, QStringList{QStringLiteral("Extrude1")});
    row->setIcon(0, solidIcon());
    row->setData(0, browserRows::kTextRole, static_cast<int>(ColorRole::TextHidden));
    const Painted painted = paintedRow(&list, list.model()->index(0, 0));
    const int alpha = maxAlpha(painted.decoration, 0, painted.decoration.width());
    if (alpha != 255) {
      report(layout, false, "a History list row's icon is faded", alpha);
    }
  }
  setChromeStyle(was);
}

} // namespace

int browserHiddenIconTests() {
  for (const bool dark : {false, true}) {
    panelTests(ChromeStyle::Docked, "Docked", dark);
    panelTests(ChromeStyle::Floating, "Floating", dark);
  }
  historyListTests(ChromeStyle::Docked, "Docked");
  historyListTests(ChromeStyle::Floating, "Floating");
  return failures;
}

MITCAD_UNIT_TEST(browserHiddenIconTests);
