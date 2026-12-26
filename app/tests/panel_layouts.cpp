// SPDX-License-Identifier: MIT
// Panel layouts and design tags (mitcad#3634, GitHub mitcad/Mitcad#1232,
// framework/PanelLayouts.hpp, framework/DesignTags.hpp):
// - the captured layouts' list: the first capture the default, unique
//   names, renamed, moved, the default cleared and chosen, removed (the
//   default removed leaves none), in an INI file;
// - a design's own arrangement kept apart from the captures: renaming or
//   removing a capture leaves it usable;
// - a group of the settings holds a whole dock state (DockState's), the
//   kept arrangement's own group still forgotten with its imported mark;
// - the docks' shapes of a window: areas, places, depths, a floating
//   frame, a dock hidden by a page counted as shown; compared within a
//   tolerance, read back from their text, odd lines passed over;
// - a floating frame under another one, not under one it only touches;
// - a floated Timeline hidden with its design's tab kept as shown at its
//   place, and given back floated there, in sight (mitcad#4544);
// - the tags: the first one no open design has, else the least taken;
//   eight apart from one another, off the status hues and the accent's
//   blue; a tag chosen by its name shown in the theme's value, an override
//   logged by its tag's name or as custom; a design's settings key and its
//   kept tab color;
// - the row naming a window's design (the Parameters window's, mitcad#6769)
//   painted as a floated panel's title row, in both themes.
// Qt Widgets on the offscreen platform.
#include "UnitTests.hpp"
#include "framework/DesignTags.hpp"
#include "framework/DockState.hpp"
#include "framework/FloatingPanelWindow.hpp"
#include "framework/PanelLayouts.hpp"
#include "framework/Theme.hpp"
#include "framework/WindowStyle.hpp"

#include <algorithm>
#include <cmath>
#include <cstdio>
#include <cstdlib>

#include <QAbstractButton>
#include <QApplication>
#include <QCoreApplication>
#include <QDockWidget>
#include <QFile>
#include <QImage>
#include <QLabel>
#include <QMainWindow>
#include <QPalette>
#include <QRect>
#include <QRegion>
#include <QScreen>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QVBoxLayout>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "panel_layouts.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

QString text(const char* value) { return QString::fromUtf8(value); }

// A dock state that restores nowhere but is valid to keep.
KeptDockState stateNamed(const char* marker) {
  KeptDockState kept;
  kept.version = kDockStateVersion;
  kept.state = QByteArray(marker);
  kept.docks = {text("browserDock"), text("commandDock")};
  kept.shown = {text("browserDock")};
  KeptDockState::Floating floating;
  floating.frame = QRect(1930, 40, 400, 700);
  floating.geometry = QRect(1931, 70, 398, 669);
  floating.screen = text("SECOND");
  kept.floating.insert(text("commandDock"), floating);
  return kept;
}

DockShapes shapesWithBrowser(const char* area, int depth) {
  DockShapes shapes;
  DockShape browser;
  browser.area = text(area);
  browser.order = 0;
  browser.shown = true;
  browser.depth = depth;
  shapes.insert(text("browserDock"), browser);
  return shapes;
}

