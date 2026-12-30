// SPDX-License-Identifier: MIT
#include "ImportHistoryChoice.hpp"

#include <QBoxLayout>
#include <QCoreApplication>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFileInfo>
#include <QLabel>
#include <QPushButton>
#include <QRadioButton>
#include <QStyle>
#include <QVBoxLayout>
#include <QWidget>
#include <QtLogging>

#include "../framework/Dialogs.hpp"
#include "../mcp/LogNames.hpp"
#include "FileFormats.hpp"

namespace mitcad {
namespace {

// The file's texts in the context ImportHistoryChoice, where lupdate records
// them too.
struct Text {
  Q_DECLARE_TR_FUNCTIONS(ImportHistoryChoice)
};

// A choice with what it means under it, as wide as the dialog.
QRadioButton* addChoice(QVBoxLayout* layout, const QString& label, const char* name, const QString& meaning) {
  auto* button = new QRadioButton(label);
  button->setObjectName(QString::fromLatin1(name));
  button->setAccessibleDescription(meaning);
  layout->addWidget(button);
  auto* text = new QLabel(meaning);
  text->setWordWrap(true);
  text->setContentsMargins(button->style()->pixelMetric(QStyle::PM_ExclusiveIndicatorWidth) +
                               button->style()->pixelMetric(QStyle::PM_RadioButtonLabelSpacing),
                           0, 0, 0);
  layout->addWidget(text);
  return button;
}

} // namespace

bool importAsksHistoryChoice(const QString& path) {
  const QString suffix = QFileInfo(path).suffix().toLower();
  switch (fileKind(path)) {
  case FileKind::F3d:
  case FileKind::FreeCad:
  case FileKind::Solidcraft:
    return true;
  case FileKind::Ipt:
    return suffix != QLatin1String("iam");
  case FileKind::Sldprt:
    return suffix != QLatin1String("sldasm");
  default:
    return false;
  }
}

bool ImportHistoryChoice::preservesHistory() const {
  return history != nullptr && history->isEnabled() && history->isChecked();
}

ImportHistoryChoice addImportHistoryChoice(QWidget* dialog, QBoxLayout* layout) {
  ImportHistoryChoice choice;
  choice.rows = new QWidget(dialog);
  auto* rows = new QVBoxLayout(choice.rows);
  rows->setContentsMargins(0, 0, 0, 0);
  choice.geometry =
      addChoice(rows, Text::tr("Preserve &geometry"), "importPreserveGeometry",
                Text::tr("A feature that does not rebuild as in the file is replaced by the body stored in the file. "
                         "The shape is kept, but that feature can no longer be edited."));
  choice.history =
      addChoice(rows, Text::tr("Preserve &parametric history"), "importPreserveHistory",
                Text::tr("A feature that does not rebuild stays in the timeline with its error, and the features "
                         "after it stay linked to it. The geometry may be incomplete until you repair them."));
  choice.geometry->setChecked(true);
  layout->addWidget(choice.rows);
  return choice;
}

QString importHistoryChoiceName(bool preserveHistory) {
  return preserveHistory ? QStringLiteral("Preserve parametric history") : QStringLiteral("Preserve geometry");
}

std::optional<bool> askImportHistory(QWidget* parent, const QString& file, int files) {
  const QString name = QFileInfo(file).fileName();
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("importDesign"));
  dialog.setWindowTitle(Text::tr("Import Design"));
  dialog.setMinimumWidth(420);
  auto* layout = new QVBoxLayout(&dialog);
  auto* text = new QLabel(files > 1 ? Text::tr("Import %n files with their features.", nullptr, files)
                                    : Text::tr("Import %1 with its features.").arg(name));
  text->setWordWrap(true);
  layout->addWidget(text);
  const ImportHistoryChoice choice = addImportHistoryChoice(&dialog, layout);
  // (In the dialog before Import is made its default, as Import Assembly's.)
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, &dialog);
  QPushButton* importButton = buttons->button(QDialogButtonBox::Ok);
  importButton->setText(Text::tr("&Import"));
  importButton->setToolTip(Text::tr("Import with this choice"));
  buttons->button(QDialogButtonBox::Cancel)->setAutoDefault(false);
  importButton->setDefault(true);
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  layout->addWidget(buttons);
  choice.geometry->setFocus();
  qDebug().noquote() << QStringLiteral("Import Design dialog opened: %1").arg(logname::file(name));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qDebug().noquote() << QStringLiteral("Import Design: %1: canceled").arg(logname::file(name));
    return std::nullopt;
  }
  const bool preserve = choice.preservesHistory();
  qDebug().noquote() << QStringLiteral("Import Design: %1: %2").arg(logname::file(name), importHistoryChoiceName(preserve));
  return preserve;
}

} // namespace mitcad
