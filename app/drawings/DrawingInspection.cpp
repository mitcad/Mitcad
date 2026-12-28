// SPDX-License-Identifier: MIT
// Inspection balloons, fiducials and inspection tables on the sheet
// (mitcad#6963; app/command-notes/inspection-balloons.md,
// docs/user-guide/outputs.md "Inspection balloons and the inspection
// table"). The items, their numbers and what the tables list are the
// model's (core/model-api/src/drawing_annotations/inspection.rs); here:
//
// - Inspection Balloon numbers the annotations selected when it starts,
//   then each one clicked, until Esc. A click beside every one, or on one
//   of the model's that a view brings in, is told as a hint.
// - Fiducial takes an item (its balloon, its row in an inspection table or
//   a fiducial clicked, or the panel's Item), then a click where the mark
//   goes, also on another sheet shown meanwhile; until Esc.
// - Renumber Inspection Balloons.
// - An inspection table's own rows of its panel, and its cells typed in
//   place on the sheet.
#include "../browser/DocumentHost.hpp"
#include "DrawingSheetView.hpp"
#include "DrawingWorkspace.hpp"

#include <optional>

#include <QCheckBox>
#include <QDebug>
#include <QFormLayout>
#include <QJsonArray>
#include <QLineEdit>
#include <QPushButton>

#include "SheetDrawnPicks.hpp"