void listTests(const QString& folder) {
  QSettings settings(folder + text("/layouts.ini"), QSettings::IniFormat);
  CHECK(savedPanelLayouts(settings).isEmpty());
  CHECK(defaultPanelLayoutId(settings).isEmpty());
  CHECK(!defaultPanelLayout(settings).valid());
  CHECK(panelLayoutsDescription(settings) == text("none"));

  // The first capture is the default; the second is not.
  const QString second = addPanelLayout(settings, text("  Second   screen "), stateNamed("a"), shapesWithBrowser("left", 300));
  CHECK(!second.isEmpty());
  CHECK(defaultPanelLayoutId(settings) == second);
  const QString wide = addPanelLayout(settings, text("Wide"), stateNamed("b"), shapesWithBrowser("right", 420));
  CHECK(defaultPanelLayoutId(settings) == second);
  // A name taken is numbered; case does not make it another.
  const QString again = addPanelLayout(settings, text("wide"), stateNamed("c"), {});
  CHECK(savedPanelLayout(settings, again).name == text("wide 2"));
  // An invalid state is no capture.
  CHECK(addPanelLayout(settings, text("Empty"), KeptDockState(), {}).isEmpty());
  CHECK(panelLayoutsDescription(settings) == text("'Second screen' (default) | 'Wide' | 'wide 2'"));

  // Read back whole: the state, its floating dock's frame and screen, the
  // shapes.
  const PanelLayout read = savedPanelLayout(settings, second);
  CHECK(read.valid());
  CHECK(read.name == text("Second screen"));
  CHECK(read.kept.state == QByteArray("a"));
  CHECK(read.kept.docks == (QStringList{text("browserDock"), text("commandDock")}));
  CHECK(read.kept.shown == QStringList{text("browserDock")});
  CHECK(read.kept.floating.value(text("commandDock")).frame == QRect(1930, 40, 400, 700));
  CHECK(read.kept.floating.value(text("commandDock")).screen == text("SECOND"));
  CHECK(read.shapes.value(text("browserDock")).depth == 300);

  // Renamed: unique among the others, not against itself; an empty name
  // and an unknown id refused.
  CHECK(renamePanelLayout(settings, again, text("Wide")));
  CHECK(savedPanelLayout(settings, again).name == text("Wide 2"));
  CHECK(renamePanelLayout(settings, wide, text("Wide")));
  CHECK(savedPanelLayout(settings, wide).name == text("Wide"));
  CHECK(!renamePanelLayout(settings, wide, text("   ")));
  CHECK(!renamePanelLayout(settings, text("nothing"), text("X")));

  // Moved: not past the ends.
  CHECK(movePanelLayout(settings, again, -1));
  CHECK(panelLayoutsDescription(settings) == text("'Second screen' (default) | 'Wide 2' | 'Wide'"));
  CHECK(!movePanelLayout(settings, second, -1));
  CHECK(!movePanelLayout(settings, wide, 1));
  CHECK(movePanelLayout(settings, second, 2));
  CHECK(savedPanelLayouts(settings).last().id == second);

  // The default cleared, then chosen again; an unknown id refused.
  CHECK(setDefaultPanelLayout(settings, QString()));
  CHECK(defaultPanelLayoutId(settings).isEmpty());
  CHECK(!setDefaultPanelLayout(settings, text("nothing")));
  CHECK(setDefaultPanelLayout(settings, wide));
  CHECK(defaultPanelLayout(settings).name == text("Wide"));

  // The default removed leaves none: the Docked layout's own behavior.
  CHECK(removePanelLayout(settings, wide));
  CHECK(!removePanelLayout(settings, wide));
  CHECK(defaultPanelLayoutId(settings).isEmpty());
  CHECK(savedPanelLayouts(settings).size() == 2);
  // A capture added then becomes the default, there being none.
  const QString third = addPanelLayout(settings, text("Third"), stateNamed("d"), {});
  CHECK(defaultPanelLayoutId(settings) == third);
  // One capture works on its own.
  CHECK(removePanelLayout(settings, second));
  CHECK(removePanelLayout(settings, again));
  CHECK(savedPanelLayouts(settings).size() == 1);
  CHECK(defaultPanelLayout(settings).valid());
  CHECK(defaultPanelLayout(settings).kept.state == QByteArray("d"));
}

