// SPDX-License-Identifier: MIT
#include "NozzlePlatesDialog.hpp"

#include <cstddef>
#include <exception>
#include <utility>

#include <QComboBox>
#include <QDialogButtonBox>
#include <QGridLayout>
#include <QJsonValue>
#include <QLabel>
#include <QPushButton>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/Command.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "NozzleAssignments.hpp"
#include "PrintItemsHost.hpp"

namespace mitcad {
namespace {

// The choice of the one print of a design without plates: no plate's id.
const char* kBuild = "build";

} // namespace

NozzlePlatesDialog::NozzlePlatesDialog(PrintItemsHost& host, const QJsonArray& choose, const QJsonArray& plates,
                                       QWidget* parent)
    : QDialog(parent), m_host(host) {
  setWindowTitle(tr("Nozzle Assignments"));
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("The imported project assigns its filaments to nozzles. Choose where each plate's "
                              "assignments go in this design."));
  intro->setWordWrap(true);
  layout->addWidget(intro);
  auto* grid = new QGridLayout;
  grid->setColumnStretch(1, 1);
  int line = 0;
  for (const QJsonValue& value : choose) {
    const QJsonObject plate = value.toObject();
    Row row;
    row.nozzles = plate.value(QStringLiteral("nozzles")).toArray();
    row.name = plate.value(QStringLiteral("name")).toString().trimmed();
    if (row.name.isEmpty()) {
      row.name = tr("Plate %1").arg(plate.value(QStringLiteral("number")).toInt());
    }
    auto* label = new QLabel(tr("%1 (%2)").arg(row.name, nozzlesText(row.nozzles)));
    label->setTextFormat(Qt::PlainText);
    row.target = new QComboBox;
    row.target->setObjectName(QStringLiteral("nozzlePlate_%1").arg(line));
    row.target->setAccessibleName(tr("Where the nozzles of %1 go").arg(row.name));
    row.target->setToolTip(tr("The plate that takes these nozzle assignments"));
    row.target->addItem(tr("Do not use"), QString());
    if (plates.isEmpty()) {
      row.target->addItem(tr("This design's print"), QString::fromLatin1(kBuild));
    }
    for (const QJsonValue& own : plates) {
      row.target->addItem(own.toObject().value(QStringLiteral("name")).toString(),
                          own.toObject().value(QStringLiteral("id")).toString());
    }
    connect(row.target, &QComboBox::activated, this, [this, line] { chosen(line); });
    grid->addWidget(label, line, 0);
    grid->addWidget(row.target, line, 1);
    m_rows.push_back(row);
    ++line;
  }
  layout->addLayout(grid);
  m_message = new QLabel;
  m_message->setWordWrap(true);
  setErrorStyleSheet(m_message);
  m_message->hide();
  layout->addWidget(m_message);
  layout->addStretch(1);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  layout->addWidget(buttons);
  mac::styleDialogButtons(buttons, buttons->button(QDialogButtonBox::Ok));
  mac::styleDialog(this);
  connect(buttons, &QDialogButtonBox::accepted, this, &NozzlePlatesDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
}

NozzlePlatesDialog::~NozzlePlatesDialog() = default;

void NozzlePlatesDialog::chosen(int row) {
  const QString plate = m_rows[static_cast<std::size_t>(row)].target->currentData().toString();
  if (plate.isEmpty()) {
    return;
  }
  for (std::size_t i = 0; i < m_rows.size(); ++i) {
    if (static_cast<int>(i) != row && m_rows[i].target->currentData().toString() == plate) {
      m_rows[i].target->setCurrentIndex(0);
    }
  }
}

void NozzlePlatesDialog::accept() {
  QJsonArray commands;
  QStringList said;
  for (const Row& row : m_rows) {
    const QString plate = row.target->currentData().toString();
    if (plate.isEmpty()) {
      continue;
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("edit_print_plate")},
                        {QStringLiteral("nozzles"), row.nozzles}};
    if (plate != QLatin1String(kBuild)) {
      command.insert(QStringLiteral("plate"), plate);
    }
    commands.append(command);
    said << QStringLiteral("Nozzle plates: %1 on %2").arg(row.name, row.target->currentText());
  }
  if (!commands.isEmpty() && !m_host.runModelCommands(commands, tr("Set Nozzle Assignments"))) {
    if (!m_host.lastCancelled()) {
      m_message->setText(mitcad::modelMessage(m_host.lastError()));
      m_message->show();
    }
    return;
  }
  for (const QString& line : std::as_const(said)) {
    qInfo().noquote() << line;
  }
  QDialog::accept();
}

void NozzlePlatesDialog::askAfterImport(PrintItemsHost& host, const QJsonObject& answer, QWidget* parent) {
  const QJsonArray choose =
      answer.value(QStringLiteral("nozzle_assignments")).toObject().value(QStringLiteral("choose")).toArray();
  if (choose.isEmpty() || !host.hasDesign()) {
    return;
  }
  QJsonArray plates;
  try {
    plates = host.model()
                 .queryObject({{QStringLiteral("query"), QStringLiteral("print_plates")}})
                 .value(QStringLiteral("plates"))
                 .toArray();
  } catch (const std::exception& e) {
    qWarning().noquote() << QStringLiteral("Nozzle plates: %1").arg(logname::text(QString::fromUtf8(e.what())));
    return;
  }
  NozzlePlatesDialog dialog(host, choose, plates, parent);
  qInfo().noquote() << QStringLiteral("Nozzle plates opened: %1 rows").arg(choose.size());
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    qInfo().noquote() << QStringLiteral("Nozzle plates cancelled");
    return;
  }
  host.commandInputsChanged();
}

} // namespace mitcad
