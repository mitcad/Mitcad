// SPDX-License-Identifier: MIT
// A selection set's row while its Browser menu is open (mitcad#3262, GitHub
// mitcad/Mitcad#1041): with the body Lid in the set Favourites and the body
// Base selected, a right click on the set's row (the press and the menu's
// request) selects nothing and picks nothing, so the menu's Add Selection
// and Replace with Selection still take Base; BrowserPanel::setMenuRow then
// paints the set's row as the selected Base row is painted, in the Docked,
// the Floating Card and the Floating Rows layout, without selecting it, and
// an invalid node paints it plain again with Base still selected. A click on
// the set's row afterwards still selects its member Lid.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "framework/ChromeStyle.hpp"

#include <cstdio>

#include <QColor>
#include <QCoreApplication>
#include <QEvent>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QRect>
#include <QString>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_set_menu_row.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kSet = QStringLiteral("Root/Selection Sets/Favourites");
const QString kBase = QStringLiteral("Root/Bodies/Base");

DocumentSnapshot::Body body(const char* uid, const char* name) {
  DocumentSnapshot::Body made;
  made.uid = QString::fromLatin1(uid);
  made.name = QString::fromLatin1(name);
  made.component = QStringLiteral("C0");
  made.visible = true;
  return made;
}

// Root (C0) with the bodies Lid (F1.b0) and Base (F2.b0); the set
// Favourites holds Lid alone.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  root.bodies << QStringLiteral("F1.b0") << QStringLiteral("F2.b0");
  snapshot.components.append(root);
  snapshot.bodies.insert(QStringLiteral("F1.b0"), body("F1.b0", "Lid"));
  snapshot.bodies.insert(QStringLiteral("F2.b0"), body("F2.b0", "Base"));
  snapshot.activeComponent = QStringLiteral("C0");
  const QJsonObject lid{{QStringLiteral("kind"), QStringLiteral("body")},
                        {QStringLiteral("body"), QStringLiteral("F1.b0")},
                        {QStringLiteral("name"), QStringLiteral("Lid")},
                        {QStringLiteral("occurrence"), QString()},
                        {QStringLiteral("component"), QStringLiteral("C0")},
                        {QStringLiteral("exists"), true},
                        {QStringLiteral("active"), true}};
  snapshot.selectionSets = QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Favourites")},
                                                  {QStringLiteral("members"), QJsonArray{lid}}}};
  return snapshot;
}

// A row's path as the panel names it: its name after its parents' names.
QString pathOf(const QTreeWidgetItem* item) {
  QString path = item->text(0);
  for (const QTreeWidgetItem* parent = item->parent(); parent != nullptr; parent = parent->parent()) {
    path = parent->text(0) + QLatin1Char('/') + path;
  }
  return path;
}

QTreeWidgetItem* rowAt(QTreeWidget* tree, const QString& path) {
  for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
    if (pathOf(*it) == path) {
      return *it;
    }
  }
  return nullptr;
}

// The colour the tree paints at a point of a row where the selection shows
// and no text is: in the band's place (Docked, Floating Card) near the
// viewport's right edge at the row's middle, with the Rows background on
// the row's box above the middle of its name.
QRgb paintedAt(const BrowserPanel& panel, QTreeWidget* tree, const QString& path, bool rows) {
  QTreeWidgetItem* item = rowAt(tree, path);
  if (item == nullptr) {
    return 0;
  }
  tree->scrollToItem(item);
  QCoreApplication::processEvents();
  const QRect row = tree->visualItemRect(item);
  int x = tree->viewport()->width() - 12;
  int y = row.center().y();
  if (rows) {
    const QRect name = panel.rowPlaces(path).name;
    x = name.center().x();
    y = row.top() + 4;
  }
  const QImage image = tree->viewport()->grab().toImage();
  const qreal ratio = image.devicePixelRatio();
  return image.pixel(qRound(x * ratio), qRound(y * ratio));
}

void send(QTreeWidget* tree, QEvent::Type type, const QPoint& at) {
  const QPoint global = tree->viewport()->mapToGlobal(at);
  QMouseEvent event(type, QPointF(at), QPointF(global), Qt::RightButton,
                    type == QEvent::MouseButtonPress ? Qt::RightButton : Qt::NoButton, Qt::NoModifier);
  QCoreApplication::sendEvent(tree->viewport(), &event);
}

