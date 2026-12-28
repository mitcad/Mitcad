// SPDX-License-Identifier: MIT
#include "StepAnnotations.hpp"

#include <QDialog>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QIcon>
#include <QJsonArray>
#include <QJsonValue>
#include <QLabel>
#include <QMessageBox>
#include <QObject>
#include <QPushButton>
#include <QTreeWidget>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/PanelTree.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

namespace {

// The report's columns: the row's status, the annotation and what became
// of it.
enum Column { kStatus = 0, kAnnotation, kNote, kColumns };

} // namespace

std::optional<bool> askStepAnnotations(QWidget* parent, const QString& file) {
  const QString name = QFileInfo(file).fileName();
  QMessageBox box(QMessageBox::Question, QObject::tr("Import Annotations"),
                  QObject::tr("%1 has annotations as data. Import them on the bodies' faces and edges, or the bodies "
                              "only?")
                      .arg(name),
                  QMessageBox::Cancel, parent);
  box.setObjectName(QStringLiteral("importStepAnnotations"));
  QPushButton* with = box.addButton(QObject::tr("Include &Annotations"), QMessageBox::AcceptRole);
  with->setToolTip(QObject::tr("Dimensions, tolerances, datums and notes become annotations of the design"));
  QPushButton* without = box.addButton(QObject::tr("&Bodies Only"), QMessageBox::AcceptRole);
  without->setToolTip(QObject::tr("Leave the file's annotations out"));
  box.setDefaultButton(with);
  qDebug().noquote() << QStringLiteral("Import Annotations dialog opened: %1").arg(logname::file(name));
  prepareModal(&box);
  execDialog(&box);
  std::optional<bool> chosen;
  if (box.clickedButton() == with) {
    chosen = true;
  } else if (box.clickedButton() == without) {
    chosen = false;
  }
  qDebug().noquote() << QStringLiteral("Import Annotations: %1")
                            .arg(!chosen  ? QStringLiteral("cancelled")
                                 : *chosen ? QStringLiteral("include")
                                           : QStringLiteral("bodies only"));
  return chosen;
}

QStringList annotationRemarks(const QJsonObject& imported) {
  QStringList lines;
  const QJsonArray remarks =
      imported.value(QStringLiteral("annotations")).toObject().value(QStringLiteral("remarks")).toArray();
  for (const QJsonValue& value : remarks) {
    const QJsonObject remark = value.toObject();
    const QString name = modelMessage(remark.value(QStringLiteral("name")).toString());
    const QString text = modelMessage(remark.value(QStringLiteral("text")).toString());
    lines << (name.isEmpty() ? text : QStringLiteral("%1: %2").arg(name, text));
  }
  return lines;
}

void showAnnotationReport(QWidget* parent, const QString& file, const QJsonObject& imported) {
  const QJsonObject annotations = imported.value(QStringLiteral("annotations")).toObject();
  const QJsonArray remarks = annotations.value(QStringLiteral("remarks")).toArray();
  if (remarks.isEmpty()) {
    return;
  }
  const int added = annotations.value(QStringLiteral("added")).toInt();
  const int asNotes = annotations.value(QStringLiteral("as_notes")).toInt();
  const int disagree = annotations.value(QStringLiteral("disagree")).toInt();
  const int leftOut = annotations.value(QStringLiteral("left_out")).toInt();

  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("annotationReport"));
  dialog.setWindowTitle(QObject::tr("Import Report"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* verdict = new QLabel(QStringLiteral("%1&nbsp;<b>%2</b>")
                                 .arg(noticeIconHtml(NoticeLevel::Warning, 16),
                                      QObject::tr("%n annotation(s) of the file came in.", nullptr, added)));
  verdict->setObjectName(QStringLiteral("annotationReportVerdict"));
  verdict->setWordWrap(true);
  layout->addWidget(verdict);
  QStringList counts;
  if (asNotes > 0) {
    counts << QObject::tr("As notes: %1.").arg(asNotes);
  }
  if (disagree > 0) {
    counts << QObject::tr("With a value the geometry does not have: %1.").arg(disagree);
  }
  if (leftOut > 0) {
    counts << QObject::tr("Left out: %1.").arg(leftOut);
  }
  if (!counts.isEmpty()) {
    auto* label = new QLabel(counts.join(QLatin1Char(' ')));
    label->setObjectName(QStringLiteral("annotationReportCounts"));
    label->setWordWrap(true);
    layout->addWidget(label);
  }
  auto* rows = new QTreeWidget;
  rows->setObjectName(QStringLiteral("annotationReportRows"));
  rows->setAccessibleName(QObject::tr("Annotations with a remark"));
  panel::setCompactIndentation(rows, panel::Indent::Flat);
  rows->setColumnCount(kColumns);
  rows->setHeaderLabels({QObject::tr("Status"), QObject::tr("Annotation"), QObject::tr("Note")});
  rows->setRootIsDecorated(false);
  rows->setUniformRowHeights(true);
  const QIcon warning = noticeIcon(NoticeLevel::Warning);
  for (const QJsonValue& value : remarks) {
    const QJsonObject remark = value.toObject();
    const QString name = modelMessage(remark.value(QStringLiteral("name")).toString());
    const QString note = modelMessage(remark.value(QStringLiteral("text")).toString());
    auto* row = new QTreeWidgetItem(rows, {QString(), name, note});
    row->setIcon(kStatus, warning);
    row->setToolTip(kStatus, note);
    row->setData(kStatus, Qt::AccessibleTextRole, QObject::tr("Warning"));
    row->setToolTip(kAnnotation, name);
    row->setToolTip(kNote, note);
  }
  rows->resizeColumnToContents(kStatus);
  rows->resizeColumnToContents(kAnnotation);
  layout->addWidget(rows, 1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  buttons->button(QDialogButtonBox::Close)->setDefault(true);
  layout->addWidget(buttons);
  dialog.resize(680, 420);
  qDebug().noquote() << QStringLiteral("Import report annotations: %1: %2 in, %3 as notes, %4 disagree, %5 left out, "
                                       "%6 remarks")
                            .arg(logname::file(file))
                            .arg(added)
                            .arg(asNotes)
                            .arg(disagree)
                            .arg(leftOut)
                            .arg(remarks.size());
  prepareModal(&dialog);
  execDialog(&dialog);
}

} // namespace mitcad