void designLayoutTests(const QString& folder) {
  QSettings settings(folder + text("/designs.ini"), QSettings::IniFormat);
  const QString path = folder + text("/Bracket.mitcad");
  CHECK(!savedDesignPanelLayout(settings, path).valid());
  CHECK(!savedDesignPanelLayout(settings, QString()).valid());
  const QString chosen = addPanelLayout(settings, text("Second screen"), stateNamed("default"), {});
  saveDesignPanelLayout(settings, path, stateNamed("own"), shapesWithBrowser("right", 360));
  // Its own copy: the capture renamed and removed leaves it whole.
  CHECK(renamePanelLayout(settings, chosen, text("Renamed")));
  CHECK(removePanelLayout(settings, chosen));
  const DesignPanelLayout own = savedDesignPanelLayout(settings, path);
  CHECK(own.valid());
  CHECK(own.kept.state == QByteArray("own"));
  CHECK(own.kept.floating.value(text("commandDock")).screen == text("SECOND"));
  CHECK(own.shapes.value(text("browserDock")).area == text("right"));
  // Another design has none; forgotten, this one neither.
  CHECK(!savedDesignPanelLayout(settings, folder + text("/Other.mitcad")).valid());
  forgetDesignPanelLayout(settings, path);
  CHECK(!savedDesignPanelLayout(settings, path).valid());
  // Nothing kept for a design without a file.
  saveDesignPanelLayout(settings, QString(), stateNamed("x"), {});
  CHECK(settings.allKeys().filter(text("designPanelLayouts/")).isEmpty());
}

void dockStateGroupTests(const QString& folder) {
  QSettings settings(folder + text("/state.ini"), QSettings::IniFormat);
  saveDockStateIn(settings, text("somewhere/deep"), stateNamed("x"));
  settings.setValue(text("somewhere/deep/name"), text("kept beside"));
  KeptDockState read = savedDockStateIn(settings, text("somewhere/deep"));
  CHECK(read.valid() && read.state == QByteArray("x"));
  CHECK(read.floating.size() == 1);
  // Saved again without floating docks: the old floating dock goes, the
  // keys beside the state stay.
  KeptDockState plain = stateNamed("y");
  plain.floating.clear();
  saveDockStateIn(settings, text("somewhere/deep"), plain);
  read = savedDockStateIn(settings, text("somewhere/deep"));
  CHECK(read.state == QByteArray("y"));
  CHECK(read.floating.isEmpty());
  CHECK(settings.value(text("somewhere/deep/name")).toString() == text("kept beside"));
  // The kept arrangement of the last quit: still its own group, its
  // imported mark forgotten with it as before.
  settings.setValue(text("dockState/imported"), true);
  saveDockState(settings, stateNamed("z"));
  CHECK(!settings.contains(text("dockState/imported")));
  CHECK(savedDockState(settings).state == QByteArray("z"));
  CHECK(savedDockStateIn(settings, text("somewhere/deep")).state == QByteArray("y"));
}

QDockWidget* addDock(QMainWindow& window, const char* name, Qt::DockWidgetArea area) {
  auto* dock = new QDockWidget(text(name), &window);
  dock->setObjectName(text(name));
  dock->setWidget(new QLabel(text(name)));
  window.addDockWidget(area, dock);
  return dock;
}

