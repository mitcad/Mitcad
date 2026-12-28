// SPDX-License-Identifier: MIT
// Insert Template… (idea C1; CamTemplateDialog.hpp).
#include "CamTemplateDialog.hpp"

#include "../framework/Command.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../print/ComboHeading.hpp"
#include "../print/LibraryPlaces.hpp"
#include "../mcp/LogNames.hpp"
#include "CamMessages.hpp"

#include <exception>

#include <QAbstractItemView>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QEvent>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QMessageBox>
#include <QPlainTextEdit>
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

// A choice's text for the log, with the tool in mm as the model writes it,
// where the text shown has it in the design's unit (mitcad#6648).
constexpr int kLoggedRole = Qt::UserRole + 1;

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
  // The rows are as high as their wrapped notes at every width of the column,
  // as the operations' below (mitcad#6655). A long note in a narrow column can
  // be higher than the table: scrolled by the pixel, so all of it is reached.
  m_tools->setVerticalScrollMode(QAbstractItemView::ScrollPerPixel);
  // The two tools' columns are fitted again at every width of the table, until
  // one of them is dragged (mitcad#6657).
  m_tools->viewport()->installEventFilter(this);
  connect(m_tools->horizontalHeader(), &QHeaderView::sectionResized, this, [this](int column, int, int) {
    if (column != Notes && !m_fittingToolColumns) {
      m_toolColumnsByHand = true;
    }
  });
  connect(m_tools->horizontalHeader(), &QHeaderView::sectionResized, m_tools, &QTableWidget::resizeRowsToContents,
          Qt::QueuedConnection);
  layout->addWidget(m_tools, 1);

  layout->addWidget(new QLabel(tr("Operations"), this));
  m_operations = new QTableWidget(0, OpColumns, this);
  m_operations->setObjectName(QStringLiteral("camTemplateOperations"));
  m_operations->setHorizontalHeaderLabels({tr("Operation"), tr("Tool"), tr("Geometry")});
  m_operations->verticalHeader()->hide();
  m_operations->setSelectionMode(QAbstractItemView::NoSelection);
  m_operations->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_operations->setWordWrap(true);
  m_operations->horizontalHeader()->setSectionResizeMode(Picks, QHeaderView::Stretch);
  // Why a Hole Selection cannot be used is a long sentence: the rows are as
  // high as their wrapped text at every width of the column (mitcad#6652).
  // Queued: a stretched column tells its new width before it has it.
  connect(m_operations->horizontalHeader(), &QHeaderView::sectionResized, m_operations,
          &QTableWidget::resizeRowsToContents, Qt::QueuedConnection);
  layout->addWidget(m_operations, 1);

  m_codeLabel = new QLabel(tr("G-code this template brings, written into the program as it is. Read it before you insert."), this);
  m_codeLabel->setWordWrap(true);
  layout->addWidget(m_codeLabel);
  m_code = new QPlainTextEdit(this);
  m_code->setObjectName(QStringLiteral("camTemplateCode"));
  m_code->setReadOnly(true);
  m_code->setLineWrapMode(QPlainTextEdit::NoWrap);
  m_codeLabel->setBuddy(m_code);
  m_code->setAccessibleName(m_codeLabel->text());
  layout->addWidget(m_code, 1);
  m_codeLabel->hide();
  m_code->hide();

  m_summary = new QLabel(this);
  m_summary->setObjectName(QStringLiteral("camTemplateSummary"));
  m_summary->setWordWrap(true);
  layout->addWidget(m_summary);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
  m_insert = buttons->button(QDialogButtonBox::Ok);
  m_insert->setText(tr("Insert"));
  m_insert->setObjectName(QStringLiteral("camTemplateInsert"));
  connect(buttons, &QDialogButtonBox::accepted, this, [this] {
    QSettings().setValue(QLatin1String(kLastKey), m_choose->currentData().toString());
    qInfo().noquote() << QStringLiteral("CAM Insert Template accepted: %1, %2 tool answers")
                             .arg(m_id)
                             .arg(answers().size());
    accept();
  });
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);

  connect(m_choose, &QComboBox::currentIndexChanged, this, [this] {
    if (!m_filling) {
      choose();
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

QJsonObject CamTemplateDialog::inProject(QJsonObject asked) const {
  if (!m_host.projectFolder.isEmpty()) {
    asked.insert(QStringLiteral("project"), m_host.projectFolder);
  }
  return asked;
}

void CamTemplateDialog::choose() {
  // "<library>/<id>"; the same id may be in both libraries.
  const QString key = m_choose->currentData().toString();
  const auto slash = key.indexOf(QLatin1Char('/'));
  m_library = slash > 0 ? key.left(slash) : QString();
  m_id = key.mid(slash + 1);
}

QString CamTemplateDialog::templateName() const { return m_choose->currentText(); }

void CamTemplateDialog::list() {
  m_filling = true;
  m_choose->clear();
  m_templates = QJsonArray();
  m_problems.clear();
  try {
    const QJsonObject all = m_host.query(inProject({{QStringLiteral("query"), QStringLiteral("cam_templates")}}));
    const QString kind = m_setup > 0 ? QStringLiteral("operations") : QStringLiteral("setup");
    // By place as the CNC Libraries window lists them, the project's first.
    for (const QString& place : writablePlaces(false, true)) {
      bool headed = m_host.projectFolder.isEmpty(); // My library alone needs no heading
      for (const QJsonValue& value : all.value(QStringLiteral("templates")).toArray()) {
        const QJsonObject t = value.toObject();
        const QString library = str(t, "library").isEmpty() ? QStringLiteral("user") : str(t, "library");
        if (str(t, "kind") != kind || library != place) {
          continue;
        }
        if (!headed) {
          addComboHeading(m_choose, placeName(place));
          headed = true;
        }
        m_templates.append(t);
        m_choose->addItem(str(t, "name"), library + QLatin1Char('/') + str(t, "id"));
      }
    }
    // Files of the library that could not be read: told, not hidden.
    QStringList problems;
    for (const QJsonValue& p : all.value(QStringLiteral("problems")).toArray()) {
      problems << p.toString();
    }
    if (!problems.isEmpty()) {
      m_problems = tr("Not read from your library: %1").arg(problems.join(QStringLiteral("; ")));
      qInfo().noquote() << QStringLiteral("CAM Insert Template: %1").arg(logname::text(m_problems));
    }
  } catch (const std::exception& e) {
    m_problems = QString::fromUtf8(e.what());
  }
  m_summary->setText(m_problems);
  // The last one inserted, else the first; an id alone is what a MitCad
  // before the project's templates kept.
  const QString kept = QSettings().value(QLatin1String(kLastKey)).toString();
  int last = m_choose->findData(kept);
  if (last < 0 && !kept.isEmpty()) {
    last = m_choose->findData(QStringLiteral("user/") + kept);
  }
  // A heading is no template.
  for (int i = 0; last < 0 && i < m_choose->count(); ++i) {
    if (!m_choose->itemData(i).toString().startsWith(choiceHeadingPrefix())) {
      last = i;
    }
  }
  m_choose->setCurrentIndex(last);
  m_filling = false;
  choose();
  m_delete->setEnabled(!m_id.isEmpty());
  if (m_id.isEmpty()) {
    m_about->setText(m_setup > 0 ? tr("Your library has no operation templates yet. Right-click operations, or a "
                                      "setup, and choose Save as Template… to make one.")
                                 : tr("Your library has no setup templates yet. Right-click a setup and choose "
                                      "Save Setup as Template… to make one."));
    m_tools->setRowCount(0);
    m_operations->setRowCount(0);
    m_plan = QJsonObject();
    fillCode();
    m_insert->setEnabled(false);
    return;
  }
  plan();
}

void CamTemplateDialog::plan() {
  m_plan = QJsonObject();
  m_summary->setText(m_problems);
  for (const QJsonValue& value : std::as_const(m_templates)) {
    if (str(value.toObject(), "id") == m_id &&
        (str(value.toObject(), "library").isEmpty() || str(value.toObject(), "library") == m_library)) {
      const QJsonObject t = value.toObject();
      QString about = str(t, "description");
      if (!str(t, "made_on").isEmpty()) {
        about += (about.isEmpty() ? QString() : QStringLiteral("\n")) + tr("Made on %1.").arg(str(t, "made_on"));
      }
      m_about->setText(about);
    }
  }
  QJsonObject ask = inProject({{QStringLiteral("query"), QStringLiteral("cam_template_plan")},
                               {QStringLiteral("template"), m_id},
                               {QStringLiteral("library"), m_library}});
  if (m_setup > 0) {
    ask.insert(QStringLiteral("setup"), m_setup);
  }
  try {
    m_plan = m_host.query(ask);
  } catch (const std::exception& e) {
    addSummary(QString::fromUtf8(e.what()));
    fillCode();
    m_tools->setRowCount(0);
    m_operations->setRowCount(0);
    m_insert->setEnabled(false);
    return;
  }
  m_insert->setEnabled(true);
  fillTools();
  fillOperations();
  fillCode();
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
    const QJsonObject row = value.toObject();
    QString picks = str(row, "picks");
    if (row.contains(QStringLiteral("holes_error"))) {
      picks += QStringLiteral(": ") + agentText(str(row, "holes_error"));
    }
    operations << QStringLiteral("%1 (%2)").arg(str(row, "name"), picks);
  }
  qInfo().noquote() << QStringLiteral("CAM Insert Template plan: %1; tools: %2; operations: %3")
                           .arg(templateName(), tools.join(QStringLiteral(", ")),
                                operations.join(QStringLiteral(", ")));
}

bool CamTemplateDialog::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::Resize && watched == m_tools->viewport() && !m_toolColumnsByHand) {
    fitToolColumns();
  }
  return QDialog::eventFilter(watched, event);
}

