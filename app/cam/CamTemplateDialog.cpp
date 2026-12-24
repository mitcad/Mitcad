// SPDX-License-Identifier: MIT
// Insert Template… (idea C1; CamTemplateDialog.hpp).
#include "CamTemplateDialog.hpp"

#include "../framework/Theme.hpp"

#include <exception>

#include <QComboBox>
#include <QDialogButtonBox>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QMessageBox>
#include <QPushButton>
#include <QSettings>
#include <QTableWidget>
#include <QVBoxLayout>
#include <QtDebug>

namespace mitcad {

namespace {

QString str(const QJsonObject& o, const char* key) { return o.value(QLatin1String(key)).toString(); }

enum ToolColumn { TemplateTool, Here, Notes, ToolColumns };
enum OpColumn { Operation, Tool, Picks, OpColumns };

// The last template inserted, offered first next time.
const char* const kLastKey = "cam/lastTemplate";

} // namespace

CamTemplateDialog::CamTemplateDialog(Host host, int setup, QWidget* parent)
    : QDialog(parent), m_host(std::move(host)), m_setup(setup) {
  setObjectName(QStringLiteral("camTemplateDialog"));
  setWindowTitle(m_setup > 0 ? tr("Insert Template") : tr("Insert Setup Template"));
  auto* layout = new QVBoxLayout(this);
  auto* row = new QHBoxLayout;
  row->addWidget(new QLabel(tr("Template"), this));
  m_choose = new QComboBox(this);
  m_choose->setObjectName(QStringLiteral("camTemplateChoose"));
  row->addWidget(m_choose, 1);
  m_delete = new QPushButton(tr("Delete…"), this);
  m_delete->setObjectName(QStringLiteral("camTemplateDelete"));
  m_delete->setToolTip(tr("Delete this template from your library"));
  row->addWidget(m_delete);
  layout->addLayout(row);
  m_about = new QLabel(this);
  m_about->setObjectName(QStringLiteral("camTemplateAbout"));
  m_about->setWordWrap(true);
  layout->addWidget(m_about);

  layout->addWidget(new QLabel(tr("Tools: the same tool on the machine is used; for any other, choose."), this));
  m_tools = new QTableWidget(0, ToolColumns, this);
  m_tools->setObjectName(QStringLiteral("camTemplateTools"));
  m_tools->setHorizontalHeaderLabels({tr("Template's Tool"), tr("On This Machine"), tr("Notes")});
  m_tools->verticalHeader()->hide();
  m_tools->setSelectionMode(QAbstractItemView::NoSelection);
  m_tools->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_tools->setWordWrap(true);
  m_tools->horizontalHeader()->setSectionResizeMode(Notes, QHeaderView::Stretch);
  layout->addWidget(m_tools, 1);

  layout->addWidget(new QLabel(tr("Operations"), this));
  m_operations = new QTableWidget(0, OpColumns, this);
  m_operations->setObjectName(QStringLiteral("camTemplateOperations"));
  m_operations->setHorizontalHeaderLabels({tr("Operation"), tr("Tool"), tr("Geometry")});
  m_operations->verticalHeader()->hide();
  m_operations->setSelectionMode(QAbstractItemView::NoSelection);
  m_operations->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_operations->horizontalHeader()->setSectionResizeMode(Picks, QHeaderView::Stretch);
  layout->addWidget(m_operations, 1);

  m_summary = new QLabel(this);
  m_summary->setObjectName(QStringLiteral("camTemplateSummary"));
  m_summary->setWordWrap(true);
  layout->addWidget(m_summary);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
  m_insert = buttons->button(QDialogButtonBox::Ok);
  m_insert->setText(tr("Insert"));
  m_insert->setObjectName(QStringLiteral("camTemplateInsert"));
  connect(buttons, &QDialogButtonBox::accepted, this, [this] {
    QSettings().setValue(QLatin1String(kLastKey), m_id);
    qInfo().noquote() << QStringLiteral("CAM Insert Template accepted: %1, %2 tool answers")
                             .arg(m_id)
                             .arg(answers().size());
    accept();
  });
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);

  connect(m_choose, &QComboBox::currentIndexChanged, this, [this] {
    if (!m_filling) {
      m_id = m_choose->currentData().toString();
      plan();
    }
  });
  connect(m_delete, &QPushButton::clicked, this, [this] { deleteTemplate(); });
  resize(940, 600);
  list();
}

void CamTemplateDialog::addSummary(const QString& text) {
  m_summary->setText(m_summary->text().isEmpty() ? text : m_summary->text() + QLatin1Char('\n') + text);
}

QString CamTemplateDialog::templateName() const { return m_choose->currentText(); }

