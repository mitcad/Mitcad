// SPDX-License-Identifier: MIT
// A saw plan open in the drawing workspace (app/command-notes/saw-plan.md):
// its panel and what its buttons, the Cut Sheet tab and the right-click do,
// members of DrawingWorkspace kept apart from its own file. The dialogs are
// saw/SawTools.hpp's; the pages are the model's
// (core/model-drawing/src/saw_pages.rs).
#include "DrawingWorkspace.hpp"

#include <algorithm>

#include <QFormLayout>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QPushButton>
#include <QStringList>

#include "../browser/DocumentHost.hpp"
#include "../framework/Command.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../saw/SawTools.hpp"

namespace mitcad::drawings {
namespace {

QLabel* paragraph(const QString& text, const QString& name) {
  auto* label = new QLabel(text);
  label->setObjectName(name);
  label->setWordWrap(true);
  return label;
}

} // namespace

void DrawingWorkspace::fillSawPlanPanel() {
  const QString unit = m_host.model().lengthUnit();
  m_panelTitle->setText(tr("Saw Plan"));
  const auto button = [this](const QString& text, const QString& name, const QString& tip, auto act) {
    auto* made = new QPushButton(text);
    made->setObjectName(name);
    made->setToolTip(tip);
    connect(made, &QPushButton::clicked, this, [this, act] { afterEvent(act); });
    m_form->addRow(QString(), made);
  };
  const auto warn = [this](const QString& text, const QString& name) {
    QLabel* said = paragraph(text, name);
    setWarningStyleSheet(said);
    m_form->addRow(said);
  };
  // Out of date first, with the way to put it right.
  const QJsonArray changed = m_answer.value(QStringLiteral("out_of_date")).toArray();
  if (!changed.isEmpty()) {
    QStringList lines{tr("The design has changed since the plan was computed:")};
    for (const QJsonValue& change : changed) {
      lines << mitcad::modelMessage(userText(change.toString()));
    }
    warn(lines.join(QLatin1Char('\n')), QStringLiteral("sawPlanOutOfDate"));
    button(tr("Compute Again"), QStringLiteral("sawPlanCompute"),
           tr("Lays the saw plan out again from the design as it is now"), [this] { computeSawPlan(); });
  }
  for (const QJsonValue& value : m_answer.value(QStringLiteral("groups")).toArray()) {
    const QJsonObject group = value.toObject();
    m_form->addRow(tr("Material"),
                   panelValue(saw::groupText(group.value(QStringLiteral("material")).toString(),
                                             group.value(QStringLiteral("thickness")).toDouble(), unit)));
    m_form->addRow(tr("Sheets"), paragraph(saw::sheetsText(group.value(QStringLiteral("count")).toInt(),
                                                           group.value(QStringLiteral("bound")).toInt()),
                                           QStringLiteral("sawPlanSheets")));
    m_form->addRow(tr("Used"),
                   panelValue(tr("%1 %").arg(qRound(100.0 * group.value(QStringLiteral("used")).toDouble()))));
    const QJsonArray left = group.value(QStringLiteral("largest_left_over")).toArray();
    if (left.size() == 2) {
      const double one = left.at(0).toDouble();
      const double other = left.at(1).toDouble();
      m_form->addRow(tr("Largest left over"),
                     panelValue(saw::sizeText(std::max(one, other), std::min(one, other), unit)));
    }
  }
  for (const QJsonValue& warning : m_answer.value(QStringLiteral("warnings")).toArray()) {
    warn(mitcad::modelMessage(userText(warning.toString())), QStringLiteral("sawPlanWarning"));
  }
  button(tr("Edit Saw Plan…"), QStringLiteral("sawPlanEdit"), tr("The parts, the sheets they are cut from and the saw"),
         [this] { editSawPlan(); });
  button(tr("Find Savings…"), QStringLiteral("sawPlanSavings"),
         tr("Tries a parameter's values and lists how many sheets each takes"), [this] { findSawSavings(); });
  button(tr("Export PDF…"), QStringLiteral("sawPlanExport"), tr("Writes the pages, a sheet layout on each, to print"),
         [this] { exportDrawing(QStringLiteral("pdf")); });
}

void DrawingWorkspace::editSawPlan() {
  if (!isOpen() || !m_sawPlan) {
    return;
  }
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    return;
  }
  // The 3D view is under the sheet: no part is highlighted there.
  static_cast<void>(saw::editPlan(this, m_host, m_drawing, {}));
}

void DrawingWorkspace::computeSawPlan() {
  if (!isOpen() || !m_sawPlan) {
    return;
  }
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    return;
  }
  static_cast<void>(saw::computeAgain(m_host, m_drawing));
}

void DrawingWorkspace::findSawSavings() {
  if (!isOpen() || !m_sawPlan) {
    return;
  }
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    return;
  }
  static_cast<void>(saw::findSavings(this, m_host, m_drawing));
}

} // namespace mitcad::drawings
