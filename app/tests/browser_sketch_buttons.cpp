// SPDX-License-Identifier: MIT
// Sketch buttons on the Browser's feature rows (mitcad#3199, GitHub
// mitcad/Mitcad#676): the two preferences (off and a double-click without a
// saved choice, saved and read back, the windows told once per change,
// carried by settings export and import), and a BrowserPanel's rows in the
// Docked, the Floating Card and the Floating Rows layout with Show used
// sketches under their features on: no button on a feature without sketches
// under it, one on a feature with one sketch, one each on a feature with two
// and on each feature of a shared sketch, all on folded rows; the buttons
// after the whole name with the lead gap; a narrow row's list button, its
// name still there to select the feature by; a double-click on a button
// opening its sketch row (the sketch under that feature) and its first click
// opening nothing; with a single click, the click opening it; a right click
// giving the sketch row's menu; no button's click or right click selecting a
// row, a click on the name selecting the feature; the buttons off, the rows
// as before. The sketches' Show eyes (mitcad#7398, GitHub
// mitcad/Mitcad#2016): one after each button, with the rows' eyes in either
// place, none beside the list's button, for which their width counts; a
// click asks for its sketch row's eye and opens, selects and unfolds
// nothing; a sketch shown elsewhere repaints the eye on the folded row.
#include "UnitTests.hpp"
#include "browser/BrowserPanel.hpp"
#include "browser/BrowserPreferences.hpp"
#include "framework/ChromeStyle.hpp"
#include "framework/SettingsTransfer.hpp"

#include <cstdio>
#include <memory>
#include <utility>

#include <QApplication>
#include <QCoreApplication>
#include <QEvent>
#include <QImage>
#include <QMouseEvent>
#include <QObject>
#include <QPaintEvent>
#include <QPixmap>
#include <QPoint>
#include <QPointF>
#include <QRect>
#include <QRegion>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QVector>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "browser_sketch_buttons.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

const QString kButtonsKey = QStringLiteral("browser/sketchButtons");
const QString kClickKey = QStringLiteral("browser/sketchButtonClick");

// What the settings file holds now, as the next start reads it.
QVariant savedValue(const QString& key) {
  QSettings settings;
  settings.sync();
  return settings.value(key);
}

void preferenceTests() {
  int told = 0;
  const QMetaObject::Connection counting =
      QObject::connect(&BrowserPreferencesNotifier::instance(), &BrowserPreferencesNotifier::sketchButtonsChanged,
                       [&told] { ++told; });

  // The defaults: off, a double-click, nothing saved.
  CHECK(!QSettings().contains(kButtonsKey));
  CHECK(!QSettings().contains(kClickKey));
  CHECK(!browserSketchButtons());
  CHECK(browserSketchButtonClick() == SketchButtonClick::Double);

  // On saved and read back; the windows told once per change.
  setBrowserSketchButtons(true);
  CHECK(savedValue(kButtonsKey).toBool());
  CHECK(browserSketchButtons());
  CHECK(told == 1);
  setBrowserSketchButtons(true); // no change
  CHECK(told == 1);

  // A single click, saved by its word, and back.
  setBrowserSketchButtonClick(SketchButtonClick::Single);
  CHECK(savedValue(kClickKey).toString() == QStringLiteral("single"));
  CHECK(browserSketchButtonClick() == SketchButtonClick::Single);
  CHECK(told == 2);
  setBrowserSketchButtonClick(SketchButtonClick::Double);
  CHECK(savedValue(kClickKey).toString() == QStringLiteral("double"));
  CHECK(told == 3);
  CHECK(sketchButtonClickFromId(QStringLiteral("triple")) == SketchButtonClick::Double);
  CHECK(sketchButtonClickId(SketchButtonClick::Single) == QStringLiteral("single"));

  // Off again (Restore Defaults saves off and a double-click).
  setBrowserSketchButtons(false);
  CHECK(savedValue(kButtonsKey).isValid() && !savedValue(kButtonsKey).toBool());
  CHECK(!browserSketchButtons());
  CHECK(told == 4);

  // Saved over no choice (Restore Defaults on fresh settings): written, the
  // windows not told.
  QSettings().remove(kButtonsKey);
  QSettings().remove(kClickKey);
  setBrowserSketchButtons(false);
  setBrowserSketchButtonClick(SketchButtonClick::Double);
  CHECK(QSettings().contains(kButtonsKey));
  CHECK(QSettings().contains(kClickKey));
  CHECK(told == 4);
  QSettings().remove(kButtonsKey);
  QSettings().remove(kClickKey);

  // Settings export and import carry them, with the other preferences.
  CHECK(settingsGroupOf(kButtonsKey) == QStringLiteral("preferences"));
  CHECK(settingsGroupOf(kClickKey) == QStringLiteral("preferences"));
  QObject::disconnect(counting);
}