void shapeTests() {
  QMainWindow window;
  window.setCentralWidget(new QLabel(text("view")));
  QDockWidget* browser = addDock(window, "browserDock", Qt::LeftDockWidgetArea);
  QDockWidget* projects = addDock(window, "projectsDock", Qt::LeftDockWidgetArea);
  window.splitDockWidget(projects, browser, Qt::Vertical); // Projects above the Browser
  QDockWidget* command = addDock(window, "commandDock", Qt::RightDockWidgetArea);
  QDockWidget* timeline = addDock(window, "timelineDock", Qt::BottomDockWidgetArea);
  addDock(window, "renderDock", Qt::RightDockWidgetArea);
  window.resize(1200, 800);
  window.show();
  QApplication::processEvents();
  QApplication::processEvents();
  window.resizeDocks({command}, {320}, Qt::Horizontal);
  QApplication::processEvents();

  DockShapes shapes = dockShapesOf(window, {text("renderDock")}, {});
  CHECK(!shapes.contains(text("renderDock")));
  CHECK(shapes.value(text("browserDock")).area == text("left"));
  CHECK(shapes.value(text("projectsDock")).order == 0);
  CHECK(shapes.value(text("browserDock")).order == 1);
  CHECK(shapes.value(text("commandDock")).area == text("right"));
  CHECK(shapes.value(text("commandDock")).depth == command->width());
  CHECK(shapes.value(text("timelineDock")).depth == timeline->height());
  // The same window looks the same; read back from its text too.
  CHECK(sameDockShapes(shapes, dockShapesOf(window, {text("renderDock")}, {})));
  CHECK(sameDockShapes(shapes, dockShapesFromText(dockShapesText(shapes)), 0));
  CHECK(dockShapesFromText(dockShapesText(shapes)).size() == shapes.size());

  // A dock hidden by a page counts as shown; hidden by the user it does not.
  timeline->hide();
  QApplication::processEvents();
  DockShapes hidden = dockShapesOf(window, {text("renderDock")}, {text("timelineDock")});
  CHECK(hidden.value(text("timelineDock")).shown);
  DockShapes closed = dockShapesOf(window, {text("renderDock")}, {});
  CHECK(!closed.value(text("timelineDock")).shown);
  CHECK(!sameDockShapes(shapes, closed));
  timeline->show();
  QApplication::processEvents();

  // A floating dock: its frame.
  command->setFloating(true);
  command->setGeometry(100, 120, 300, 400);
  QApplication::processEvents();
  DockShapes floating = dockShapesOf(window, {text("renderDock")}, {});
  CHECK(floating.value(text("commandDock")).area == text("floating"));
  CHECK(floating.value(text("commandDock")).frame == command->frameGeometry());
  CHECK(!sameDockShapes(shapes, floating));
  // Moved by a few pixels it is the same; by more, not.
  DockShapes nudged = floating;
  nudged[text("commandDock")].frame.translate(5, -3);
  CHECK(sameDockShapes(floating, nudged));
  nudged[text("commandDock")].frame.translate(40, 0);
  CHECK(!sameDockShapes(floating, nudged));
  command->setFloating(false);
  QApplication::processEvents();

  // Compared: a depth within the tolerance, another area, a dock only one
  // names.
  CHECK(sameDockShapes(shapesWithBrowser("left", 300), shapesWithBrowser("left", 306)));
  CHECK(!sameDockShapes(shapesWithBrowser("left", 300), shapesWithBrowser("left", 340)));
  CHECK(!sameDockShapes(shapesWithBrowser("left", 300), shapesWithBrowser("right", 300)));
  DockShapes more = shapesWithBrowser("left", 300);
  DockShape extra;
  extra.area = text("bottom");
  extra.shown = true;
  more.insert(text("futureDock"), extra);
  CHECK(sameDockShapes(more, shapesWithBrowser("left", 300)));
  // A hidden dock's depth does not count.
  DockShapes a = shapesWithBrowser("left", 300);
  DockShapes b = shapesWithBrowser("left", 500);
  a[text("browserDock")].shown = false;
  b[text("browserDock")].shown = false;
  CHECK(sameDockShapes(a, b));

  // Lines that do not read are passed over.
  const DockShapes odd = dockShapesFromText({text("browserDock|left|0|1|300|0,0,0,0"), text("bad"),
                                             text("x|sideways|0|1|3|0,0,0,0"), text("y|left|0|2|3|0,0,0,0"),
                                             text("z|left|0|1|3|0,0,0")});
  CHECK(odd.size() == 1 && odd.contains(text("browserDock")));
}

void coverTests() {
  const QRect active(100, 100, 400, 600);
  CHECK(floatingFrameCovered(QRect(120, 110, 380, 580), {active}));
  CHECK(floatingFrameCovered(QRect(450, 100, 400, 600), {QRect(0, 0, 10, 10), active}));
  // Beside it, touching an edge, or barely over a corner: still in reach.
  CHECK(!floatingFrameCovered(QRect(500, 100, 400, 600), {active}));
  CHECK(!floatingFrameCovered(QRect(490, 690, 400, 600), {active}));
  CHECK(!floatingFrameCovered(QRect(), {active}));
  CHECK(!floatingFrameCovered(active, {}));

  // A dock shown again while no page hides it (mitcad#4494): a floated one
  // of a design behind another's tab waits for its tab, one under the
  // active design's stays covered, also behind a tab; a docked one and a
  // floated one of the shown design are shown.
  CHECK(dockShownAgain(true, false, false) == DockShownAgain::WithTab);
  CHECK(dockShownAgain(true, true, true) == DockShownAgain::Covered);
  CHECK(dockShownAgain(true, true, false) == DockShownAgain::Covered);
  CHECK(dockShownAgain(true, false, true) == DockShownAgain::Shown);
  CHECK(dockShownAgain(false, false, false) == DockShownAgain::Shown);
  CHECK(dockShownAgain(false, true, true) == DockShownAgain::Shown);
}