void layoutTests(ChromeStyle style, bool rows, const char* name) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    BrowserPanel panel;
    panel.resize(360, 720);
    panel.setRowsBackground(rows);
    panel.rebuild(design(), false);
    panel.show();
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      setChromeStyle(was);
      return;
    }
    tree->expandAll();
    QCoreApplication::processEvents();
    QTreeWidgetItem* set = rowAt(tree, kSet);
    QTreeWidgetItem* base = rowAt(tree, kBase);
    if (set == nullptr || base == nullptr) {
      std::fprintf(stderr, "browser_set_menu_row.cpp: %s: the set's or Base's row is missing\n", name);
      ++failures;
      setChromeStyle(was);
      return;
    }
    const QRgb plain = paintedAt(panel, tree, kSet, rows);

    // Base selected, as a click selects it.
    tree->setCurrentItem(base);
    QCoreApplication::processEvents();
    CHECK(base->isSelected() && !set->isSelected());
    const QRgb selected = paintedAt(panel, tree, kBase, rows);
    if (selected == plain) {
      std::fprintf(stderr, "browser_set_menu_row.cpp: %s: a selected row looks plain\n", name);
      ++failures;
    }

    // The right click on the set's row: its press and the menu's request
    // select nothing and pick nothing; the menu is asked for the set.
    int picks = 0;
    Selection picked;
    const QMetaObject::Connection pickedOnce =
        QObject::connect(&panel, &BrowserPanel::rowsPicked, &panel, [&picks, &picked](const Selection& items) {
          ++picks;
          picked = items;
        });
    BrowserNode asked;
    const QMetaObject::Connection menuOnce = QObject::connect(
        &panel, &BrowserPanel::contextMenuRequested, &panel,
        [&asked](const BrowserNode& node, const QPoint&) { asked = node; });
    tree->scrollToItem(set);
    QCoreApplication::processEvents();
    const QPoint at = tree->visualItemRect(set).center();
    send(tree, QEvent::MouseButtonPress, at);
    send(tree, QEvent::MouseButtonRelease, at);
    emit tree->customContextMenuRequested(at);
    QCoreApplication::processEvents();
    CHECK(asked.type == BrowserNode::Type::SelectionSet && asked.uid == QStringLiteral("Favourites"));
    CHECK(base->isSelected() && !set->isSelected());
    CHECK(picks == 0);

    // While its menu is open the set's row shows as the selected Base row,
    // and is not selected: Base stays the selection.
    CHECK(!panel.rowShownSelected(kSet));
    panel.setMenuRow(asked);
    QCoreApplication::processEvents();
    CHECK(panel.rowShownSelected(kSet));
    CHECK(panel.rowShownSelected(kBase));
    CHECK(!panel.rowShownSelected(QStringLiteral("Root/Bodies/Lid")));
    CHECK(base->isSelected() && !set->isSelected());
    const QRgb shown = paintedAt(panel, tree, kSet, rows);
    if (shown != selected) {
      std::fprintf(stderr, "browser_set_menu_row.cpp: %s: the menu's row does not look selected\n", name);
      ++failures;
    }
    CHECK(picks == 0);

    // The menu closed: plain again, Base still selected.
    panel.setMenuRow(BrowserNode());
    QCoreApplication::processEvents();
    CHECK(!panel.rowShownSelected(kSet));
    CHECK(base->isSelected() && !set->isSelected());
    CHECK(paintedAt(panel, tree, kSet, rows) == plain);
    CHECK(picks == 0);
    QObject::disconnect(menuOnce);

    // A node without a row takes nothing to highlight.
    BrowserNode gone = asked;
    gone.uid = QStringLiteral("Nowhere");
    gone.name = gone.uid;
    gone.path = QStringLiteral("Root/Selection Sets/Nowhere");
    panel.setMenuRow(gone);
    CHECK(!panel.rowShownSelected(kSet));

    // A click on the set's row still selects its member Lid.
    tree->setCurrentItem(set);
    QCoreApplication::processEvents();
    CHECK(picks > 0);
    CHECK(picked.size() == 1 && picked.first().kind == SelectKind::Body &&
          picked.first().owner == QStringLiteral("F1.b0"));
    QObject::disconnect(pickedOnce);
  }
  setChromeStyle(was);
}

} // namespace

int browserSetMenuRowTests() {
  failures = 0;
  layoutTests(ChromeStyle::Docked, false, "Docked");
  layoutTests(ChromeStyle::Floating, false, "Floating Card");
  layoutTests(ChromeStyle::Floating, true, "Floating Rows");
  return failures;
}
MITCAD_UNIT_TEST(browserSetMenuRowTests);
