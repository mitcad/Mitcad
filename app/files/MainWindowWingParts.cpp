// SPDX-License-Identifier: MIT
// Solid › Create › Wing Parts… (mitcad#7785;
// app/command-notes/wing-structure-parts.md, "Wing Parts"): what the dialog
// (files/WingPartsDialog.hpp) shows and does, asked from the model: the query
// `wing_production` and the commands `export_wing_production`, which changes
// no design, and `nest_wing_production`, one undo step. The structure
// selected is listed, else the design's first; without one a hint says what
// to make.
#include "../MainWindow.hpp"

#include <array>
#include <cstddef>
#include <exception>
#include <optional>
#include <utility>

#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QFormLayout>
#include <QJsonArray>
#include <QLabel>
#include <QList>
#include <QMessageBox>
#include <QPair>
#include <QPushButton>
#include <QScopedValueRollback>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Json.hpp"
#include "../framework/LengthField.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/SheetStockFields.hpp"
#include "../framework/UserText.hpp"
#include "WingPartsDialog.hpp"

namespace mitcad {
namespace {

QList<QPair<QString, QString>> wingStructures(const CommandContext& model) {
  QList<QPair<QString, QString>> structures;
  try {
    const QJsonObject timeline = model.queryObject({{QStringLiteral("query"), QStringLiteral("timeline")}});
    for (const QJsonValue& value : timeline.value(QStringLiteral("features")).toArray()) {
      const QJsonObject feature = value.toObject();
      if (feature.value(QStringLiteral("type")).toString() == QStringLiteral("wing_structure")) {
        structures.append(
            {feature.value(QStringLiteral("uid")).toString(), feature.value(QStringLiteral("name")).toString()});
      }
    }
  } catch (const std::exception&) {
    // None to list then.
  }
  return structures;
}

// The sheets the flat parts are nested on, as `nest_wing_production` takes
// them; empty when canceled. The sizes typed are offered again until MitCad
// closes.
QJsonObject askSheets(QWidget* parent, const QString& unit) {
  static std::array<double, 4> offered{1000.0, 300.0, 2.0, 3.0}; // mm, as the fields below
  struct Field {
    LengthField* field;
    QString label;
    const char* command;
  };
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("wingNestDialog"));
  dialog.setWindowTitle(MainWindow::tr("Nest Wing Parts"));
  auto* layout = new QVBoxLayout(&dialog);
  auto* note = new QLabel(MainWindow::tr("The grain of the sheets runs along their width."));
  note->setWordWrap(true);
  layout->addWidget(note);
  auto* form = new QFormLayout;
  layout->addLayout(form);
  const std::array<Field, 4> fields{
      Field{sheetstock::widthField(QStringLiteral("wingNestWidth"), unit), sheetstock::widthWords(), "width"},
      Field{sheetstock::heightField(QStringLiteral("wingNestHeight"), unit), sheetstock::heightWords(), "height"},
      Field{sheetstock::spacingField(QStringLiteral("wingNestSpacing"), unit, false), sheetstock::spacingWords(),
            "spacing"},
      Field{sheetstock::edgeField(QStringLiteral("wingNestEdge"), unit), sheetstock::edgeWords(), "edge"}};
  for (std::size_t i = 0; i < fields.size(); ++i) {
    fields[i].field->setMillimetres(offered[i]);
    form->addRow(fields[i].label, fields[i].field);
  }
  auto* problem = new QLabel;
  problem->setObjectName(QStringLiteral("wingNestProblem"));
  problem->setWordWrap(true);
  layout->addWidget(problem);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  QPushButton* nest = buttons->addButton(MainWindow::tr("&Nest"), QDialogButtonBox::AcceptRole);
  nest->setObjectName(QStringLiteral("wingNestOk"));
  nest->setDefault(true);
  layout->addWidget(buttons);
  const auto check = [&fields, problem, nest] {
    QString first;
    for (const Field& each : fields) {
      first = first.isEmpty() ? each.field->problem() : first;
    }
    nest->setEnabled(sheetstock::showProblem(problem, first));
  };
  for (const Field& each : fields) {
    QObject::connect(each.field, &LengthField::lengthChanged, &dialog, check);
  }
  check();
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return {};
  }
  QJsonObject sheets;
  for (std::size_t i = 0; i < fields.size(); ++i) {
    sheets.insert(QLatin1String(fields[i].command), fields[i].field->length());
    if (const std::optional<double> plain = fields[i].field->millimetres()) {
      offered[i] = *plain;
    }
  }
  return sheets;
}

} // namespace

CommandDef MainWindow::wingPartsCommand() {
  CommandDef def;
  def.id = QStringLiteral("solid.wing_parts");
  def.name = tr("Wing Parts…");
  def.icon = QStringLiteral("wing-parts");
  def.tooltip = tr("Lists what a Wing Structure is cut from and writes the files to make it");
  def.kind = CommandDef::Kind::Action;
  def.mode = CommandDef::Mode::Model;
  def.keywords = {QStringLiteral("wing"),     QStringLiteral("rib"),      QStringLiteral("cut list"),
                  QStringLiteral("dxf"),      QStringLiteral("balsa"),    QStringLiteral("laser"),
                  QStringLiteral("nest"),     QStringLiteral("stock"),    QStringLiteral("workshop"),
                  QStringLiteral("aircraft"), QStringLiteral("part list")};
  def.run = [this] { showWingParts(); };
  return def;
}

