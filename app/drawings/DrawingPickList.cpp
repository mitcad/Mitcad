// SPDX-License-Identifier: MIT
// The pick list of a drawing's annotation tools (mitcad#3190, GitHub
// mitcad/Mitcad#1099, app/COMMANDS.md "The Dimension tool's pick list"): a
// press held still on a view (DrawingSheetView::setPickHold) lists the
// edges, corners, circles and round faces within the click's reach that
// the tool takes there, as the model gives them (`drawing_pick` with
// `choices`), in the 3D view's pick list (view/PickList), so that an edge
// or a corner lying on another body's can be picked; and the points a
// plain click never takes because the view does not draw them (mitcad#3175:
// a hole's centre without a centre mark, its rim points, its seam). A row
// taken is the click's pick, so it goes on as a click on it would.
#include "DrawingWorkspace.hpp"

#include <exception>
#include <utility>
#include <vector>

#include <QGuiApplication>
#include <QJsonDocument>
#include <QRect>
#include <QStringList>
#include <QTimer>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../view/PickList.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {
namespace {

QString compactPick(const QJsonValue& pick) {
  return QString::fromUtf8(QJsonDocument(pick.toObject()).toJson(QJsonDocument::Compact));
}

// What the hover shows of a `drawing_pick` answer (mitcad#1691): its body's
// lines under its own marks.
QJsonArray hoverItems(const QJsonObject& answer) {
  QJsonArray items;
  const QJsonArray lines =
      answer.value(QStringLiteral("outline")).toObject().value(QStringLiteral("lines")).toArray();
  for (const QJsonValue& line : lines) {
    items.append(QJsonObject{{QStringLiteral("outline"), line}});
  }
  for (const QJsonValue& item : answer.value(QStringLiteral("items")).toArray()) {
    items.append(item);
  }
  return items;
}

} // namespace

bool DrawingWorkspace::pickListOpen() const { return m_pickList != nullptr && m_pickList->isOpen(); }

bool DrawingWorkspace::openPickList(int view, const QPointF& at, const QPoint& pointer) {
  if (m_tool == nullptr || m_tool->pick != SheetPick::Picks || !isOpen() || m_host.modelBusy()) {
    return false; // a job owns the design: the press stays a click
  }
  // While one pick of the Auto is placed, a held press may still choose its
  // second (not with Shift or Alt, which place it freely).
  const bool placing = m_sheetView->isPlacing();
  if (placing &&
      (!picksWhilePlacing() || DrawingSheetView::dragsFreely(QGuiApplication::queryKeyboardModifiers()))) {
    return false;
  }
  // Every pick of one annotation is on the view of the first.
  const int on = m_pickView != 0 ? m_pickView : view;
  if (on == 0) {
    return false;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drawing_pick")},
                    {QStringLiteral("drawing"), m_drawing},
                    {QStringLiteral("sheet"), m_sheet},
                    {QStringLiteral("view"), on},
                    {QStringLiteral("at"), QJsonArray{at.x(), at.y()}},
                    {QStringLiteral("choices"), true},
                    {QStringLiteral("outline"), true}};
  addWanted(query, m_options.value(m_tool->id));
  QJsonObject answer;
  try {
    answer = m_host.model().queryObject(query);
  } catch (const std::exception&) {
    return false; // the release's click says why
  }
  // The Dimension tool's same pick twice measures nothing (mitcad#1272):
  // its picks so far are not offered again.
  const bool dimension = m_tool->id == QStringLiteral("drawing.dimension");
  QJsonArray listed;
  for (const QJsonValue& choice : answer.value(QStringLiteral("choices")).toArray()) {
    if (!(dimension && m_toolPicks.contains(choice.toObject().value(QStringLiteral("pick"))))) {
      listed.append(choice);
    }
  }
  // One reference or none: the release picks as a click. One that a click
  // does not take (mitcad#3175: a point the view does not draw, a hole's
  // seam or rim point, where nothing drawn is within reach) is listed, as
  // the list is the only way to it.
  const bool clickTakesNothing = !answer.value(QStringLiteral("pick")).isObject();
  if (listed.isEmpty() || (listed.size() < 2 && !clickTakesNothing)) {
    return false;
  }
  // The press is the list's now; the hover's marks give way to the rows'.
  m_hoverTimer->stop();
  m_hoverView = -1;
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  m_pickChoices = listed;
  m_pickChoiceView = on;
  m_pickChoiceAt = at;
  m_pickChoiceSheet = sheetKey();
  m_pickChoicePlacing = placing;
  if (m_pickList == nullptr) {
    m_pickList = new PickList(m_sheetView);
    connect(m_pickList, &PickList::rowHovered, this, &DrawingWorkspace::hoverPickListRow);
    connect(m_pickList, &PickList::rowChosen, this,
            [this](int row, Qt::KeyboardModifiers /*modifiers*/) { choosePickListRow(row); });
    connect(m_pickList, &PickList::dismissed, this, [this](const QString& why) { closePickList(why); });
  }
  QStringList rows;
  for (const QJsonValue& choice : std::as_const(listed)) {
    const QString words = pickAnswerWords(choice.toObject());
    rows << (words.isEmpty() ? tr("Item of the view") : words);
  }
  m_pickList->open(rows, pointer, m_sheetView->rect().marginsRemoved(m_sheetView->fitMargins()), {});
  const QPoint place = m_sheetView->mapTo(m_sheetView->window(), pointer);
  qDebug().noquote() << QStringLiteral("Drawing pick list at %1,%2: %3 items: %4")
                            .arg(place.x())
                            .arg(place.y())
                            .arg(rows.size())
                            .arg(rows.join(QStringLiteral("; ")));
  // Where a click takes each row (window pixels), for UI tests.
  for (int row = 0; row < m_pickList->rowCount(); ++row) {
    const QRect rect = m_pickList->rowRect(row);
    if (rect.isEmpty()) {
      continue; // scrolled out of sight
    }
    const QPoint middle = m_pickList->mapTo(m_pickList->window(), rect.center());
    qDebug().noquote() << QStringLiteral("Drawing pick list row %1 %2 at %3,%4")
                              .arg(row + 1)
                              .arg(rows.at(row))
                              .arg(middle.x())
                              .arg(middle.y());
  }
  return true;
}