void CamTemplateDialog::fitToolColumns() {
  const QAbstractItemView* view = m_tools; // its sizeHintForColumn is public, the table's is not
  const QHeaderView* header = m_tools->horizontalHeader();
  const auto content = [view, header](int column) {
    return qMax(view->sizeHintForColumn(column), header->sectionSizeHint(column));
  };
  // At least two fifths of the table are the notes'. The template's tool
  // wraps, the choice does not: of what is left the choice gets the more.
  const int left = m_tools->viewport()->width() * 3 / 5;
  const int here = content(Here);
  const int templates = qMin(content(TemplateTool), qMax(left * 2 / 5, left - here));
  m_fittingToolColumns = true;
  m_tools->setColumnWidth(TemplateTool, templates);
  m_tools->setColumnWidth(Here, qMin(here, left - templates));
  m_fittingToolColumns = false;
}

void CamTemplateDialog::fillTools() {
  const QJsonArray rows = m_plan.value(QStringLiteral("tools")).toArray();
  m_tools->setRowCount(static_cast<int>(rows.size()));
  for (int r = 0; r < rows.size(); ++r) {
    const QJsonObject row = rows.at(r).toObject();
    auto* item = new QTableWidgetItem(cam::camMessage(str(row, "words"), m_host.lengthUnit));
    item->setData(Qt::UserRole, row.value(QStringLiteral("tool")).toInt());
    item->setToolTip(item->text());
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
      choice->addItem(tr("Use %1").arg(cam::camMessage(str(tool, "words"), m_host.lengthUnit)),
                      tool.value(QStringLiteral("number")).toInt());
      choice->setItemData(choice->count() - 1, tr("Use %1").arg(str(tool, "words")), kLoggedRole);
    }
    choice->addItem(tr("Leave its operations out"), QStringLiteral("leave"));
    // The column can be narrower than a tool's words (mitcad#6657): the list
    // opens as wide as they are, and each has them as its tooltip.
    for (int i = 0; i < choice->count(); ++i) {
      choice->setItemData(i, choice->itemText(i), Qt::ToolTipRole);
    }
    choice->view()->setMinimumWidth(choice->sizeHint().width());
    m_tools->setCellWidget(r, Here, choice);
    const auto notes = [this, r, closest, choice] {
      const QVariant chosen = choice->currentData();
      choice->setToolTip(choice->currentText());
      QString text;
      bool warn = false;
      if (chosen.toString() == QStringLiteral("make")) {
        text = tr("Added to the machine with the template's holder, stick-out and flutes' length.");
      } else if (chosen.toString() == QStringLiteral("leave")) {
        text = tr("The operations that cut with it, or rest after it, are not inserted.");
      } else {
        for (const QJsonValue& c : closest) {
          const QJsonObject tool = c.toObject();
          if (tool.value(QStringLiteral("number")).toInt() != chosen.toInt()) {
            continue;
          }
          QStringList warnings;
          for (const QJsonValue& w : tool.value(QStringLiteral("warnings")).toArray()) {
            warnings << cam::camMessage(w.toString(), m_host.lengthUnit);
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
      const QString logged = choice->currentData(kLoggedRole).toString();
      qInfo().noquote() << QStringLiteral("CAM Insert Template tool row %1: %2")
                               .arg(r)
                               .arg(logged.isEmpty() ? choice->currentText() : logged);
    });
    notes();
  }
  m_toolColumnsByHand = false;
  fitToolColumns();
  // Also when no column's width changed, as for another template.
  m_tools->resizeRowsToContents();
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
      // Without the place it carries for agents, its depth in the design's
      // unit (mitcad#6650); the plan's log line has the agents' text.
      text = cam::camMessage(userText(str(row, "holes_error")), m_host.lengthUnit);
    } else if (picks == QStringLiteral("needs_picks")) {
      text = tr("Pick its geometry after the insert");
      ++needs;
    } else if (picks == QStringLiteral("needs_operation")) {
      text = tr("Choose the operation it follows after the insert");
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
    if (row.value(QStringLiteral("already_drilled")).toBool()) {
      text += QLatin1Char('\n') + tr("Already Drilled is ticked: its holes are not checked");
    }
    auto* geometry = new QTableWidgetItem(text);
    geometry->setToolTip(text);
    m_operations->setItem(r, Picks, geometry);
  }
  m_operations->resizeColumnToContents(Operation);
  // Also when no column's width changed, as for another template.
  m_operations->resizeRowsToContents();
  if (needs > 0) {
    addSummary(tr("%n operation(s) need their geometry picked after the insert: Generate says which.",
                          nullptr, needs));
  }
}

