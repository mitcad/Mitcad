// SPDX-License-Identifier: MIT
// The Activate radio button on a selection set's component links
// (mitcad#3264, GitHub mitcad/Mitcad#1045): a BrowserPanel built from a
// snapshot with the components Rail:1 and Arm:1 and the body Lid in the set
// Favourites, Rail:1 also in Spares, and a link whose occurrence is gone.
// The component links have the radio button their occurrences' own rows
// have, off while the root is active; the body's link, the gone one and the
// sets' rows have none. One click on Rail:1's link in Favourites, with the
// radio button after the name (Classic) and in the right column (Right),
// asks to activate Rail's component (the link's node, as a click on its own
// row asks) without selecting a row; the snapshot the model sends back then
// turns the radio button on on Rail:1's own row and on both its links, and
// off on the root's.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"

#include <cstdio>
#include <cstdlib>
#include <utility>

#include <QCoreApplication>
#include <QEvent>
#include <QHash>
#include <QJsonArray>
#include <QJsonObject>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QString>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_set_activate.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kRoot = QStringLiteral("Root");
const QString kRail = QStringLiteral("Root/Rail:1");
const QString kRailLink = QStringLiteral("Root/Selection Sets/Favourites/Rail:1");
const QString kRailSpare = QStringLiteral("Root/Selection Sets/Spares/Rail:1");
const QString kArmLink = QStringLiteral("Root/Selection Sets/Favourites/Arm:1");
const QString kLidLink = QStringLiteral("Root/Selection Sets/Favourites/Lid");
const QString kGoneLink = QStringLiteral("Root/Selection Sets/Favourites/Pin:1");
const QString kFavourites = QStringLiteral("Root/Selection Sets/Favourites");

QJsonObject componentMember(const char* name, const char* occurrence, const char* component, bool exists) {
  return QJsonObject{{QStringLiteral("kind"), QStringLiteral("component")},
                     {QStringLiteral("name"), QString::fromLatin1(name)},
                     {QStringLiteral("occurrence"), QString::fromLatin1(occurrence)},
                     {QStringLiteral("component"), QString::fromLatin1(component)},
                     {QStringLiteral("exists"), exists},
                     {QStringLiteral("active"), exists}};
}

DocumentSnapshot::Occurrence occurrence(const char* uid, const char* name, const char* component) {
  DocumentSnapshot::Occurrence made;
  made.uid = QString::fromLatin1(uid);
  made.path = made.uid;
  made.name = QString::fromLatin1(name);
  made.component = QString::fromLatin1(component);
  made.visible = true;
  return made;
}

// Root (C0) with the body Lid (F1.b0); Rail:1 (O1, of C1) and Arm:1 (O2, of
// C2) in the root. Favourites links Lid, Rail:1, Arm:1 and Pin:1 (O3, of
// C3), whose occurrence is gone; Spares links Rail:1. `active` is the
// active component.
DocumentSnapshot design(const QString& active) {
  DocumentSnapshot snapshot;
  for (const auto& [uid, name] : {std::pair{"C0", "Root"}, std::pair{"C1", "Rail"}, std::pair{"C2", "Arm"}}) {
    DocumentSnapshot::Component component;
    component.uid = QString::fromLatin1(uid);
    component.name = QString::fromLatin1(name);
    snapshot.components.append(component);
  }
  snapshot.components.first().bodies << QStringLiteral("F1.b0");
  DocumentSnapshot::Body lid;
  lid.uid = QStringLiteral("F1.b0");
  lid.name = QStringLiteral("Lid");
  lid.component = QStringLiteral("C0");
  lid.visible = true;
  snapshot.bodies.insert(lid.uid, lid);
  snapshot.occurrences.append(occurrence("O1", "Rail:1", "C1"));
  snapshot.occurrences.append(occurrence("O2", "Arm:1", "C2"));
  snapshot.activeComponent = active;
  const QJsonObject lidMember{{QStringLiteral("kind"), QStringLiteral("body")},
                              {QStringLiteral("body"), QStringLiteral("F1.b0")},
                              {QStringLiteral("name"), QStringLiteral("Lid")},
                              {QStringLiteral("occurrence"), QString()},
                              {QStringLiteral("component"), QStringLiteral("C0")},
                              {QStringLiteral("exists"), true},
                              {QStringLiteral("active"), true}};
  const QJsonArray favourites{lidMember, componentMember("Rail:1", "O1", "C1", true),
                              componentMember("Arm:1", "O2", "C2", true),
                              componentMember("Pin:1", "O3", "C3", false)};
  const QJsonArray spares{componentMember("Rail:1", "O1", "C1", true)};
  snapshot.selectionSets =
      QJsonArray{QJsonObject{{QStringLiteral("name"), QStringLiteral("Favourites")},
                             {QStringLiteral("members"), favourites}},
                 QJsonObject{{QStringLiteral("name"), QStringLiteral("Spares")}, {QStringLiteral("members"), spares}}};
  return snapshot;
}

