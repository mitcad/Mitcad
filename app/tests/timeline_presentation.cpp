// SPDX-License-Identifier: MIT
// The timeline's History list (mitcad#2427): the bodies a History row's light
// bulb shows and hides: each body under the feature that made it (`F2` of
// `F2.b0`) and under the last feature that changed it when that is
// another one. A click on a row holds the list's place until the time for a
// double-click has passed (mitcad#7652), so that the rows the selection adds
// to the Browser do not put another row under the second press. The filter's
// note in the strip and in the list (mitcad#8049).
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "browser/TimelineWidget.hpp"
#include "framework/Command.hpp"
#include "framework/Selection.hpp"

#include <cstdio>
#include <memory>

#include <QApplication>
#include <QCoreApplication>
#include <QCursor>
#include <QElapsedTimer>
#include <QEnterEvent>
#include <QEvent>
#include <QEventLoop>
#include <QFontMetrics>
#include <QHash>
#include <QJsonObject>
#include <QJsonValue>
#include <QLabel>
#include <QMenu>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QPointingDevice>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
#include <QTimer>
#include <QToolButton>
#include <QTreeWidget>
#include <QTreeWidgetItem>
#include <QWidget>

#include <TopoDS_Shape.hxx>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "timeline_presentation.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

DocumentSnapshot::Body body(const QString& uid, const QString& lastFeature) {
  DocumentSnapshot::Body made;
  made.uid = uid;
  made.name = uid;
  made.component = QStringLiteral("C0");
  made.lastFeature = lastFeature;
  return made;
}

void bodiesTests() {
  DocumentSnapshot snapshot;
  // F1 made F1.b0, which the fillet F3 changed last; F2 made two bodies,
  // the second changed last by itself; F4 made F4.b0 and nothing changed
  // it since (no last feature told).
  for (const DocumentSnapshot::Body& made :
       {body(QStringLiteral("F1.b0"), QStringLiteral("F3")), body(QStringLiteral("F2.b1"), QStringLiteral("F2")),
        body(QStringLiteral("F2.b0"), QString()), body(QStringLiteral("F4.b0"), QString())}) {
    snapshot.bodies.insert(made.uid, made);
  }
  const QHash<QString, QStringList> bodies = snapshot.bodiesByFeature();
  CHECK(bodies.value(QStringLiteral("F1")) == QStringList{QStringLiteral("F1.b0")});
  CHECK(bodies.value(QStringLiteral("F3")) == QStringList{QStringLiteral("F1.b0")});
  // In the bodies' uid order, each once.
  CHECK((bodies.value(QStringLiteral("F2")) == QStringList{QStringLiteral("F2.b0"), QStringLiteral("F2.b1")}));
  CHECK(bodies.value(QStringLiteral("F4")) == QStringList{QStringLiteral("F4.b0")});
  CHECK(!bodies.contains(QStringLiteral("F5")));
  CHECK(bodies.size() == 4);
  // No bodies: none for any feature.
  CHECK(DocumentSnapshot().bodiesByFeature().isEmpty());
}

// A model that answers every query with nothing.
class NoModel : public CommandContext {
public:
  QJsonValue query(const QJsonObject&) const override { return QJsonObject(); }
  std::shared_ptr<geometry::Shape> bodyShape(const QString&) const override { return nullptr; }
  TopoDS_Shape itemShape(const SelectionItem&) const override { return TopoDS_Shape(); }
  TopoDS_Shape analysisShape(const QJsonObject&) const override { return TopoDS_Shape(); }
};