DocumentSnapshot::Feature timelineFeature(const QString& uid, const QString& name, const QString& type, int index,
                                          const QStringList& sketches = {}) {
  DocumentSnapshot::Feature made;
  made.uid = uid;
  made.name = name;
  made.type = type;
  made.status = QStringLiteral("ok");
  made.component = QStringLiteral("C0");
  made.index = index;
  made.sketches = sketches;
  return made;
}

// The name of the feature with two sketches: long, so that a narrow row
// has no room for a button each beside it.
const QString kSweepName = QStringLiteral("Sweep along the rail of the long frame");

// Sketch1 (F1) used by Extrude1 (F2) and Extrude2 (F3); Sketch2 (F4) and
// Sketch3 (F5) by the sweep (F8, its profile and its path), Sketch3 by
// Extrude3 (F6) as well; Fillet1 (F7) uses no sketch. The bodies in the root.
DocumentSnapshot design() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  for (const char* uid : {"F2.b0", "F3.b0", "F6.b0", "F8.b0"}) {
    DocumentSnapshot::Body body;
    body.uid = QString::fromLatin1(uid);
    body.name = QStringLiteral("Body ") + body.uid;
    body.component = root.uid;
    body.visible = true;
    snapshot.bodies.insert(body.uid, body);
    root.bodies << body.uid;
  }
  snapshot.components.append(root);
  const QString sketch = QStringLiteral("sketch");
  const QString extrude = QStringLiteral("extrude");
  const QString f1 = QStringLiteral("F1");
  const QString f4 = QStringLiteral("F4");
  const QString f5 = QStringLiteral("F5");
  snapshot.features.append(timelineFeature(f1, QStringLiteral("Sketch1"), sketch, 0));
  snapshot.features.append(timelineFeature(QStringLiteral("F2"), QStringLiteral("Extrude1"), extrude, 1, {f1}));
  snapshot.features.append(timelineFeature(QStringLiteral("F3"), QStringLiteral("Extrude2"), extrude, 2, {f1}));
  snapshot.features.append(timelineFeature(f4, QStringLiteral("Sketch2"), sketch, 3));
  snapshot.features.append(timelineFeature(f5, QStringLiteral("Sketch3"), sketch, 4));
  snapshot.features.append(timelineFeature(QStringLiteral("F6"), QStringLiteral("Extrude3"), extrude, 5, {f5}));
  snapshot.features.append(timelineFeature(QStringLiteral("F7"), QStringLiteral("Fillet1"), QStringLiteral("fillet"), 6));
  snapshot.features.append(
      timelineFeature(QStringLiteral("F8"), kSweepName, QStringLiteral("sweep"), 7, {f4, f5, f4}));
  snapshot.marker = 8;
  snapshot.activeComponent = QStringLiteral("C0");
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

const QString kFeatures = QStringLiteral("Root/Features");
const QString kExtrude1 = QStringLiteral("Root/Features/Extrude1");
const QString kExtrude2 = QStringLiteral("Root/Features/Extrude2");
const QString kExtrude3 = QStringLiteral("Root/Features/Extrude3");
const QString kFillet = QStringLiteral("Root/Features/Fillet1");
const QString kSweep = QStringLiteral("Root/Features/") + kSweepName;