void CamTemplateDialog::list() {
  m_filling = true;
  m_choose->clear();
  m_templates = QJsonArray();
  m_problems.clear();
  try {
    const QJsonObject all = m_host.query({{QStringLiteral("query"), QStringLiteral("cam_templates")}});
    const QString kind = m_setup > 0 ? QStringLiteral("operations") : QStringLiteral("setup");
    for (const QJsonValue& value : all.value(QStringLiteral("templates")).toArray()) {
      const QJsonObject t = value.toObject();
      if (str(t, "kind") == kind) {
        m_templates.append(t);
        m_choose->addItem(str(t, "name"), str(t, "id"));
      }
    }
    // Files of the library that could not be read: told, not hidden.
    QStringList problems;
    for (const QJsonValue& p : all.value(QStringLiteral("problems")).toArray()) {
      problems << p.toString();
    }
    if (!problems.isEmpty()) {
      m_problems = tr("Not read from your library: %1").arg(problems.join(QStringLiteral("; ")));
      qInfo().noquote() << QStringLiteral("CAM Insert Template: %1").arg(m_problems);
    }
  } catch (const std::exception& e) {
    m_problems = QString::fromUtf8(e.what());
  }
  m_summary->setText(m_problems);
  const int last = m_choose->findData(QSettings().value(QLatin1String(kLastKey)).toString());
  m_choose->setCurrentIndex(last >= 0 ? last : 0);
  m_filling = false;
  m_id = m_choose->currentData().toString();
  m_delete->setEnabled(!m_id.isEmpty());
  if (m_id.isEmpty()) {
    m_about->setText(m_setup > 0 ? tr("Your library has no operation templates yet. Right-click operations, or a "
                                      "setup, and choose Save as Template… to make one.")
                                 : tr("Your library has no setup templates yet. Right-click a setup and choose "
                                      "Save Setup as Template… to make one."));
    m_tools->setRowCount(0);
    m_operations->setRowCount(0);
    m_insert->setEnabled(false);
    return;
  }
  plan();
}

void CamTemplateDialog::plan() {
  m_plan = QJsonObject();
  m_summary->setText(m_problems);
  for (const QJsonValue& value : std::as_const(m_templates)) {
    if (str(value.toObject(), "id") == m_id) {
      const QJsonObject t = value.toObject();
      QString about = str(t, "description");
      if (!str(t, "made_on").isEmpty()) {
        about += (about.isEmpty() ? QString() : QStringLiteral("\n")) + tr("Made on %1.").arg(str(t, "made_on"));
      }
      m_about->setText(about);
    }
  }
  QJsonObject ask{{QStringLiteral("query"), QStringLiteral("cam_template_plan")}, {QStringLiteral("template"), m_id}};
  if (m_setup > 0) {
    ask.insert(QStringLiteral("setup"), m_setup);
  }
  try {
    m_plan = m_host.query(ask);
  } catch (const std::exception& e) {
    addSummary(QString::fromUtf8(e.what()));
    m_tools->setRowCount(0);
    m_operations->setRowCount(0);
    m_insert->setEnabled(false);
    return;
  }
  m_insert->setEnabled(true);
  fillTools();
  fillOperations();
  if (m_plan.value(QStringLiteral("machine_added")).toBool()) {
    addSummary(tr("This design has not got the template's machine: it is added with its tools."));
  }
  QStringList tools;
  for (const QJsonValue& value : m_plan.value(QStringLiteral("tools")).toArray()) {
    const QJsonObject row = value.toObject();
    tools << (row.contains(QStringLiteral("same"))
                  ? QStringLiteral("T%1 same T%2").arg(row.value(QStringLiteral("tool")).toInt())
                        .arg(row.value(QStringLiteral("same")).toInt())
                  : QStringLiteral("T%1 make T%2").arg(row.value(QStringLiteral("tool")).toInt())
                        .arg(row.value(QStringLiteral("make_number")).toInt()));
  }
  QStringList operations;
  for (const QJsonValue& value : m_plan.value(QStringLiteral("operations")).toArray()) {
    operations << QStringLiteral("%1 (%2)").arg(str(value.toObject(), "name"), str(value.toObject(), "picks"));
  }
  qInfo().noquote() << QStringLiteral("CAM Insert Template plan: %1; tools: %2; operations: %3")
                           .arg(templateName(), tools.join(QStringLiteral(", ")),
                                operations.join(QStringLiteral(", ")));
}

