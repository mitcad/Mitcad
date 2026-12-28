// SPDX-License-Identifier: MIT
// Make Hole Operations… (hole recognition HR2; CamHolePlanDialog.hpp).
#include "CamHolePlanDialog.hpp"
#include "CamStockMaterials.hpp"

#include "../framework/InputTurn.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/NoticeLevel.hpp"
#include "../framework/PanelDefaults.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "CamMessages.hpp"
#include "CamUnitTexts.hpp"

#include <exception>

#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QLabel>
#include <QLineEdit>
#include <QMetaObject>
#include <QPushButton>
#include <QSettings>
#include <QTableWidget>
#include <QVBoxLayout>
#include <QtDebug>

namespace mitcad {

namespace {

QString str(const QJsonObject& o, const char* key) { return o.value(QLatin1String(key)).toString(); }

enum Column { Tick, Holes, Size, Depth, Drill, Note, Columns };

} // namespace

CamHolePlanDialog::CamHolePlanDialog(Host host, int setup, std::optional<double> min, std::optional<double> max,
                                     const QJsonArray& machineTools, QWidget* parent)
    : QDialog(parent), m_host(std::move(host)), m_setup(setup), m_min(min), m_max(max), m_tools(machineTools) {
  setObjectName(QStringLiteral("camHolePlanDialog"));
  setWindowTitle(tr("Make Hole Operations"));
  auto* layout = new QVBoxLayout(this);
  auto* intro = new QLabel(tr("The setup's holes in groups. Tick the ones to drill: one Spot starts every drill, "
                              "then one Drill a group, each kept to its group as the model changes. Where no drill "
                              "fits, choose an end mill: the group is milled with a Helical Bore. Tools not in "
                              "the machine are put in it."),
                           this);
  intro->setWordWrap(true);
  layout->addWidget(intro);
  m_table = new QTableWidget(0, Columns, this);
  m_table->setObjectName(QStringLiteral("camHolePlanTable"));
  m_table->setHorizontalHeaderLabels({QString(), tr("Holes"), tr("Size"), tr("Depth"), tr("Drill"), tr("Note")});
  m_table->verticalHeader()->hide();
  m_table->setSelectionMode(QAbstractItemView::NoSelection);
  // A tick asks again with the group left out or taken.
  connect(m_table, &QTableWidget::itemChanged, this, [this](QTableWidgetItem* item) {
    if (m_filling || item->column() != Tick) {
      return;
    }
    const int group = item->data(Qt::UserRole).toInt();
    if (item->checkState() == Qt::Checked) {
      m_skipped.remove(group);
    } else {
      m_skipped.insert(group);
    }
    qInfo().noquote() << QStringLiteral("CAM Make Hole Operations group %1 %2")
                             .arg(group)
                             .arg(item->checkState() == Qt::Checked ? QStringLiteral("ticked")
                                                                    : QStringLiteral("unticked"));
    afterEventWhenReadable(this, [this] { ask(); });
  });
  m_table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_table->horizontalHeader()->setSectionResizeMode(Note, QHeaderView::Stretch);
  layout->addWidget(m_table, 1);

  auto* spotRow = new QHBoxLayout;
  QSettings settings;
  m_spot = new QCheckBox(tr("Spot Drill First"), this);
  m_spot->setObjectName(QStringLiteral("camHolePlanSpot"));
  m_spot->setChecked(settings.value(QStringLiteral("cam/holePlanSpot"), true).toBool());
  m_spot->setToolTip(tr("One Spot for all the holes, to start the drills, not to chamfer the holes"));
  spotRow->addWidget(m_spot);
  spotRow->addWidget(new QLabel(tr("Spot Diameter"), this));
  m_spotDiameter = new QLineEdit(this);
  m_spotDiameter->setObjectName(QStringLiteral("camHolePlanSpotDiameter"));
  m_spotDiameter->setPlaceholderText(tr("Auto (smallest drill)"));
  m_spotDiameter->setToolTip(tr("How wide the spot is at the top; empty: the smallest drill's diameter"));
  spotRow->addWidget(m_spotDiameter);
  spotRow->addWidget(new QLabel(tr("Spot Tool"), this));
  m_spotTools = new QComboBox(this);
  m_spotTools->setObjectName(QStringLiteral("camHolePlanSpotTool"));
  spotRow->addWidget(m_spotTools, 1);
  layout->addLayout(spotRow);
  // Tapping after the drills (H7a): on unless turned off last time.
  m_tap = new QCheckBox(tr("Tap Threaded Holes"), this);
  m_tap->setObjectName(QStringLiteral("camHolePlanTap"));
  m_tap->setChecked(settings.value(QStringLiteral("cam/holePlanTap"), true).toBool());
  m_tap->setToolTip(tr("One Tap for each tapped group, after the drills"));
  auto* tapRow = new QHBoxLayout;
  tapRow->addWidget(m_tap);
  tapRow->addWidget(new QLabel(tr("Tap Clear of Blind Bottom"), this));
  m_tapClearance = new QLineEdit(this);
  m_tapClearance->setObjectName(QStringLiteral("camHolePlanTapClearance"));
  m_tapClearance->setPlaceholderText(tr("3 pitches"));
  m_tapClearance->setToolTip(
      tr("How far taps keep above a blind hole's bottom (mm); empty: at least three pitches"));
  m_tapClearance->setText(settings.value(QStringLiteral("cam/holePlanTapClearance")).toString());
  tapRow->addWidget(m_tapClearance);
  tapRow->addStretch(1);
  layout->addLayout(tapRow);

  m_summary = new QLabel(this);
  m_summary->setObjectName(QStringLiteral("camHolePlanSummary"));
  m_summary->setWordWrap(true);
  layout->addWidget(m_summary);

  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
  m_ok = buttons->button(QDialogButtonBox::Ok);
  m_ok->setText(tr("Make Operations"));
  m_ok->setObjectName(QStringLiteral("camHolePlanOk"));
  connect(buttons, &QDialogButtonBox::accepted, this, [this] {
    // A diameter just typed, when the button did not take the focus from
    // its field.
    if (m_spotDiameter->text() != m_spotAsked) {
      ask();
    }
    if (!m_problem.isEmpty()) {
      return;
    }
    QSettings().setValue(QStringLiteral("cam/holePlanSpot"), m_spot->isChecked());
    QSettings().setValue(QStringLiteral("cam/holePlanTap"), m_tap->isChecked());
    QSettings().setValue(QStringLiteral("cam/holePlanTapClearance"), m_tapClearance->text().trimmed());
    qInfo().noquote() << QStringLiteral("CAM Make Hole Operations accepted: %1 operations, %2 tools")
                             .arg(m_plan.value(QStringLiteral("operations")).toArray().size())
                             .arg(m_plan.value(QStringLiteral("tools")).toArray().size());
    accept();
  });
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  layout->addWidget(buttons);

  connect(m_spot, &QCheckBox::toggled, this, [this] { ask(); });
  connect(m_tap, &QCheckBox::toggled, this, [this] { ask(); });
  connect(m_tapClearance, &QLineEdit::editingFinished, this, [this] { ask(); });
  connect(m_spotDiameter, &QLineEdit::editingFinished, this, [this] { ask(); });
  // A refused diameter typed over: the button, which takes the focus only
  // when enabled, asks with the new one.
  connect(m_spotDiameter, &QLineEdit::textEdited, this, [this] { m_ok->setEnabled(true); });
  connect(m_spotTools, &QComboBox::currentIndexChanged, this, [this] {
    if (!m_filling) {
      m_spotTool = m_spotTools->currentData().toInt();
      afterEventWhenReadable(this, [this] { ask(); });
    }
  });
  resize(900, 520);
  ask();
}

std::optional<double> CamHolePlanDialog::spotDiameter(QString* problem) const {
  const QString typed = m_spotDiameter->text().trimmed();
  if (typed.isEmpty() || !m_spot->isChecked()) {
    return std::nullopt;
  }
  try {
    const QJsonValue value = m_host
                                 .query({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                         {QStringLiteral("expression"), typed},
                                         {QStringLiteral("kind"), QStringLiteral("length")}})
                                 .value(QStringLiteral("value"));
    if (value.isDouble() && value.toDouble() > 0.0) {
      return value.toDouble();
    }
  } catch (const std::exception&) {
    // Not an expression, or an angle: refused below.
  }
  *problem = tr("The Spot Diameter is not a length above zero. Type one, or leave it empty for the smallest drill's "
                "diameter.");
  return std::nullopt;
}

QString CamHolePlanDialog::cellText(double millimetres) const {
  return cam::holeSizeText(millimetres, m_host.lengthUnit);
}

void CamHolePlanDialog::ask() {
  m_problem.clear();
  m_spotAsked = m_spotDiameter->text();
  QJsonObject asked{{QStringLiteral("query"), QStringLiteral("cam_hole_plan")},
                    {QStringLiteral("setup"), m_setup},
                    {QStringLiteral("spot"), m_spot->isChecked()},
                    {QStringLiteral("tap"), m_tap->isChecked()},
                    {QStringLiteral("tool_search"),
                     QJsonObject{{QStringLiteral("skip"),
                                  QJsonArray::fromStringList(
                                      QSettings().value(QStringLiteral("cam/holeToolSkip")).toStringList())}}}};
  // The made default Stock Material (Make Default on New Setup's), for
  // made tools when the setup has none.
  // A material of this design or a built-in one, by its id; a cutting
  // group's word from before goes as it is.
  const QString made = madeDefault(QStringLiteral("make.cam_setup"), QStringLiteral("stock_material"));
  if (made.startsWith(QStringLiteral("mitcad/")) || made.startsWith(QStringLiteral("design/"))) {
    asked.insert(QStringLiteral("material"),
                 QJsonObject{{QStringLiteral("material"), made.section(QLatin1Char('/'), 1)}});
  } else if (!made.isEmpty() && made != cam::stockFromBody() && !made.contains(QLatin1Char('/'))) {
    asked.insert(QStringLiteral("material"), made);
  }
  if (m_min) {
    asked.insert(QStringLiteral("min"), *m_min);
  }
  if (m_max) {
    asked.insert(QStringLiteral("max"), *m_max);
  }
  if (const std::optional<double> spot = spotDiameter(&m_problem)) {
    asked.insert(QStringLiteral("spot_diameter"), *spot);
    qInfo().noquote() << QStringLiteral("CAM Make Hole Operations spot diameter: %1 mm").arg(*spot, 0, 'g', 10);
  } else if (!m_problem.isEmpty()) {
    qInfo().noquote() << QStringLiteral("CAM Make Hole Operations spot diameter refused: %1")
                             .arg(logname::text(m_spotAsked));
  }
  QJsonArray skip;
  for (const int g : m_skipped) {
    skip.append(g);
  }
  asked.insert(QStringLiteral("skip_groups"), skip);
  QJsonArray chosen;
  for (auto it = m_chosen.cbegin(); it != m_chosen.cend(); ++it) {
    chosen.append(QJsonObject{{QStringLiteral("group"), it.key()}, {QStringLiteral("tool"), it.value()}});
  }
  asked.insert(QStringLiteral("tools"), chosen);
  {
    bool clearOk = false;
    const double clear = m_tapClearance->text().trimmed().toDouble(&clearOk);
    // Empty: the plan's own; 0 is a value.
    if (clearOk && clear >= 0.0) {
      asked.insert(QStringLiteral("tap_clearance"), clear);
    }
  }
  if (m_spotTool > 0) {
    asked.insert(QStringLiteral("spot_tool"), m_spotTool);
  }
  try {
    m_plan = m_host.query(asked);
  } catch (const std::exception& e) {
    m_plan = QJsonObject();
    m_problem = cam::camMessage(userText(QString::fromUtf8(e.what())), m_host.lengthUnit);
    qInfo().noquote() << QStringLiteral("CAM Make Hole Operations refused: %1")
                             .arg(logname::text(QString::fromUtf8(e.what())));
  }
  // The tools made for the holes, named in the design's unit: so shown here
  // and put in the machine.
  if (!millimetreUnit(m_host.lengthUnit)) {
    QJsonArray tools = m_plan.value(QStringLiteral("tools")).toArray();
    for (qsizetype i = 0; i < tools.size(); ++i) {
      QJsonObject add = tools.at(i).toObject();
      if (str(add, "from") != QStringLiteral("made")) {
        continue;
      }
      QJsonObject tool = add.value(QStringLiteral("tool")).toObject();
      tool.insert(QStringLiteral("name"), cam::madeToolName(str(tool, "name"), m_host.lengthUnit));
      add.insert(QStringLiteral("tool"), tool);
      tools.replace(i, add);
    }
    if (!tools.isEmpty()) {
      m_plan.insert(QStringLiteral("tools"), tools);
    }
  }
  fill();
}

QString CamHolePlanDialog::sizeWords(const QJsonObject& row) const {
  const QString thread = str(row, "thread");
  const double d = row.value(QStringLiteral("diameter")).toDouble();
  if (!thread.isEmpty()) {
    return tr("%1 (tap drill Ø%2)").arg(thread, cellText(row.value(QStringLiteral("drill_diameter")).toDouble()));
  }
  return tr("Ø%1").arg(cellText(d));
}

void CamHolePlanDialog::fill() {
  m_filling = true;
  // A sentence of the plan with its lengths in the design's unit.
  const auto said = [this](const QString& english) { return cam::camMessage(userText(english), m_host.lengthUnit); };
  const QJsonArray rows = m_plan.value(QStringLiteral("rows")).toArray();
  m_table->setRowCount(static_cast<int>(rows.size()));
  for (int r = 0; r < rows.size(); ++r) {
    const QJsonObject row = rows.at(r).toObject();
    const int group = row.value(QStringLiteral("group")).toInt();
    const bool refused = row.contains(QStringLiteral("reason"));
    auto* tick = new QTableWidgetItem;
    tick->setFlags(refused ? Qt::ItemIsUserCheckable : (Qt::ItemIsUserCheckable | Qt::ItemIsEnabled));
    tick->setCheckState(row.value(QStringLiteral("ticked")).toBool() ? Qt::Checked : Qt::Unchecked);
    tick->setData(Qt::UserRole, group);
    m_table->setItem(r, Tick, tick);
    m_table->setItem(r, Holes, new QTableWidgetItem(QString::number(row.value(QStringLiteral("count")).toInt())));
    m_table->setItem(r, Size, new QTableWidgetItem(sizeWords(row)));
    const QString end = str(row, "end");
    const QString endWords = end == QStringLiteral("through")       ? tr("through")
                             : end == QStringLiteral("drill_point") ? tr("drill point")
                                                                     : tr("flat");
    m_table->setItem(r, Depth,
                     new QTableWidgetItem(tr("%1 %2").arg(cellText(row.value(QStringLiteral("depth")).toDouble()),
                                                          endWords)));
    // The drill: the suggestion, or one of the machine's drills (or end
    // mills, for a Helical Bore).
    auto* tools = new QComboBox(m_table);
    tools->setObjectName(QStringLiteral("camHolePlanTool%1").arg(group));
    const QJsonObject tool = row.value(QStringLiteral("tool")).toObject();
    const QJsonObject pick = tool.value(QStringLiteral("pick")).toObject();
    // Bored with an end mill down a helix (mitcad#6014).
    const QJsonObject bore = row.value(QStringLiteral("bore")).toObject();
    const bool bored = str(row, "operation") == QStringLiteral("helical_bore");
    QString suggested;
    if (bored && !m_chosen.contains(group) && !bore.isEmpty()) {
      suggested = tr("Helical Bore, T%1 %2").arg(bore.value(QStringLiteral("number")).toInt()).arg(str(bore, "name"));
    } else if (row.contains(QStringLiteral("number")) && !m_chosen.contains(group)) {
      suggested = tr("T%1 %2").arg(row.value(QStringLiteral("number")).toInt()).arg(str(pick, "name"));
    } else if (!pick.isEmpty()) {
      suggested = tr("%1 (from %2)").arg(str(pick, "name"), str(pick, "place"));
    } else if (tool.contains(QStringLiteral("make"))) {
      suggested = tr("Ø%1 drill, made").arg(
          cellText(tool.value(QStringLiteral("make")).toObject().value(QStringLiteral("diameter")).toDouble()));
    }
    tools->addItem(tr("Suggested: %1").arg(suggested), 0);
    for (const QJsonValue& value : m_tools) {
      const QJsonObject t = value.toObject();
      if (str(t.value(QStringLiteral("shape")).toObject(), "kind") != QStringLiteral("drill")) {
        continue;
      }
      tools->addItem(tr("T%1 %2").arg(t.value(QStringLiteral("number")).toInt()).arg(str(t, "name")),
                     t.value(QStringLiteral("number")).toInt());
    }
    // The machine's end mills narrower than the holes: a Helical Bore,
    // offered where no drill fits (`bore`).
    if (!bore.isEmpty()) {
      const double diameter = row.value(QStringLiteral("diameter")).toDouble();
      for (const QJsonValue& value : m_tools) {
        const QJsonObject t = value.toObject();
        const QString kind = str(t.value(QStringLiteral("shape")).toObject(), "kind");
        if ((kind != QStringLiteral("flat") && kind != QStringLiteral("bull")) ||
            !(t.value(QStringLiteral("diameter")).toDouble() < diameter)) {
          continue;
        }
        tools->addItem(tr("Helical Bore, T%1 %2").arg(t.value(QStringLiteral("number")).toInt()).arg(str(t, "name")),
                       t.value(QStringLiteral("number")).toInt());
      }
    }
    if (m_chosen.contains(group)) {
      const int at = tools->findData(m_chosen.value(group));
      tools->setCurrentIndex(at >= 0 ? at : 0);
    }
    tools->setEnabled(!refused);
    connect(tools, &QComboBox::currentIndexChanged, this, [this, tools, group] {
      const int number = tools->currentData().toInt();
      if (number > 0) {
        m_chosen.insert(group, number);
      } else {
        m_chosen.remove(group);
      }
      qInfo().noquote() << QStringLiteral("CAM Make Hole Operations group %1 tool %2").arg(group).arg(number);
      // After this signal: the table's rows (this box too) are made again.
      afterEventWhenReadable(this, [this] { ask(); });
    });
    m_table->setCellWidget(r, Drill, tools);
    // The note: why not drilled, the thread or counterbore left for later,
    // what the drill rule says when it is not a plain fit.
    QStringList note;
    if (refused) {
      note << said(str(row, "reason"));
    }
    if (row.contains(QStringLiteral("note"))) {
      note << said(str(row, "note"));
    }
    if (!refused && !bored && (tool.contains(QStringLiteral("oversize")) || pick.isEmpty())) {
      note << said(str(tool, "message"));
    }
    // How it is tapped (H7a): the tap taken, or the one made.
    const QJsonObject tap = row.value(QStringLiteral("tap")).toObject();
    if (!refused && !tap.isEmpty()) {
      note << str(tap, "message");
    }
    auto* noteItem = new QTableWidgetItem(note.join(QLatin1Char(' ')));
    noteItem->setToolTip(said(str(tool, "message")));
    m_table->setItem(r, Note, noteItem);
  }
  m_table->resizeColumnsToContents();
  m_table->horizontalHeader()->setSectionResizeMode(Note, QHeaderView::Stretch);
  // The spot tool: the suggestion or the machine's spot drills and
  // chamfer mills.
  const QJsonObject spot = m_plan.value(QStringLiteral("spot")).toObject();
  m_spotTools->clear();
  const QJsonObject spotPick = spot.value(QStringLiteral("pick")).toObject();
  m_spotTools->addItem(tr("Suggested: %1")
                           .arg(spotPick.isEmpty() ? tr("a spot drill, made")
                                                   : tr("%1 (from %2)").arg(str(spotPick, "name"),
                                                                            str(spotPick, "place"))),
                       0);
  for (const QJsonValue& value : m_tools) {
    const QJsonObject t = value.toObject();
    const QString kind = str(t.value(QStringLiteral("shape")).toObject(), "kind");
    if (kind == QStringLiteral("spot_drill") || kind == QStringLiteral("chamfer")) {
      m_spotTools->addItem(tr("T%1 %2").arg(t.value(QStringLiteral("number")).toInt()).arg(str(t, "name")),
                           t.value(QStringLiteral("number")).toInt());
    }
  }
  const int at = m_spotTools->findData(m_spotTool);
  m_spotTools->setCurrentIndex(at >= 0 ? at : 0);
  m_spotTools->setEnabled(m_spot->isChecked());
  m_spotDiameter->setEnabled(m_spot->isChecked());
  // The summary: what OK makes, and the tools put in the machine.
  // The log has the plan as the model says it, in mm.
  QStringList words{said(str(m_plan, "message"))};
  QStringList logged{str(m_plan, "message")};
  if (m_spot->isChecked() && !spot.isEmpty()) {
    words << said(str(spot, "message"));
    logged << str(spot, "message");
  }
  QStringList added;
  for (const QJsonValue& value : m_plan.value(QStringLiteral("tools")).toArray()) {
    const QJsonObject t = value.toObject().value(QStringLiteral("tool")).toObject();
    added << tr("T%1 %2").arg(t.value(QStringLiteral("number")).toInt()).arg(str(t, "name"));
  }
  if (!added.isEmpty()) {
    words << tr("Put in the machine: %1.").arg(added.join(QStringLiteral(", ")));
    logged << words.last();
  }
  m_summary->setText(m_problem.isEmpty() ? words.join(QLatin1Char(' ')) : noticeLevelText(NoticeLevel::Error, m_problem));
  m_ok->setEnabled(m_problem.isEmpty());
  m_filling = false;
  qInfo().noquote() << QStringLiteral("CAM Make Hole Operations plan: %1").arg(logged.join(QLatin1Char(' ')));
}

} // namespace mitcad