// The root and its Features folder open, every feature row folded: the
// sketches under the features out of sight.
void foldFeatures(QTreeWidget* tree) {
  tree->collapseAll();
  for (const QString& path : {QStringLiteral("Root"), kFeatures}) {
    if (QTreeWidgetItem* item = rowAt(tree, path)) {
      tree->expandItem(item);
    }
  }
  QCoreApplication::processEvents();
}

void sendMouse(QTreeWidget* tree, QEvent::Type type, const QPoint& at, Qt::MouseButton button) {
  QWidget* viewport = tree->viewport();
  const Qt::MouseButtons held = type == QEvent::MouseButtonRelease ? Qt::MouseButtons() : Qt::MouseButtons(button);
  QMouseEvent event(type, QPointF(at), QPointF(viewport->mapToGlobal(at)), button, held, Qt::NoModifier);
  QCoreApplication::sendEvent(viewport, &event);
  QCoreApplication::processEvents();
}

void click(QTreeWidget* tree, const QPoint& at, Qt::MouseButton button = Qt::LeftButton) {
  sendMouse(tree, QEvent::MouseButtonPress, at, button);
  sendMouse(tree, QEvent::MouseButtonRelease, at, button);
}

void doubleClick(QTreeWidget* tree, const QPoint& at) {
  click(tree, at);
  sendMouse(tree, QEvent::MouseButtonDblClick, at, Qt::LeftButton);
  sendMouse(tree, QEvent::MouseButtonRelease, at, Qt::LeftButton);
}

// What of a widget was painted while it is watched.
class PaintWatch : public QObject {
public:
  explicit PaintWatch(QWidget* widget) { widget->installEventFilter(this); }
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Paint) {
      m_painted += static_cast<QPaintEvent*>(event)->region();
    }
    return QObject::eventFilter(watched, event);
  }
  bool covers(const QRect& rect) const { return QRegion(rect).subtracted(m_painted).isEmpty(); }

private:
  QRegion m_painted;
};

// The paths of the selected rows.
QStringList selectedPaths(QTreeWidget* tree) {
  QStringList paths;
  for (QTreeWidgetItem* item : tree->selectedItems()) {
    paths << pathOf(item);
  }
  return paths;
}