bool nearlyAt(const QRect& a, const QRect& b) {
  return a.size() == b.size() && std::abs(a.x() - b.x()) <= 2 && std::abs(a.y() - b.y()) <= 2;
}

void settle() {
  for (int i = 0; i < 6; ++i) {
    QApplication::processEvents();
  }
}

// The kept arrangement of a design whose tab is not shown (mitcad#4544,
// mitcad#4494's Done-when): MainWindow::docksShownOutside lists the
// floating docks hidden with the tab (m_pageHiddenDocks), so its floated
// Timeline is kept as shown, floating at its place, and a window given that
// arrangement (a design opened beside it, the next start, a captured panel
// layout) floats it there, in sight. Hidden by the user it is kept hidden.
void tabHiddenArrangementTests() {
  QMainWindow window;
  window.setCentralWidget(new QLabel(text("view")));
  addDock(window, "browserDock", Qt::LeftDockWidgetArea);
  QDockWidget* timeline = addDock(window, "timelineDock", Qt::BottomDockWidgetArea);
  window.resize(700, 500);
  window.show();
  settle();
  const QScreen* screen = window.screen();
  CHECK(screen != nullptr);
  if (screen == nullptr) {
    return;
  }
  const QRect area = screen->availableGeometry();
  const QRect place(area.x() + 60, area.y() + 80, 300, 200);
  timeline->setFloating(true);
  timeline->show();
  timeline->setGeometry(place);
  settle();
  const QRect frame = timeline->frameGeometry();
  CHECK(nearlyAt(timeline->geometry(), place));

  // Hidden with its design's tab (MainWindow::setPagePanelsShown).
  timeline->hide();
  settle();
  const QStringList tabHidden{text("timelineDock")};
  const KeptDockState kept = dockStateOf(window, {}, tabHidden);
  CHECK(kept.valid());
  CHECK(kept.docks.contains(text("timelineDock")));
  CHECK(kept.shown == tabHidden);
  CHECK(kept.floating.contains(text("timelineDock")));
  CHECK(nearlyAt(kept.floating.value(text("timelineDock")).frame, frame));
  CHECK(nearlyAt(kept.floating.value(text("timelineDock")).geometry, place));
  const DockShapes shapes = dockShapesOf(window, {}, tabHidden);
  CHECK(shapes.value(text("timelineDock")).shown);
  CHECK(shapes.value(text("timelineDock")).area == text("floating"));
  CHECK(nearlyAt(shapes.value(text("timelineDock")).frame, frame));
  // Hidden for good (View › Panels › Timeline off): kept hidden.
  CHECK(!dockStateOf(window, {}, {}).shown.contains(text("timelineDock")));
  CHECK(!dockShapesOf(window, {}, {}).value(text("timelineDock")).shown);

  // Given to another window, its Timeline docked and shown: floated at the
  // same place, in sight.
  QMainWindow other;
  other.setCentralWidget(new QLabel(text("view")));
  addDock(other, "browserDock", Qt::LeftDockWidgetArea);
  QDockWidget* otherTimeline = addDock(other, "timelineDock", Qt::BottomDockWidgetArea);
  other.resize(700, 500);
  other.show();
  settle();
  const DockRestore result = restoreDockState(other, kept, {}, {}, true);
  settle();
  CHECK(result.restored);
  CHECK(result.docked.isEmpty());
  CHECK(otherTimeline->isFloating());
  CHECK(otherTimeline->isVisible());
  CHECK(nearlyAt(otherTimeline->geometry(), place));

  // The same window given its own arrangement back, as its tab shows again
  // or as a captured layout is applied: floated at its place, in sight.
  const DockRestore back = restoreDockState(window, kept, {}, {}, true);
  settle();
  CHECK(back.restored);
  CHECK(timeline->isFloating());
  CHECK(timeline->isVisible());
  CHECK(nearlyAt(timeline->geometry(), place));
}

