// SPDX-License-Identifier: MIT
// The timeline's History list (mitcad#2427): the bodies a History row's light
// bulb shows and hides: each body under the feature that made it (`F2` of
// `F2.b0`) and under the last feature that changed it when that is
// another one. A click on a row holds the list's place until the time for a
// double-click has passed (mitcad#7652), so that the rows the selection adds
// to the Browser do not put another row under the second press.
#include "UnitTests.hpp"
#include "browser/DocumentSnapshot.hpp"
#include "browser/TimelineWidget.hpp"
#include "framework/Command.hpp"
#include "framework/Selection.hpp"

#include <cstdio>
#include <memory>

#include <QApplication>
#include <QCoreApplication>
#include <QElapsedTimer>
#include <QEvent>
#include <QEventLoop>
#include <QHash>
#include <QJsonObject>
#include <QJsonValue>
#include <QMouseEvent>
#include <QObject>
#include <QPoint>
#include <QPointF>
#include <QPointingDevice>
#include <QSettings>
#include <QString>
#include <QStringList>
#include <QTemporaryDir>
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
  for (const QEvent::Type type : {QEvent::MouseButtonPress, QEvent::MouseButtonRelease}) {
    QMouseEvent event(type, QPointF(at), QPointF(rows->mapTo(rows->window(), at)), QPointF(rows->mapToGlobal(at)),
                      Qt::LeftButton, type == QEvent::MouseButtonPress ? Qt::LeftButton : Qt::NoButton,
                      Qt::NoModifier, QPointingDevice::primaryPointingDevice());
    QCoreApplication::sendEvent(rows, &event);
  }
  // Held before the window follows the selection, and still for the second
  // press; let go once none can come.
  CHECK(clicked == QStringList{QStringLiteral("F2")});
  CHECK(heldAtSelection);
  CHECK(held);
  QElapsedTimer since;
  since.start();
  while (held && since.elapsed() < 10000) {
    QCoreApplication::processEvents(QEventLoop::AllEvents, 50);
  }
  CHECK(!held);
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

  QSettings::setDefaultFormat(format);
  QCoreApplication::setOrganizationName(organization);
  QCoreApplication::setApplicationName(application);
  return failures;
}

MITCAD_UNIT_TEST(timelinePresentationTests);