namespace mitcad {
namespace drawings {

namespace {

const QString kBalloonTool = QStringLiteral("drawing.inspection_balloon");
const QString kFiducialTool = QStringLiteral("drawing.fiducial");
const QString kTableTool = QStringLiteral("drawing.inspection_table");

} // namespace

QJsonArray DrawingWorkspace::inspectionItems() const {
  return m_answer.value(QStringLiteral("inspection")).toArray();
}

QList<QPair<QString, QString>> DrawingWorkspace::inspectionItemChoices() const {
  QList<QPair<QString, QString>> out;
  for (const QJsonValue& value : inspectionItems()) {
    const QJsonObject item = value.toObject();
    const QString number = QString::number(item.value(QStringLiteral("item")).toInt());
    const QString name = item.value(QStringLiteral("name")).toString();
    out.append({number, name.isEmpty() ? number : QStringLiteral("%1 %2").arg(number, name)});
  }
  return out;
}

void DrawingWorkspace::inspectionToolStarted(const QString& id) {
  if (id == kFiducialTool) {
    // The balloon selected alone is the item picked.
    const SheetAnnotation* shown = m_sheetView->annotation(m_sheetView->selectedAnnotation());
    const bool balloon = shown != nullptr && m_sheetView->selectionSize() == 1 &&
                         shown->type == QStringLiteral("inspection_balloon");
    chooseFiducialItem(balloon ? shown->json.value(QStringLiteral("item")).toInt() : 0);
    return;
  }
  if (id != kBalloonTool) {
    return;
  }
  // The annotations selected before the tool, those without a balloon.
  QList<int> numbered;
  for (const QJsonValue& value : inspectionItems()) {
    numbered << value.toObject().value(QStringLiteral("of")).toInt();
  }
  ToolPicks picks;
  for (const int annotation : m_sheetView->selectedAnnotations()) {
    const SheetAnnotation* shown = m_sheetView->annotation(annotation);
    if (shown != nullptr && takesInspectionBalloon(shown->type) && !shown->broken && !numbered.contains(annotation)) {
      picks.picks.append(annotation);
    }
  }
  if (picks.picks.isEmpty()) {
    return;
  }
  const DrawingToolDef* tool = drawingTool(id);
  afterEvent([this, tool, picks] {
    if (m_tool == tool) {
      run(toolCommand(*tool, picks, {}));
    }
  });
}

void DrawingWorkspace::chooseFiducialItem(int item) {
  m_options[kFiducialTool].insert(QStringLiteral("item"), item > 0 ? QString::number(item) : QString());
  if (m_tool == nullptr || m_tool->id != kFiducialTool) {
    return;
  }
  // The item known: the next click is the mark's place, on this sheet or
  // another one shown before it.
  m_sheetView->setPick(item > 0 ? SheetPick::Point : SheetPick::InspectionItem, false);
  qDebug().noquote() << QStringLiteral("Drawing fiducial item: %1")
                            .arg(item > 0 ? QString::number(item) : QStringLiteral("none"));
  showHint();
  fillPanel();
}

int DrawingWorkspace::fiducialItem() const {
  if (m_tool == nullptr || m_tool->id != kFiducialTool) {
    return 0;
  }
  return m_options.value(kFiducialTool).value(QStringLiteral("item")).toInt();
}

bool DrawingWorkspace::pickedInspection(ToolPicks picks) {
  if (m_tool == nullptr ||
      (m_tool->id != kBalloonTool && m_tool->id != kFiducialTool && m_tool->id != kTableTool)) {
    return false;
  }
  const DrawingToolDef* tool = m_tool;
  if (tool->id == kBalloonTool) {
    if (picks.picks.isEmpty()) {
      // A pick still missing is a hint: the tool waits for the next click
      // (mitcad#7123). One of the model's annotations is drawn there but is
      // not the drawing's own, which a balloon numbers.
      const bool models = !picks.points.isEmpty() && m_sheetView->modelItemAt(picks.points.last()) != nullptr;
      m_host.showStatus(models ? tr("This annotation is the model's, not the drawing's own. To number it, first "
                                    "select its view and click Keep Model Annotations.")
                               : tr("Click a dimension or another annotation: there is none there."),
                        NoticeLevel::Hint);
      return true;
    }
    run(toolCommand(*tool, picks, {}));
    showHint();
    return true;
  }
  if (tool->id == kFiducialTool && fiducialItem() == 0) {
    const int item = picks.picks.isEmpty() ? 0 : picks.picks.first().toInt();
    if (item == 0) {
      m_host.showStatus(tr("Click an inspection balloon or its row in the inspection table: there is none there."),
                        NoticeLevel::Hint);
      return true;
    }
    chooseFiducialItem(item);
    return true;
  }
  if (picks.points.isEmpty()) {
    return true;
  }
  // The place: a table's on what is drawn on the sheet near the click, as
  // Custom Table's; else on the grid while it is on (a fiducial's on its
  // view's); with Shift or Alt where it is clicked.
  const QPointF clicked = picks.points.last();
  std::optional<QPointF> place;
  if (placeSnapsToDrawn(tool->id, true)) {
    place = drawnPlace(clicked);
  }
  if (!place && !DrawingSheetView::dragsFreely(m_sheetView->releaseModifiers())) {
    place = gridPoint(tool->id == kFiducialTool ? picks.view : 0, clicked, QString());
  }
  if (place) {
    picks.points.last() = *place;
  }
  QJsonObject result;
  const bool done = run(toolCommand(*tool, picks, m_options.value(tool->id)), &result);
  if (!done) {
    showHint();
    return true;
  }
  if (tool->id == kFiducialTool) {
    // The tool stays for the next one.
    chooseFiducialItem(0);
    return true;
  }
  // One table at a time: selected, its panel shown.
  setTool(nullptr);
  m_sheetView->selectAnnotation(result.value(QStringLiteral("annotation")).toInt());
  return true;
}

void DrawingWorkspace::renumberInspection() {
  if (!isOpen() || m_cutSheet) {
    return;
  }
  QJsonObject result;
  if (!run({{QStringLiteral("cmd"), QStringLiteral("renumber_inspection_balloons")},
            {QStringLiteral("drawing"), m_drawing}},
           &result)) {
    return;
  }
  const int renumbered = result.value(QStringLiteral("renumbered")).toInt();
  const int removed = static_cast<int>(result.value(QStringLiteral("removed")).toArray().size());
  qDebug().noquote() << QStringLiteral("Drawing inspection balloons renumbered: %1, removed %2")
                            .arg(renumbered)
                            .arg(removed);
  if (renumbered == 0 && removed == 0) {
    setStatus(tr("The inspection balloons are already numbered without gaps."), false);
  }
}

void DrawingWorkspace::inspectionCellTyped(int balloon, const QString& column, const QString& text) {
  editAnnotation(inspectionCellEdit(m_drawing, balloon, column, text));
}

void DrawingWorkspace::fillInspectionBalloonPanel(int id, const QJsonObject& json) {
  // The item's name, as its row of the inspection tables shows it.
  const QString shown = json.value(QStringLiteral("cells")).toObject().value(QStringLiteral("name")).toString();
  auto* name = new QLineEdit(shown);
  name->setObjectName(QStringLiteral("drawingInspectionName"));
  name->setToolTip(tr("The item's name in the inspection table"));
  connect(name, &QLineEdit::editingFinished, this, [this, id, name, shown] {
    const QString text = name->text().trimmed();
    if (text != shown) {
      inspectionCellTyped(id, QStringLiteral("name"), text);
    }
  });
  m_form->addRow(tr("Name"), name);
  addRenumberRow();
}

void DrawingWorkspace::addRenumberRow() {
  auto* renumber = new QPushButton(tr("Renumber Inspection Balloons"));
  renumber->setObjectName(QStringLiteral("drawingInspectionRenumber"));
  renumber->setToolTip(tr("Numbers the drawing's items again without gaps, those of deleted dimensions taken away"));
  connect(renumber, &QPushButton::clicked, this, [this] { afterEvent([this] { renumberInspection(); }); });
  m_form->addRow(renumber);
}

void DrawingWorkspace::fillInspectionTableRows(int id, const QJsonObject& json) {
  // The table's own columns by their names, as a Bill of Materials' More
  // Columns; their cells are typed on the sheet.
  QStringList names;
  for (const QJsonValue& name : json.value(QStringLiteral("own_columns")).toArray()) {
    names << name.toString();
  }
  const auto send = [this, id](const QJsonObject& edit) { editAnnotation(inspectionTableEdit(m_drawing, id, edit)); };
  const QString before = names.join(QStringLiteral(", "));
  auto* more = new QLineEdit(before);
  more->setObjectName(QStringLiteral("drawingInspectionColumns"));
  more->setPlaceholderText(tr("Column names"));
  more->setToolTip(tr("Columns of your own, separated by commas"));
  connect(more, &QLineEdit::editingFinished, this, [more, before, send] {
    if (more->text() != before) {
      send({{QStringLiteral("own_columns"), inspectionColumnNames(more->text())}});
    }
  });
  m_form->addRow(tr("More Columns"), more);
  auto* signOff = new QCheckBox(tr("Final Sign-off Row"));
  signOff->setObjectName(QStringLiteral("drawingInspectionSignOff"));
  signOff->setChecked(json.value(QStringLiteral("sign_off")).toBool(true));
  signOff->setToolTip(tr("A last row to sign: Serial Number, Purchase Order, Company Name, Signatory, Date-Time and "
                         "Signature"));
  connect(signOff, &QCheckBox::toggled, this, [send](bool on) { send({{QStringLiteral("sign_off"), on}}); });
  m_form->addRow(signOff);
  addRenumberRow();
}

void DrawingWorkspace::setFillableFields(bool on) {
  if (on == m_fillableFields) {
    return;
  }
  m_fillableFields = on;
  qDebug().noquote() << QStringLiteral("Drawing Fillable Inspection Fields: %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  emit fillableFieldsChanged(on);
}

} // namespace drawings
} // namespace mitcad