double hueDistance(const QColor& a, const QColor& b) {
  const double d = std::abs(a.hsvHueF() - b.hsvHueF()) * 360.0;
  return std::min(d, 360.0 - d);
}

// CIE 1976 color difference (CIELAB, D65).
double labDistance(const QColor& a, const QColor& b) {
  auto lab = [](const QColor& color, double out[3]) {
    double c[3] = {color.redF(), color.greenF(), color.blueF()};
    for (double& x : c) {
      x = x <= 0.04045 ? x / 12.92 : std::pow((x + 0.055) / 1.055, 2.4);
    }
    const double X = (0.4124 * c[0] + 0.3576 * c[1] + 0.1805 * c[2]) / 0.95047;
    const double Y = 0.2126 * c[0] + 0.7152 * c[1] + 0.0722 * c[2];
    const double Z = (0.0193 * c[0] + 0.1192 * c[1] + 0.9505 * c[2]) / 1.08883;
    auto f = [](double t) { return t > 0.008856 ? std::cbrt(t) : 7.787 * t + 16.0 / 116.0; };
    out[0] = 116.0 * f(Y) - 16.0;
    out[1] = 500.0 * (f(X) - f(Y));
    out[2] = 200.0 * (f(Y) - f(Z));
  };
  double p[3];
  double q[3];
  lab(a, p);
  lab(b, q);
  return std::sqrt((p[0] - q[0]) * (p[0] - q[0]) + (p[1] - q[1]) * (p[1] - q[1]) + (p[2] - q[2]) * (p[2] - q[2]));
}