void CamTemplateDialog::fillTools() {
  const QJsonArray rows = m_plan.value(QStringLiteral("tools")).toArray();
  m_tools->setRowCount(static_cast<int>(rows.size()));
  for (int r = 0; r < rows.size(); ++r) {
    const QJsonObject row = rows.at(r).toObject();
    auto* item = new QTableWidgetItem(str(row, "words"));
    item->setData(Qt::UserRole, row.value(QStringLiteral("tool")).toInt());
    m_tools->setItem(r, TemplateTool, item);
    if (row.contains(QStringLiteral("same"))) {
      m_tools->setCellWidget(r, Here, nullptr);
      m_tools->setItem(r, Here, new QTableWidgetItem(tr("T%1, the same tool").arg(row.value(QStringLiteral("same")).toInt())));
      m_tools->setItem(r, Notes, new QTableWidgetItem(QString()));
      continue;
    }
    auto* choice = new QComboBox(m_tools);
    choice->setObjectName(QStringLiteral("camTemplateToolChoice%1").arg(r));
    choice->addItem(tr("Make the exact same tool as T%1").arg(row.value(QStringLiteral("make_number")).toInt()),
                    QStringLiteral("make"));
    const QJsonArray closest = row.value(QStringLiteral("closest")).toArray();
    for (const QJsonValue& c : closest) {
      const QJsonObject tool = c.toObject();
      choice->addItem(tr("Use %1").arg(str(tool, "words")), tool.value(QStringLiteral("number")).toInt());
    }
    choice->addItem(tr("Leave its operations out"), QStringLiteral("leave"));
    m_tools->setCellWidget(r, Here, choice);
    const auto notes = [this, r, closest, choice] {
      const QVariant data = choice->currentData();
      QString text;
      bool warn = false;
      if (data.toString() == QStringLiteral("make")) {
        text = tr("Added to the machine with the template's holder, stick-out and flutes' length.");
      } else if (data.toString() == QStringLiteral("leave")) {
        text = tr("The operations that cut with it, or rest after it, are not inserted.");
      } else {
        for (const QJsonValue& c : closest) {
          const QJsonObject tool = c.toObject();
          if (tool.value(QStringLiteral("number")).toInt() != data.toInt()) {
            continue;
          }
          QStringList warnings;
          for (const QJsonValue& w : tool.value(QStringLiteral("warnings")).toArray()) {
            warnings << w.toString();
          }
          if (warnings.isEmpty()) {
            text = tr("Only its name or speeds differ.");
          } else {
            text = warnings.join(QLatin1Char(' '));
            warn = true;
          }
        }
      }
      auto* item = new QTableWidgetItem(text);
      item->setToolTip(text);
      if (warn) {
        item->setForeground(QBrush(themeColor(ColorRole::WarningText)));
      }
      m_tools->setItem(r, Notes, item);
      m_tools->resizeRowToContents(r);
    };
    connect(choice, &QComboBox::currentIndexChanged, this, [notes, choice, r] {
      notes();
      qInfo().noquote() << QStringLiteral("CAM Insert Template tool row %1: %2").arg(r).arg(choice->currentText());
    });
    notes();
  }
  m_tools->resizeColumnToContents(TemplateTool);
  m_tools->resizeColumnToContents(Here);
}

void CamTemplateDialog::fillOperations() {
  const QJsonArray rows = m_plan.value(QStringLiteral("operations")).toArray();
  m_operations->setRowCount(static_cast<int>(rows.size()));
  int needs = 0;
  for (int r = 0; r < rows.size(); ++r) {
    const QJsonObject row = rows.at(r).toObject();
    m_operations->setItem(r, Operation, new QTableWidgetItem(str(row, "name")));
    m_operations->setItem(r, Tool, new QTableWidgetItem(QStringLiteral("T%1").arg(row.value(QStringLiteral("tool")).toInt())));
    const QString picks = str(row, "picks");
    QString text;
    if (row.contains(QStringLiteral("holes_error"))) {
      text = str(row, "holes_error");
    } else if (picks == QStringLiteral("needs_picks")) {
      text = tr("Pick its geometry after the insert");
      ++needs;
    } else if (picks == QStringLiteral("holes")) {
      text = row.contains(QStringLiteral("holes_found"))
                 ? tr("Its Hole Selection, from %n hole(s) found like the template's", nullptr,
                      row.value(QStringLiteral("holes_found")).toInt())
                 : tr("Its Hole Selection finds the holes");
    } else if (picks == QStringLiteral("stock")) {
      text = tr("The stock");
    } else {
      text = tr("Nothing to pick");
    }
    m_operations->setItem(r, Picks, new QTableWidgetItem(text));
  }
  m_operations->resizeColumnToContents(Operation);
  if (needs > 0) {
    addSummary(tr("%n operation(s) need their geometry picked after the insert: Generate says which.",
                          nullptr, needs));
  }
}

QJsonArray CamTemplateDialog::answers() const {
  QJsonArray out;
  for (int r = 0; r < m_tools->rowCount(); ++r) {
    auto* choice = qobject_cast<QComboBox*>(m_tools->cellWidget(r, Here));
    if (choice == nullptr) {
      continue;
    }
    const int tool = m_tools->item(r, TemplateTool)->data(Qt::UserRole).toInt();
    const QVariant data = choice->currentData();
    QJsonValue answer;
    if (data.typeId() == QMetaType::QString) {
      answer = data.toString();
    } else {
      answer = QJsonObject{{QStringLiteral("use"), data.toInt()}};
    }
    out.append(QJsonObject{{QStringLiteral("tool"), tool}, {QStringLiteral("choice"), answer}});
  }
  return out;
}

void CamTemplateDialog::deleteTemplate() {
  if (m_id.isEmpty()) {
    return;
  }
  if (QMessageBox::question(this, tr("Delete Template"),
                            tr("Delete the template %1 from your library? Jobs made with it keep their operations.")
                                .arg(templateName()),
                            QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
    return;
  }
  if (m_host.command({{QStringLiteral("cmd"), QStringLiteral("cam_template_delete")}, {QStringLiteral("template"), m_id}})) {
    qInfo().noquote() << QStringLiteral("CAM template deleted: %1").arg(m_id);
    list();
  }
}

} // namespace mitcad