void DrawingWorkspace::closePickList(const QString& why) {
  if (m_pickChoices.isEmpty()) {
    return;
  }
  m_pickChoices = QJsonArray();
  if (m_pickList != nullptr) {
    m_pickList->dismiss();
  }
  // Only the marks a row showed go.
  m_sheetView->setHoverMarks(QJsonArray());
  m_sheetView->setHoverWords(QString());
  qDebug().noquote() << QStringLiteral("Drawing pick list closed: %1").arg(why);
}

void DrawingWorkspace::hoverPickListRow(int row) {
  if (row < 0 || row >= m_pickChoices.size()) {
    m_sheetView->setHoverMarks(QJsonArray());
    m_sheetView->setHoverWords(QString());
    return;
  }
  // The row's reference shown as the hover shows a click's: its body's
  // lines and its marks, its words at the foot of the sheet.
  const QJsonObject choice = m_pickChoices.at(row).toObject();
  const QString words = pickAnswerWords(choice);
  m_sheetView->setHoverMarks(hoverItems(choice));
  m_sheetView->setHoverWords(words);
  qDebug().noquote() << QStringLiteral("Drawing pick list hover %1 %2: %3")
                            .arg(row + 1)
                            .arg(words, compactPick(choice.value(QStringLiteral("pick"))));
}

void DrawingWorkspace::choosePickListRow(int row) {
  if (row < 0 || row >= m_pickChoices.size()) {
    return;
  }
  const QJsonObject choice = m_pickChoices.at(row).toObject();
  const int view = m_pickChoiceView;
  const QPointF at = m_pickChoiceAt;
  const bool placing = m_pickChoicePlacing;
  const bool sameSheet = m_pickChoiceSheet == sheetKey();
  qDebug().noquote() << QStringLiteral("Drawing pick list chose %1 %2: %3")
                            .arg(row + 1)
                            .arg(pickAnswerWords(choice), compactPick(choice.value(QStringLiteral("pick"))));
  closePickList(QStringLiteral("chosen"));
  // The tool, its picks and the sheet as they were when the list opened.
  if (m_tool == nullptr || m_tool->pick != SheetPick::Picks || !sameSheet || placing != m_sheetView->isPlacing()) {
    return;
  }
  if (placing) {
    // The Auto's second pick while its first is placed (mitcad#1272), as
    // a click on it then (secondPick).
    if (!picksWhilePlacing()) {
      return;
    }
    addPick(choice, m_pickView, at);
    placePicks();
    return;
  }
  // As the click's pick (pickRequested): the hover's question gives way.
  m_hoverTimer->stop();
  m_hoverView = -1;
  takePick(choice, view, at);
}

} // namespace mitcad::drawings