void tagTests(const QString& folder) {
  // The first one no open design has; all taken, the least taken.
  CHECK(nextDesignTag({}) == 0);
  CHECK(nextDesignTag({-1}) == 0);
  CHECK(nextDesignTag({0, 1}) == 2);
  CHECK(nextDesignTag({1, 0, 3}) == 2);
  CHECK(nextDesignTag({0, 1, 2, 3, 4, 5, 6, 7}) == 0);
  CHECK(nextDesignTag({0, 1, 2, 3, 4, 5, 6, 7, 0, 1}) == 2);
  CHECK(nextDesignTag({9}) == 0); // 9 is the second 1
  CHECK(nextDesignTag({1, 9}) == 0);

  // Eight apart (the closest two about 14 apart in CIELAB); off the status hues and the accent's blue.
  const QColor red = themeColor(ColorRole::ErrorBadge, false);
  const QColor yellow = themeColor(ColorRole::WarningBadge, false);
  for (const bool dark : {false, true}) {
    const QColor accent = themeColor(ColorRole::Action, dark);
    for (int i = 0; i < kDesignTagCount; ++i) {
      const QColor tag = designTagColor(i, dark);
      CHECK(hueDistance(tag, red) >= 12.0);
      CHECK(hueDistance(tag, yellow) >= 12.0);
      CHECK(hueDistance(tag, accent) >= 20.0);
      for (int j = i + 1; j < kDesignTagCount; ++j) {
        CHECK(labDistance(tag, designTagColor(j, dark)) >= 12.0);
      }
    }
  }
  CHECK(designTagColor(8, false) == designTagColor(0, false));
  CHECK(designTagColor(-1, true) == designTagColor(7, true));
  CHECK(designTagLogName(3) == text("sea green"));
  CHECK(!designTagName(0).isEmpty());

  // The dot: an override, a tag chosen by its name in the theme's value,
  // nothing for neither.
  QPalette night;
  night.setColor(QPalette::Window, QColor(0x14, 0x15, 0x18));
  QPalette day;
  day.setColor(QPalette::Window, QColor(0xe4, 0xe7, 0xec));
  CHECK(designDotColor(2, QColor(), day) == designTagColor(2, false));
  CHECK(designDotColor(2, QColor(), night) == designTagColor(2, true));
  CHECK(designDotColor(0, designTagColor(5, false), night) == designTagColor(5, true));
  const QColor custom(0x12, 0x34, 0x56);
  CHECK(designDotColor(0, custom, night) == custom);
  CHECK(!designDotColor(-1, QColor(), day).isValid());
  CHECK(designDotDescription(1, QColor()) == text("orange"));
  CHECK(designDotDescription(1, designTagColor(4, false)) == text("magenta"));
  CHECK(designDotDescription(1, custom) == text("custom #123456"));
  CHECK(designDotDescription(-1, QColor()) == text("none"));

  // A design's key: the same for the same file, another for another, no
  // slash; and its tab color kept, then forgotten.
  const QString path = folder + text("/Bracket.mitcad");
  {
    QFile file(path);
    CHECK(file.open(QIODevice::WriteOnly));
  }
  CHECK(designSettingsKey(QString()).isEmpty());
  CHECK(designSettingsKey(path) == designSettingsKey(folder + text("/./Bracket.mitcad")));
  CHECK(designSettingsKey(path) != designSettingsKey(folder + text("/Other.mitcad")));
  CHECK(!designSettingsKey(path).contains(QLatin1Char('/')));
  QSettings settings(folder + text("/colors.ini"), QSettings::IniFormat);
  CHECK(!savedDesignTabColor(settings, path).isValid());
  saveDesignTabColor(settings, path, custom);
  CHECK(savedDesignTabColor(settings, path) == custom);
  CHECK(!savedDesignTabColor(settings, folder + text("/Other.mitcad")).isValid());
  saveDesignTabColor(settings, path, QColor());
  CHECK(!savedDesignTabColor(settings, path).isValid());
  saveDesignTabColor(settings, QString(), custom);
  CHECK(settings.allKeys().isEmpty());

  // A title naming its design (mitcad#4330): the frameless floated panels'
  // separator, its own title alone without a name.
  CHECK(designCueTitle(text("Parameters"), text("Bracket")) == QStringLiteral("Parameters — Bracket"));
  CHECK(designCueTitle(text("Browser"), text("Untitled 2")) == QStringLiteral("Browser — Untitled 2"));
  CHECK(designCueTitle(text("Parameters"), QString()) == text("Parameters"));
}

QImage renderTitle(QWidget& title) {
  QImage image(title.size(), QImage::Format_ARGB32_Premultiplied);
  image.fill(Qt::transparent);
  title.render(&image, QPoint(), QRegion(), QWidget::RenderFlags());
  return image;
}

bool containsColor(const QImage& image, const QColor& color) {
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      if (image.pixelColor(x, y) == color) {
        return true;
      }
    }
  }
  return false;
}

