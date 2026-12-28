// SPDX-License-Identifier: MIT
// Show Surrounding Bodies in the 3D view's context menu (mitcad#3114,
// GitHub mitcad/Mitcad#989; app/COMMANDS.md "Show Surrounding Bodies"):
// right-clicked on a body, or on a face, edge or vertex of one, the menu
// offers a toggle for that body where its occurrence places it, checked
// while it is on. Turned on, the bodies the design hides whose true
// shortest distance to it is at most 1 mm (touching included; the
// surrounding_bodies query, measured exactly between the placed shapes,
// never by boxes) are drawn; turned off, those no other toggle shows are
// hidden again. Each clicked body has a toggle of its own; another body's
// leaves the shown ones as they are. The design's light bulbs, isolation
// and saved visibility are never changed (framework/SurroundingReveals.hpp).
#include "MainWindow.hpp"

#include <QAction>
#include <QJsonObject>
#include <QMenu>
#include <QStringList>
#include <QtLogging>

#include <exception>

#include "framework/Icons.hpp"
#include "mcp/LogNames.hpp"

namespace mitcad {
namespace {

// The anchor or a body in the log: "F1.b0" in the root, "F1.b0 in O1".
QString placedText(const BodyPlace& placed) {
  return placed.occurrence.isEmpty() ? placed.body : QStringLiteral("%1 in %2").arg(placed.body, placed.occurrence);
}

QString placedList(const QVector<BodyPlace>& bodies) {
  QStringList texts;
  for (const BodyPlace& placed : bodies) {
    texts << placedText(placed);
  }
  return texts.join(QStringLiteral(", "));
}

} // namespace

void MainWindow::addSurroundingToggle(QMenu& menu, QStringList& entries, const SelectionItem& picked) {
  // A body picked, itself or by a face, an edge or a vertex of it; not
  // empty space, and not a component picked whole.
  const bool onBody = picked.kind == SelectKind::Face || picked.kind == SelectKind::Edge ||
                      picked.kind == SelectKind::Vertex || picked.kind == SelectKind::Body;
  if (!picked.isValid() || !onBody || picked.owner.isEmpty()) {
    return;
  }
  const BodyPlace anchor{picked.owner, picked.occurrence};
  const bool on = m_surrounding.isActive(anchor);
  auto* action = new QAction(themeIcon(QStringLiteral("eye")), tr("Show Surrounding Bodies"), &menu);
  action->setCheckable(true);
  action->setChecked(on);
  connect(action, &QAction::triggered, &menu, [this, anchor] { toggleSurroundingBodies(anchor); });
  menu.addAction(action);
  entries << action->text();
  if (on) {
    qDebug().noquote() << "Context menu checked: Show Surrounding Bodies";
  }
}

void MainWindow::toggleSurroundingBodies(const BodyPlace& anchor) {
  if (modelBusy()) {
    // Read when the computation has ended, as the design is then.
    whenIdle(this, [this, anchor] { toggleSurroundingBodies(anchor); });
    return;
  }
  const QString logged = placedText(anchor);
  if (m_surrounding.isActive(anchor)) {
    const QVector<BodyPlace> hiddenAgain = m_surrounding.turnOff(anchor);
    showBodies();
    showStatus(tr("The hidden bodies around this body are hidden again."), NoticeLevel::Information);
    qDebug().noquote() << QStringLiteral("Surrounding bodies of %1: hidden again %2 (%3)")
                              .arg(logged)
                              .arg(hiddenAgain.size())
                              .arg(placedList(hiddenAgain));
    return;
  }
  if (!bodyShape(anchor.body)) {
    showStatus(tr("Could not show the surrounding bodies: the body is no longer in the design."), NoticeLevel::Error);
    qDebug().noquote() << QStringLiteral("Surrounding bodies of %1: the body is gone").arg(logged);
    return;
  }
  QJsonObject request{{QStringLiteral("query"), QStringLiteral("surrounding_bodies")},
                      {QStringLiteral("body"), anchor.body}};
  if (!anchor.occurrence.isEmpty()) {
    request.insert(QStringLiteral("occurrence"), anchor.occurrence);
  }
  QJsonObject answer;
  try {
    answer = queryObject(request);
  } catch (const std::exception& error) {
    showStatus(tr("Could not show the surrounding bodies: the distances to the bodies near this one could not be "
                  "measured."),
               NoticeLevel::Error);
    qWarning().noquote() << QStringLiteral("Surrounding bodies of %1 refused: %2")
                                .arg(logged, logname::text(QString::fromUtf8(error.what())));
    return;
  }
  // Those the design hides: by their own light bulbs or their parents'
  // (the query's `visible`), or left out by an isolation.
  const QVector<NearBody> listed = nearBodiesOf(answer);
  QVector<BodyPlace> hidden;
  for (const NearBody& body : listed) {
    if (!body.visible || !isIsolated(body.placed.body, body.placed.occurrence)) {
      hidden.append(body.placed);
    }
  }
  if (!m_surrounding.turnOn(anchor, hidden)) {
    showStatus(tr("No hidden bodies lie within 1 mm of this body."), NoticeLevel::Information);
    qDebug().noquote()
        << QStringLiteral("Surrounding bodies of %1: none hidden (%2 near)").arg(logged).arg(listed.size());
    return;
  }
  const QVector<BodyPlace> shown = m_surrounding.shownBy(anchor);
  showBodies();
  showStatus(tr("Showing %n hidden body(ies) within 1 mm of this body.", nullptr, static_cast<int>(shown.size())),
             NoticeLevel::Information);
  qDebug().noquote() << QStringLiteral("Surrounding bodies of %1: shown %2 (%3)")
                            .arg(logged)
                            .arg(shown.size())
                            .arg(placedList(shown));
}

} // namespace mitcad