void panelTests(ChromeStyle style, bool rows, const char* name) {
  const ChromeStyle was = chromeStyle();
  setChromeStyle(style);
  {
    BrowserPanel panel;
    panel.resize(900, 640);
    panel.setRowsBackground(rows);
    panel.setConsumeSketches(true);
    panel.rebuild(design(), false);
    panel.show();
    auto* tree = panel.findChild<QTreeWidget*>();
    CHECK(tree != nullptr);
    if (tree == nullptr) {
      setChromeStyle(was);
      return;
    }
    foldFeatures(tree);
    for (const QString& path : {kExtrude1, kExtrude2, kExtrude3, kFillet, kSweep}) {
      if (rowAt(tree, path) == nullptr || panel.rowPlaces(path).name.isEmpty()) {
        std::fprintf(stderr, "browser_sketch_buttons.cpp: %s: no row %s in sight\n", name, qPrintable(path));
        ++failures;
        setChromeStyle(was);
        return;
      }
    }
    // The sketches under the folded features are out of sight.
    CHECK(panel.rowPlaces(kExtrude1 + QStringLiteral("/Sketch1")).name.isEmpty());

    // Off, the default: no buttons.
    CHECK(!panel.sketchButtons());
    for (const QString& path : {kExtrude1, kExtrude3, kSweep}) {
      CHECK(panel.rowPlaces(path).sketches.isEmpty());
    }

    // On: a button for each sketch under a feature, after its whole name a
    // wide gap on; none on Fillet1, which uses no sketch.
    panel.setSketchButtons(true, SketchButtonClick::Double);
    CHECK(panel.sketchButtons());
    CHECK(panel.sketchButtonClick() == SketchButtonClick::Double);
    QCoreApplication::processEvents();
    const BrowserPanel::RowPlaces extrude1 = panel.rowPlaces(kExtrude1);
    const BrowserPanel::RowPlaces extrude2 = panel.rowPlaces(kExtrude2);
    const BrowserPanel::RowPlaces extrude3 = panel.rowPlaces(kExtrude3);
    const BrowserPanel::RowPlaces fillet = panel.rowPlaces(kFillet);
    const BrowserPanel::RowPlaces sweep = panel.rowPlaces(kSweep);
    CHECK(fillet.sketches.isEmpty());
    CHECK(extrude1.sketches.size() == 1 && !extrude1.sketchList);
    CHECK(extrude2.sketches.size() == 1 && !extrude2.sketchList);
    CHECK(extrude3.sketches.size() == 1 && !extrude3.sketchList);
    // The sweep uses Sketch2 twice and Sketch3 once: two buttons.
    CHECK(sweep.sketches.size() == 2 && !sweep.sketchList);
    CHECK(!sweep.elided && !extrude1.elided);
    if (extrude1.sketches.isEmpty() || sweep.sketches.size() != 2) {
      setChromeStyle(was);
      return;
    }
    CHECK(extrude1.sketches.first().left() >= extrude1.name.right() + 10);
    CHECK(sweep.sketches.at(1).left() > sweep.sketches.at(0).right());
    CHECK(sweep.sketches.at(0).top() >= tree->visualItemRect(rowAt(tree, kSweep)).top());

    // The feature rows stay folded: the buttons stand for the sketch rows
    // under them.
    CHECK(!rowAt(tree, kExtrude1)->isExpanded());

    QVector<BrowserNode> opened;
    QVector<BrowserNode> menus;
    const QMetaObject::Connection opening =
        QObject::connect(&panel, &BrowserPanel::doubleClicked, [&opened](const BrowserNode& node) { opened << node; });
    const QMetaObject::Connection menuing = QObject::connect(
        &panel, &BrowserPanel::contextMenuRequested,
        [&menus](const BrowserNode& node, const QPoint&) { menus << node; });

    // A row selected first, to see that the buttons leave the selection.
    tree->clearSelection();
    rowAt(tree, kFillet)->setSelected(true);
    QCoreApplication::processEvents();
    const QStringList before = selectedPaths(tree);
    CHECK(before == QStringList({kFillet}));

    // A double-click on Extrude2's button opens Sketch1 as the row under
    // Extrude2; its first click opens nothing; nothing is selected.
    const QPoint second = extrude2.sketches.first().center();
    click(tree, second);
    CHECK(opened.isEmpty());
    CHECK(selectedPaths(tree) == before);
    opened.clear();
    doubleClick(tree, second);
    CHECK(opened.size() == 1);
    if (opened.size() == 1) {
      CHECK(opened.first().type == BrowserNode::Type::Sketch);
      CHECK(opened.first().uid == QStringLiteral("F1"));
      CHECK(opened.first().feature == QStringLiteral("F3"));
      CHECK(opened.first().path == kExtrude2 + QStringLiteral("/Sketch1"));
    }
    CHECK(selectedPaths(tree) == before);
    CHECK(!rowAt(tree, kExtrude2)->isExpanded());

    // The sweep's second button is Sketch3, in the order of its rows.
    opened.clear();
    doubleClick(tree, sweep.sketches.at(1).center());
    CHECK(opened.size() == 1 && opened.first().uid == QStringLiteral("F5") &&
          opened.first().feature == QStringLiteral("F8"));

    // A right click: the sketch row's menu, nothing selected.
    menus.clear();
    sendMouse(tree, QEvent::MouseButtonPress, extrude3.sketches.first().center(), Qt::RightButton);
    sendMouse(tree, QEvent::MouseButtonRelease, extrude3.sketches.first().center(), Qt::RightButton);
    emit tree->customContextMenuRequested(extrude3.sketches.first().center());
    QCoreApplication::processEvents();
    CHECK(menus.size() == 1);
    if (menus.size() == 1) {
      CHECK(menus.first().type == BrowserNode::Type::Sketch && menus.first().uid == QStringLiteral("F5"));
      CHECK(menus.first().path == kExtrude3 + QStringLiteral("/Sketch3"));
    }
    CHECK(selectedPaths(tree) == before);

    // With a single click: the click opens it, a double-click once only.
    panel.setSketchButtons(true, SketchButtonClick::Single);
    QCoreApplication::processEvents();
    opened.clear();
    click(tree, panel.rowPlaces(kExtrude1).sketches.first().center());
    CHECK(opened.size() == 1 && opened.first().uid == QStringLiteral("F1") &&
          opened.first().feature == QStringLiteral("F2"));
    opened.clear();
    doubleClick(tree, panel.rowPlaces(kExtrude1).sketches.first().center());
    CHECK(opened.size() == 1);
    CHECK(selectedPaths(tree) == before);

    // A click on the name selects the feature, as on any row.
    opened.clear();
    click(tree, panel.rowPlaces(kExtrude1).name.center());
    CHECK(opened.isEmpty());
    CHECK(selectedPaths(tree) == QStringList({kExtrude1}));

    // The Show eyes (mitcad#7398): one 2 px after each button, before the
    // next, wherever the rows' own eyes are.
    CHECK(panel.rowPlaces(kSweep).sketchEyes.isEmpty());
    panel.setSketchEyes(true);
    for (const BrowserControlPlace place : {BrowserControlPlace::Right, BrowserControlPlace::Classic}) {
      panel.setControlPlaces(BrowserControlPlace::Classic, place);
      QCoreApplication::processEvents();
      const BrowserPanel::RowPlaces eyed = panel.rowPlaces(kSweep);
      CHECK(!eyed.sketchList && eyed.sketches.size() == 2 && eyed.sketchEyes.size() == 2);
      if (eyed.sketches.size() == 2 && eyed.sketchEyes.size() == 2) {
        CHECK(eyed.sketchEyes.at(0).size() == eyed.sketches.at(0).size());
        CHECK(eyed.sketchEyes.at(0).left() == eyed.sketches.at(0).right() + 3);
        CHECK(eyed.sketches.at(1).left() == eyed.sketchEyes.at(0).right() + 3);
        CHECK(eyed.sketchEyes.at(1).left() == eyed.sketches.at(1).right() + 3);
      }
      CHECK(panel.rowPlaces(kFillet).sketchEyes.isEmpty());
    }
    // One click asks for the eye of the sketch's row under that feature,
    // also where a single click opens a sketch from its button; a right
    // click gives the sketch row's menu. Nothing selected or unfolded.
    QVector<BrowserNode> eyes;
    const QMetaObject::Connection eyeing =
        QObject::connect(&panel, &BrowserPanel::eyeClicked, [&eyes](const BrowserNode& node) { eyes << node; });
    const QVector<QRect> sweepEyes = panel.rowPlaces(kSweep).sketchEyes;
    if (sweepEyes.size() == 2) {
      menus.clear();
      click(tree, sweepEyes.at(1).center());
      CHECK(eyes.size() == 1 && eyes.first().type == BrowserNode::Type::Sketch &&
            eyes.first().uid == QStringLiteral("F5") && eyes.first().feature == QStringLiteral("F8"));
      click(tree, sweepEyes.at(0).center(), Qt::RightButton);
      emit tree->customContextMenuRequested(sweepEyes.at(0).center());
      CHECK(menus.size() == 1 && menus.first().uid == QStringLiteral("F4"));
    }
    CHECK(opened.isEmpty());
    CHECK(selectedPaths(tree) == QStringList({kExtrude1}));
    CHECK(!rowAt(tree, kSweep)->isExpanded());
    QObject::disconnect(eyeing);
    // Sketch1 shown from elsewhere: the eye on the folded row is painted
    // again, open.
    const QVector<QRect> extrudeEyes = panel.rowPlaces(kExtrude2).sketchEyes;
    CHECK(extrudeEyes.size() == 1);
    if (extrudeEyes.size() == 1) {
      const QRect eye = extrudeEyes.first();
      const QImage crossed = tree->viewport()->grab(eye).toImage();
      const PaintWatch watch(tree->viewport());
      DocumentSnapshot shown = design();
      shown.featureShown.insert(QStringLiteral("F1"), true);
      panel.rebuild(shown, false);
      QCoreApplication::processEvents();
      CHECK(watch.covers(eye));
      CHECK(panel.rowPlaces(kExtrude2).sketchEyes == extrudeEyes);
      CHECK(tree->viewport()->grab(eye).toImage() != crossed);
    }
    // As wide as the buttons alone need: with the eyes the list's button,
    // without an eye of its own.
    panel.resize(900 - (tree->viewport()->width() - sweep.sketches.at(1).right()) + 16, 640);
    QCoreApplication::processEvents();
    CHECK(panel.rowPlaces(kSweep).sketchList && panel.rowPlaces(kSweep).sketchEyes.isEmpty());
    panel.setSketchEyes(false);
    QCoreApplication::processEvents();
    CHECK(!panel.rowPlaces(kSweep).sketchList && panel.rowPlaces(kSweep).sketches.size() == 2);
    panel.setSketchEyes(true);

    // Narrow: the sweep's row has no room for a button each beside its
    // name: one list button, inside the view, its name still there to
    // click; Extrude3 keeps its one button.
    panel.resize(240, 640);
    QCoreApplication::processEvents();
    const BrowserPanel::RowPlaces narrow = panel.rowPlaces(kSweep);
    CHECK(narrow.sketchList);
    CHECK(narrow.sketches.size() == 1);
    CHECK(!narrow.name.isEmpty() && narrow.name.width() > 0);
    if (narrow.sketches.size() == 1) {
      CHECK(narrow.sketches.first().right() < tree->viewport()->width());
      CHECK(narrow.sketches.first().left() > narrow.name.right());
    }
    const BrowserPanel::RowPlaces narrow3 = panel.rowPlaces(kExtrude3);
    CHECK(narrow3.sketches.size() == 1 && !narrow3.sketchList);
    CHECK(narrow3.sketchEyes.size() == 1 && narrow3.sketchEyes.first().right() < tree->viewport()->width());
    click(tree, narrow.name.center());
    CHECK(selectedPaths(tree) == QStringList({kSweep}));

    // Off again: the rows as before.
    panel.resize(900, 640);
    panel.setSketchButtons(false, SketchButtonClick::Double);
    QCoreApplication::processEvents();
    CHECK(panel.rowPlaces(kSweep).sketches.isEmpty());
    CHECK(panel.rowPlaces(kExtrude1).sketches.isEmpty());
    CHECK(panel.rowPlaces(kExtrude1).sketchEyes.isEmpty()); // on, but only with the buttons
    opened.clear();
    doubleClick(tree, extrude1.sketches.first().center());
    // Where its button was is the row's blank: a double-click there is the
    // feature row's own (Edit Feature), not a sketch's.
    CHECK(opened.size() == 1 && opened.first().type == BrowserNode::Type::Feature &&
          opened.first().uid == QStringLiteral("F2"));

    // Without Show used sketches under their features there are no feature
    // rows with sketches under them: no buttons.
    panel.setSketchButtons(true, SketchButtonClick::Double);
    panel.setConsumeSketches(false);
    panel.rebuild(design(), false);
    QCoreApplication::processEvents();
    for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
      tree->expandItem(*it);
    }
    QCoreApplication::processEvents();
    for (QTreeWidgetItemIterator it(tree); *it != nullptr; ++it) {
      CHECK(panel.rowPlaces(pathOf(*it)).sketches.isEmpty());
    }
    QObject::disconnect(opening);
    QObject::disconnect(menuing);
  }
  setChromeStyle(was);
}

} // namespace

int browserSketchButtonsTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("browser_sketch_buttons"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  preferenceTests();
  panelTests(ChromeStyle::Docked, false, "Docked");
  panelTests(ChromeStyle::Floating, false, "Floating Card");
  panelTests(ChromeStyle::Floating, true, "Floating Rows");

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(browserSketchButtonsTests);