void CamTemplateDialog::fillCode() {
  QStringList blocks;
  const auto add = [&blocks](const QString& title, const QJsonValue& lines) {
    QStringList text{title};
    for (const QJsonValue& line : lines.toArray()) {
      text << QStringLiteral("  ") + line.toString();
    }
    if (text.size() > 1) {
      blocks << text.join(QLatin1Char('\n'));
    }
  };
  for (const QJsonValue& value : m_plan.value(QStringLiteral("manual_code")).toArray()) {
    const QJsonObject block = value.toObject();
    const QString name = str(block, "name");
    const QString after = str(block, "after");
    add(after.isEmpty() ? tr("%1, at the start").arg(name) : tr("%1, after %2").arg(name, after),
        block.value(QStringLiteral("lines")));
  }
  const QJsonObject change = m_plan.value(QStringLiteral("tool_change")).toObject();
  add(tr("The machine's tool change, putting a tool away"), change.value(QStringLiteral("unload")));
  add(tr("The machine's tool change, taking a tool"), change.value(QStringLiteral("load")));
  m_code->setPlainText(blocks.join(QStringLiteral("\n\n")));
  m_codeLabel->setVisible(!blocks.isEmpty());
  m_code->setVisible(!blocks.isEmpty());
  if (!blocks.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM Insert Template G-code: %1")
                             .arg(m_code->toPlainText().replace(QLatin1Char('\n'), QLatin1String(" | ")));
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
    const QVariant chosen = choice->currentData();
    QJsonValue answer;
    if (chosen.typeId() == QMetaType::QString) {
      answer = chosen.toString();
    } else {
      answer = QJsonObject{{QStringLiteral("use"), chosen.toInt()}};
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
                            tr("Delete the template %1 from %2? Jobs made with it keep their operations.")
                                .arg(templateName(), placeName(m_library)),
                            QMessageBox::Yes | QMessageBox::Cancel, QMessageBox::Cancel) != QMessageBox::Yes) {
    return;
  }
  if (m_host.command(inProject({{QStringLiteral("cmd"), QStringLiteral("cam_template_delete")},
                                {QStringLiteral("template"), m_id},
                                {QStringLiteral("library"), m_library}}))) {
    qInfo().noquote() << QStringLiteral("CAM template deleted: %1").arg(m_id);
    list();
  }
}

} // namespace mitcad