void clickHoldsListTests() {
  DocumentSnapshot snapshot;
  DocumentSnapshot::Component root;
  root.uid = QStringLiteral("C0");
  root.name = QStringLiteral("Root");
  snapshot.components.append(root);
  snapshot.activeComponent = root.uid;
  for (int i = 0; i < 3; ++i) {
    DocumentSnapshot::Feature made;
    made.uid = QStringLiteral("F%1").arg(i + 1);
    made.name = QStringLiteral("Loft%1").arg(i + 1);
    made.type = QStringLiteral("loft");
    made.status = QStringLiteral("ok");
    made.component = root.uid;
    made.index = i;
    snapshot.features.append(made);
  }
  snapshot.marker = static_cast<int>(snapshot.features.size());

  const NoModel model;
  TimelineWidget timeline(model);
  timeline.resize(260, 300);
  timeline.move(200, 100); // room beside it for the pointer
  timeline.setPresentation(TimelineWidget::Presentation::List);
  timeline.rebuild(snapshot);
  timeline.show();
  QCoreApplication::processEvents();
  auto* list = timeline.findChild<QTreeWidget*>(QStringLiteral("timelineHistoryList"));
  CHECK(list != nullptr && list->topLevelItemCount() == 3);
  if (list == nullptr || list->topLevelItemCount() != 3) {
    return;
  }
  bool held = false;
  bool heldAtSelection = false;
  QStringList clicked;
  QObject::connect(&timeline, &TimelineWidget::listMarkerHeld, &timeline, [&held](bool now) { held = now; });
  QObject::connect(&timeline, &TimelineWidget::featuresClicked, &timeline, [&] {
    heldAtSelection = held;
    clicked = timeline.selectedFeatures();
  });
  QWidget* rows = list->viewport();
  const QPoint at = list->visualItemRect(list->topLevelItem(1)).center();
  const auto click = [&] {
    for (const QEvent::Type type : {QEvent::MouseButtonPress, QEvent::MouseButtonRelease}) {
      QMouseEvent event(type, QPointF(at), QPointF(rows->mapTo(rows->window(), at)), QPointF(rows->mapToGlobal(at)),
                        Qt::LeftButton, type == QEvent::MouseButtonPress ? Qt::LeftButton : Qt::NoButton,
                        Qt::NoModifier, QPointingDevice::primaryPointingDevice());
      QCoreApplication::sendEvent(rows, &event);
    }
  };
  // The pointer where a step needs it, wherever an older test left it
  // (W-858): its place, and the events of its way there.
  const auto* button = timeline.findChild<QToolButton*>(QStringLiteral("timelineFilterButton"));
  CHECK(button != nullptr && button->isVisible());
  if (button == nullptr) {
    return;
  }
  const QPoint onRows = rows->mapTo(&timeline, at);
  const QPoint onButton = button->geometry().center();
  const QPoint onNothing(timeline.width() - 4, onButton.y()); // beside the buttons
  const QPoint outside(-40, -40);
  CHECK(timeline.childAt(onNothing) == nullptr);
  const auto put = [&](const QPoint& place) {
    QCursor::setPos(timeline.mapToGlobal(place));
    QCoreApplication::processEvents();
    const auto pass = [&](QWidget* widget, bool in) {
      if (in) {
        QEnterEvent event(QPointF(widget->mapFrom(&timeline, place)), QPointF(place),
                          QPointF(timeline.mapToGlobal(place)));
        QCoreApplication::sendEvent(widget, &event);
      } else {
        QEvent event(QEvent::Leave);
        QCoreApplication::sendEvent(widget, &event);
      }
    };
    pass(&timeline, timeline.rect().contains(place));
    pass(list, list->geometry().contains(place));
  };
  const auto waitLetGo = [&held] {
    QElapsedTimer since;
    since.start();
    while (held && since.elapsed() < 10000) {
      QCoreApplication::processEvents(QEventLoop::AllEvents, 50);
    }
  };
  const QPoint pointerBefore = QCursor::pos();
  const int interval = QApplication::doubleClickInterval();
  QApplication::setDoubleClickInterval(50);
  put(onRows);
  click();
  // Held before the window follows the selection, and still for the second
  // press; let go once none can come.
  CHECK(clicked == QStringList{QStringLiteral("F2")});
  CHECK(heldAtSelection);
  CHECK(held);
  waitLetGo();
  CHECK(!held);

  // The pointer on an empty place of the timeline as that time ends: let go
  // too, however long it rests there (W-858).
  click();
  put(onNothing);
  waitLetGo();
  CHECK(!held);

  // The pointer on the buttons over the list as that time ends (W-842): held
  // on, so that the press meets the button, until the pointer leaves the
  // timeline, goes back to the rows or to an empty place, or a menu opens.
  enum class End { Leaves, BackToRows, EmptyPlace, Menu };
  for (const End end : {End::Leaves, End::BackToRows, End::EmptyPlace, End::Menu}) {
    put(onRows);
    click();
    put(onButton);
    bool passed = false; // a timer started after the hold's, and longer
    QTimer::singleShot(150, &timeline, [&passed] { passed = true; });
    while (!passed) {
      QCoreApplication::processEvents(QEventLoop::AllEvents, 50);
    }
    CHECK(held);
    QMenu menu;
    switch (end) {
    case End::Leaves:
      put(outside);
      break;
    case End::BackToRows:
      put(onRows);
      break;
    case End::EmptyPlace:
      put(onNothing);
      waitLetGo();
      break;
    case End::Menu: // no Leave tells of it
      menu.addAction(QStringLiteral("All Components"));
      menu.popup(timeline.mapToGlobal(QPoint(onButton.x(), timeline.height())));
      waitLetGo();
      menu.close();
      break;
    }
    CHECK(!held);
  }
  QApplication::setDoubleClickInterval(interval);
  QCursor::setPos(pointerBefore);
}