QHash<QString, BrowserPanel::PresentationRow> rowsOf(const BrowserPanel& panel) {
  QHash<QString, BrowserPanel::PresentationRow> rows;
  for (const BrowserPanel::PresentationRow& row : panel.presentationRows()) {
    rows.insert(row.node.path, row);
  }
  return rows;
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

void sendMouse(QTreeWidget* tree, QEvent::Type type, const QPoint& at) {
  QWidget* viewport = tree->viewport();
  const Qt::MouseButtons held =
      type == QEvent::MouseButtonRelease ? Qt::MouseButtons() : Qt::MouseButtons(Qt::LeftButton);
  QMouseEvent event(type, QPointF(at), QPointF(viewport->mapToGlobal(at)), Qt::LeftButton, held, Qt::NoModifier);
  QCoreApplication::sendEvent(viewport, &event);
  QCoreApplication::processEvents();
}

int middle(const QRect& rect) { return rect.left() + rect.width() / 2; }

// Which rows have the radio button and which are on.
void roleTests() {
  BrowserPanel panel;
  panel.rebuild(design(QStringLiteral("C0")), false);
  QHash<QString, BrowserPanel::PresentationRow> rows = rowsOf(panel);
  CHECK(rows.contains(kRailLink) && rows.contains(kRailSpare) && rows.contains(kArmLink));
  CHECK(rows.contains(kLidLink) && rows.contains(kGoneLink) && rows.contains(kRail));
  // The component links, as their occurrences' own rows.
  for (const QString& path : {kRail, kRailLink, kRailSpare, kArmLink}) {
    CHECK(rows.value(path).hasActivation);
    CHECK(!rows.value(path).active);
  }
  CHECK(rows.value(kRailLink).node.type == BrowserNode::Type::Component);
  CHECK(rows.value(kRailLink).node.isSetMember());
  CHECK(rows.value(kRoot).hasActivation && rows.value(kRoot).active);
  // A body's link, a link whose occurrence is gone and the sets' rows: none.
  CHECK(!rows.value(kLidLink).hasActivation);
  CHECK(!rows.value(kGoneLink).hasActivation);
  CHECK(rows.value(kGoneLink).tone == QStringLiteral("dimmed"));
  CHECK(!rows.value(kFavourites).hasActivation);
  CHECK(!rows.value(QStringLiteral("Root/Selection Sets")).hasActivation);

  // Rail's component active: its own row and both its links on, Arm's and
  // the root's off.
  panel.rebuild(design(QStringLiteral("C1")), false);
  rows = rowsOf(panel);
  CHECK(rows.value(kRail).active && rows.value(kRailLink).active && rows.value(kRailSpare).active);
  CHECK(!rows.value(kArmLink).active && !rows.value(QStringLiteral("Root/Arm:1")).active);
  CHECK(!rows.value(kRoot).active);
  CHECK(!rows.value(kGoneLink).hasActivation);
}

// One click on a link's radio button, with the button in `place`.
void clickTests(BrowserControlPlace place, const char* name) {
  BrowserPanel panel;
  panel.resize(360, 1000);
  panel.setControlPlaces(place, BrowserControlPlace::Classic);
  panel.rebuild(design(QStringLiteral("C0")), false);
  panel.show();
  QCoreApplication::processEvents();
  auto* tree = panel.findChild<QTreeWidget*>();
  CHECK(tree != nullptr);
  if (tree == nullptr) {
    return;
  }
  tree->expandAll();
  QCoreApplication::processEvents();
  QTreeWidgetItem* link = rowAt(tree, kRailLink);
  if (link == nullptr) {
    std::fprintf(stderr, "browser_set_activate.cpp: %s: no link row\n", name);
    ++failures;
    return;
  }
  tree->scrollToItem(link);
  QCoreApplication::processEvents();
  const BrowserPanel::RowPlaces linkPlaces = panel.rowPlaces(kRailLink);
  if (linkPlaces.radio.isEmpty()) {
    std::fprintf(stderr, "browser_set_activate.cpp: %s: the link has no radio button in sight\n", name);
    ++failures;
    return;
  }
  CHECK(linkPlaces.radio.left() > linkPlaces.name.right());
  // No radio button on the body's link and the gone one.
  CHECK(panel.rowPlaces(kLidLink).radio.isEmpty());
  CHECK(panel.rowPlaces(kGoneLink).radio.isEmpty());
  if (place == BrowserControlPlace::Right) {
    // The right column: the link's button where its own row's is.
    const int edge = tree->viewport()->width() - 1;
    CHECK(linkPlaces.radio.right() <= edge && linkPlaces.radio.right() >= edge - 16);
    const BrowserPanel::RowPlaces ownPlaces = panel.rowPlaces(kRail);
    CHECK(!ownPlaces.radio.isEmpty());
    CHECK(std::abs(middle(ownPlaces.radio) - middle(linkPlaces.radio)) <= 1);
  }

  int clicks = 0;
  BrowserNode asked;
  QObject::connect(&panel, &BrowserPanel::activateClicked, &panel, [&clicks, &asked](const BrowserNode& node) {
    ++clicks;
    asked = node;
  });
  tree->clearSelection();
  const QPoint at = linkPlaces.radio.center();
  sendMouse(tree, QEvent::MouseButtonPress, at);
  sendMouse(tree, QEvent::MouseButtonRelease, at);
  CHECK(clicks == 1);
  CHECK(asked.type == BrowserNode::Type::Component);
  CHECK(asked.uid == QStringLiteral("C1") && asked.occurrence == QStringLiteral("O1"));
  CHECK(asked.selectionSet == QStringLiteral("Favourites"));
  CHECK(tree->selectedItems().isEmpty());

  // The model's answer: Rail's component active.
  panel.rebuild(design(QStringLiteral("C1")), false);
  QCoreApplication::processEvents();
  const QHash<QString, BrowserPanel::PresentationRow> rows = rowsOf(panel);
  CHECK(rows.value(kRail).active && rows.value(kRailLink).active && rows.value(kRailSpare).active);
  CHECK(!rows.value(kRoot).active && !rows.value(kArmLink).active);
}

} // namespace

int browserSetActivateTests() {
  roleTests();
  clickTests(BrowserControlPlace::Classic, "Classic");
  clickTests(BrowserControlPlace::Right, "Right");
  return failures;
}

MITCAD_UNIT_TEST(browserSetActivateTests);