void MainWindow::showWingParts() {
  if (m_mode != Mode::Idle) {
    showError(changeBlockedReason());
    return;
  }
  const QList<QPair<QString, QString>> structures = wingStructures(*this);
  if (structures.isEmpty()) {
    qInfo().noquote() << QStringLiteral("Wing Parts: the design has no Wing Structure");
    showHint(tr("Make the ribs and spars with Wing Structure first."));
    return;
  }
  // The one a body or a timeline item is selected of.
  QString chosen;
  for (const SelectionItem& item : std::as_const(m_selection)) {
    const QString feature = item.kind == SelectKind::Feature ? item.owner : item.creatingFeature();
    const QString body = item.owner.section(QLatin1Char('.'), 0, 0);
    for (const auto& structure : structures) {
      if (chosen.isEmpty() && (structure.first == feature || structure.first == body)) {
        chosen = structure.first;
      }
    }
  }

  // The dialog tells a refusal itself, not the band behind it.
  const auto refusal = [this] { return m_lastCancelled ? QString() : modelMessage(m_lastError); };
  WingPartsHost host;
  host.unit = lengthUnit();
  host.mass = [this](double kilograms) { return idleMassText(kilograms); };
  host.read = [this](const QString& structure, QJsonObject& answer, QString& error) {
    try {
      answer = jobQuery({{QStringLiteral("query"), QStringLiteral("wing_production")},
                         {QStringLiteral("uid"), structure}},
                        tr("Listing the wing's parts"));
      return true;
    } catch (const std::exception& e) {
      error = modelMessage(errorText(e));
      return false;
    }
  };
  host.write = [this, refusal](const QString& structure, const QString& folder, bool replace, QJsonObject& answer,
                               QString& error) {
    const QScopedValueRollback<bool> told(m_previewCommand, true);
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("export_wing_production")},
                        {QStringLiteral("uid"), structure},
                        {QStringLiteral("directory"), folder}};
    if (replace) {
      command.insert(QStringLiteral("replace"), true);
    }
    if (!runCommand(command, &answer)) {
      error = refusal();
      return false;
    }
    return true;
  };
  WingPartsDialog* shown = nullptr; // the parent of its own dialogs
  // A warning, as nothing brings the files back (docs/ui/feedback.md).
  host.mayReplace = [&shown](const QStringList& files) {
    QMessageBox box(QMessageBox::Warning, tr("Replace Files"),
                    tr("Replace the files that are already in the folder: %1?").arg(WingPartsDialog::filesText(files)),
                    QMessageBox::NoButton, shown);
    box.setObjectName(QStringLiteral("wingPartsReplaceWarning"));
    box.setInformativeText(tr("What is in them now will be lost. Undo does not bring it back."));
    QPushButton* replace = box.addButton(tr("&Replace"), QMessageBox::DestructiveRole);
    replace->setObjectName(QStringLiteral("wingPartsReplace"));
    QPushButton* cancel = box.addButton(QMessageBox::Cancel);
    cancel->setObjectName(QStringLiteral("wingPartsReplaceCancel"));
    box.setDefaultButton(cancel);
    box.setEscapeButton(cancel);
    prepareModal(&box);
    execDialog(&box);
    return box.clickedButton() == replace;
  };
  host.chooseFolder = [&shown](const QString& start) { return dialogDirectory(shown, tr("Wing Parts Folder"), start); };
  if (canChangeModel()) {
    host.nest = [this, refusal, &shown](const QString& structure, QString& done, QString& error) {
      QJsonObject command = askSheets(shown, lengthUnit());
      if (command.isEmpty()) {
        return false;
      }
      command.insert(QStringLiteral("cmd"), QStringLiteral("nest_wing_production"));
      command.insert(QStringLiteral("uid"), structure);
      QJsonObject answer;
      if (!runPreviewCommand(command, &answer)) {
        error = refusal();
        return false;
      }
      commandApplied(command);
      const QJsonArray nests = answer.value(QStringLiteral("nests")).toArray();
      int sheets = 0;
      QStringList lines;
      for (const QJsonValue& value : nests) {
        const QJsonObject nest = value.toObject();
        sheets += static_cast<int>(nest.value(QStringLiteral("sheets")).toArray().size());
        for (const QJsonValue& warning : nest.value(QStringLiteral("warnings")).toArray()) {
          lines << modelMessage(userText(warning.toString()));
        }
      }
      lines.prepend(tr("%1 on %2, each sheet with a setup of its own in the Browser.")
                        .arg(tr("%n nest(s)", nullptr, static_cast<int>(nests.size())),
                             tr("%n sheet(s)", nullptr, sheets)));
      done = lines.join(QLatin1Char('\n'));
      qInfo().noquote() << QStringLiteral("Wing Parts nested: %1 nests, %2 sheets, %3 warnings, %4 removed")
                               .arg(nests.size())
                               .arg(sheets)
                               .arg(lines.size() - 1)
                               .arg(answer.value(QStringLiteral("removed")).toArray().size());
      return true;
    };
  } else {
    host.nestRefusal = changeBlockedReason();
  }

  WingPartsDialog dialog(structures, chosen, dialogFolder(DialogGroup::Export), host, this);
  shown = &dialog;
  prepareModal(&dialog);
  execDialog(&dialog);
  if (!dialog.exportedFolder().isEmpty()) {
    rememberDialogFolder(DialogGroup::Export,
                         QDir(dialog.exportedFolder()).filePath(QStringLiteral("parts")));
  }
}

} // namespace mitcad