// The filter in words while it hides features (mitcad#8049): also with none
// of the active component's to show, in the strip and in the narrow History
// list, where it is cut to its row; none with All Components.
void filterScopeTests() {
  DocumentSnapshot snapshot;
  for (const QString& name : {QStringLiteral("Root"), QStringLiteral("Bracket for the left motor")}) {
    DocumentSnapshot::Component component;
    component.uid = QStringLiteral("C%1").arg(snapshot.components.size());
    component.name = name;
    snapshot.components.append(component);
  }
  DocumentSnapshot::Feature made;
  made.uid = QStringLiteral("F1");
  made.name = QStringLiteral("Loft1");
  made.type = QStringLiteral("loft");
  made.status = QStringLiteral("ok");
  made.component = QStringLiteral("C0");
  snapshot.features.append(made);
  snapshot.marker = 1;
  snapshot.activeComponent = QStringLiteral("C0");

  const NoModel model;
  TimelineWidget timeline(model);
  timeline.resize(2400, 60);
  timeline.rebuild(snapshot);
  timeline.show();
  QCoreApplication::processEvents();
  auto* scope = timeline.findChild<QLabel*>(QStringLiteral("timelineFilterScope"));
  CHECK(scope != nullptr);
  if (scope == nullptr) {
    return;
  }
  CHECK(!scope->isVisible());
  snapshot.activeComponent = QStringLiteral("C1");
  timeline.rebuild(snapshot);
  QCoreApplication::processEvents();
  CHECK(scope->isVisible());
  CHECK(scope->text() == timeline.filterLabel());
  CHECK(scope->accessibleName() == timeline.filterLabel());

  timeline.setPresentation(TimelineWidget::Presentation::List);
  timeline.resize(200, 300);
  QCoreApplication::processEvents();
  CHECK(scope->isVisible());
  CHECK(scope->text() != timeline.filterLabel());
  CHECK(scope->fontMetrics().horizontalAdvance(scope->text()) <= scope->contentsRect().width());
  CHECK(scope->accessibleName() == timeline.filterLabel());

  timeline.setFilter(QString(), true);
  QCoreApplication::processEvents();
  CHECK(!scope->isVisible());
  timeline.setPresentation(TimelineWidget::Presentation::Strip);
  CHECK(!scope->isVisible());
}

} // namespace

int timelinePresentationTests() {
  const QSettings::Format format = QSettings::defaultFormat();
  const QString organization = QCoreApplication::organizationName();
  const QString application = QCoreApplication::applicationName();
  QCoreApplication::setOrganizationName(QStringLiteral("MitcadTest"));
  QCoreApplication::setApplicationName(QStringLiteral("timeline_presentation"));
  QSettings::setDefaultFormat(QSettings::IniFormat);
  QTemporaryDir directory;
  CHECK(directory.isValid());
  QSettings::setPath(QSettings::IniFormat, QSettings::UserScope, directory.path());

  bodiesTests();
  clickHoldsListTests();
  filterScopeTests();

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(timelinePresentationTests);
