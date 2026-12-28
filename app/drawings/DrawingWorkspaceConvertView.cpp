// SPDX-License-Identifier: MIT
// Convert to Base View and Convert to Projected View… of a drawing's view
// (mitcad#6966, GitHub mitcad/Mitcad#1981,
// app/command-notes/convert-drawing-view.md), from the view's right-click
// menu on the sheet and its row's in the Drawings card: the model's
// `convert_drawing_view`, one undo step each. The second waits for a click
// on the view the converted one is to come from; Esc or a right click ends
// it, a refusal is said in the status bar and the click asked again.
#include "DrawingWorkspace.hpp"

#include <QDebug>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QMenu>
#include <QString>
#include <QStringList>

#include "../browser/DocumentHost.hpp"
#include "DrawingSheetView.hpp"
#include "DrawingTools.hpp"

namespace mitcad::drawings {

void DrawingWorkspace::addConversion(QMenu& menu, QStringList& entries, int view) {
  const SheetView* shown = m_sheetView->view(view);
  if (shown == nullptr) {
    return;
  }
  const QString subject =
      shown->json.value(QStringLiteral("subject")).toObject().value(QStringLiteral("type")).toString();
  const QString to = viewConversion(shown->type, subject != QStringLiteral("flat_pattern") &&
                                                     subject != QStringLiteral("model_space"));
  if (to.isEmpty()) {
    return;
  }
  entries << viewConversionName(to);
  // After the menu, which has the events to itself.
  menu.addAction(entries.last(), this, [this, view, to] {
    afterEvent([this, view, to] { convertView(m_drawing, m_sheet, view, to); });
  });
}

void DrawingWorkspace::convertView(const QString& drawing, int sheet, int view, const QString& to) {
  if (to == QStringLiteral("base")) {
    run({{QStringLiteral("cmd"), QStringLiteral("convert_drawing_view")},
         {QStringLiteral("drawing"), drawing},
         {QStringLiteral("view"), view},
         {QStringLiteral("to"), to}});
    return;
  }
  if (!isOpen() || drawing != m_drawing || m_cutSheet) {
    return;
  }
  // An open drawing sketch would take the click (mitcad#6819); the title
  // block edited is kept, as with Done.
  afterOpenSketch(viewConversionName(to), [this, sheet, view] {
    if (!keepTitleBlock() || !switchSheet(sheet)) {
      return;
    }
    setTool(nullptr);
    m_convertView = view;
    m_sheetView->setPick(SheetPick::Picks, false);
    // Its Esc goes to the sheet, not to the card's list.
    m_sheetView->setFocus(Qt::OtherFocusReason);
    qDebug().noquote() << QStringLiteral("Drawing Convert to Projected View: view %1 waits for its parent").arg(view);
    showHint();
  });
}

bool DrawingWorkspace::convertPick(int parent) {
  if (m_convertView == 0) {
    return false;
  }
  const int view = m_convertView;
  if (parent <= 0) {
    m_host.showStatus(tr("Click on a view."), NoticeLevel::Hint);
    return true;
  }
  // The view may be gone meanwhile (Undo of the step that added it).
  bool there = false;
  const QJsonArray sheets = m_answer.value(QStringLiteral("sheets")).toArray();
  for (const QJsonValue& value : sheets.at(m_sheet).toObject().value(QStringLiteral("views")).toArray()) {
    there = there || value.toObject().value(QStringLiteral("id")).toInt() == view;
  }
  if (!there) {
    endConvertPick();
    m_host.showStatus(tr("The view to convert is gone from the sheet."), NoticeLevel::Hint);
    return true;
  }
  if (run({{QStringLiteral("cmd"), QStringLiteral("convert_drawing_view")},
           {QStringLiteral("drawing"), m_drawing},
           {QStringLiteral("view"), view},
           {QStringLiteral("to"), QStringLiteral("projected")},
           {QStringLiteral("parent"), parent}})) {
    endConvertPick();
  }
  // Refused: the status bar says why (run), another view may be clicked.
  return true;
}

void DrawingWorkspace::endConvertPick() {
  if (m_convertView == 0) {
    return;
  }
  qDebug().noquote() << QStringLiteral("Drawing Convert to Projected View ended: view %1").arg(m_convertView);
  m_convertView = 0;
  m_sheetView->setPick(SheetPick::None, false);
  showHint();
}

} // namespace mitcad::drawings