// The row naming a window's design (mitcad#6769, the Parameters window's)
// beside the title row of `dock`, a floated panel with the system's title
// bar: the same height and, in both themes and with a tag's color and a
// custom one, the same dot and name at the same place.
void designRowTests(QDockWidget& dock, QWidget& title) {
  QWidget holder;
  auto* layout = new QVBoxLayout(&holder);
  auto* row = new DesignCueRow;
  layout->setMenuBar(row);
  auto* content = new QLabel(text("Contents"));
  layout->addWidget(content);
  holder.resize(480, 200);
  holder.show();
  QCoreApplication::processEvents();
  CHECK(row->isHidden()); // no name, no row
  const int without = content->geometry().top();

  CHECK(row->setDesignCue(text("Bracket"), 1, QColor()));
  CHECK(!row->setDesignCue(text("Bracket"), 1, QColor()));
  for (int i = 0; i < 3; ++i) {
    QCoreApplication::processEvents();
  }
  CHECK(row->isVisible());
  CHECK(row->accessibleName() == text("Bracket"));
  // Across the window from its top left corner, the contents below it.
  CHECK(row->geometry().topLeft() == QPoint(0, 0));
  CHECK(row->width() == holder.width());
  CHECK(row->height() == title.height());
  CHECK(content->geometry().top() == without + row->height());

  // The part of both rows left of the panel's buttons.
  const QRect part(0, 0, 300, title.height());
  const QColor custom(0x12, 0x34, 0x56);
  QImage last;
  for (const bool dark : {false, true}) {
    title.setPalette(themePalette(dark));
    row->setPalette(themePalette(dark));
    for (const QColor& override : {QColor(), custom}) {
      dock.setProperty(kDesignNameProperty, text("Bracket"));
      dock.setProperty(kDesignTagProperty, 1);
      dock.setProperty(kDesignColorProperty, override);
      row->setDesignCue(text("Bracket"), 1, override);
      const QImage shown = renderTitle(*row).copy(part);
      CHECK(shown == renderTitle(title).copy(part));
      CHECK(containsColor(shown, override.isValid() ? override : designTagColor(1, dark)));
      CHECK(shown != last);
      last = shown;
    }
  }
  title.setPalette(QPalette());

  // Another name is another picture; the name gone, so is the row.
  row->setDesignCue(text("Renamed design"), 1, custom);
  CHECK(renderTitle(*row).copy(part) != last);
  row->setDesignCue(QString(), 1, custom);
  CHECK(row->isHidden());
}

void timelineTitleTests() {
  QMainWindow window;
  window.resize(600, 400);
  window.setCentralWidget(new QLabel(text("View")));
  auto* dock = new QDockWidget(text("Timeline"), &window);
  dock->setObjectName(text("timelineDock"));
  auto* content = new QLabel(text("Features"));
  dock->setWidget(content);
  window.addDockWidget(Qt::BottomDockWidgetArea, dock);
  FloatingPanelWindow::install(dock);
  WindowStyle::install(&window);
  window.show();
  QCoreApplication::processEvents();

  QWidget* title = dock->titleBarWidget();
  CHECK(title != nullptr);
  if (title == nullptr) {
    return;
  }
  CHECK(title->geometry().right() < content->geometry().left());

  dock->setProperty(kDesignNameProperty, text("Bracket"));
  const QColor dot(0x12, 0x34, 0x56);
  dock->setProperty(kDesignColorProperty, dot);
  dock->setFloating(true);
  dock->resize(480, 120);
  for (int i = 0; i < 6; ++i) {
    QCoreApplication::processEvents();
  }
  CHECK(FloatingPanelWindow::isSystemWindow(dock));
  CHECK(dock->windowTitle() == text("Timeline"));
  CHECK(title->geometry().bottom() < content->geometry().top());
  const QImage bracket = renderTitle(*title);
  CHECK(containsColor(bracket, dot));
  dock->setProperty(kDesignNameProperty, text("Renamed design"));
  const QImage renamed = renderTitle(*title);
  CHECK(renamed != bracket);
  CHECK(containsColor(renamed, dot));

  designRowTests(*dock, *title);

  const auto* close = title->findChild<QAbstractButton*>(text("panelClose"));
  auto* floatButton = title->findChild<QAbstractButton*>(text("panelFloat"));
  CHECK(close != nullptr);
  CHECK(floatButton != nullptr);
  if (floatButton != nullptr) {
    floatButton->click();
  }
  QCoreApplication::processEvents();
  CHECK(!dock->isFloating());
  CHECK(title->geometry().right() < content->geometry().left());
  CHECK(!containsColor(renderTitle(*title), dot));
}

} // namespace

int panelLayoutsTests() {
  QTemporaryDir folder;
  CHECK(folder.isValid());
  listTests(folder.path());
  designLayoutTests(folder.path());
  dockStateGroupTests(folder.path());
  shapeTests();
  coverTests();
  tabHiddenArrangementTests();
  tagTests(folder.path());
  timelineTitleTests();
  return failures;
}
MITCAD_UNIT_TEST(panelLayoutsTests);
