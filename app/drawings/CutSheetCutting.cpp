// SPDX-License-Identifier: MIT
// A cut sheet's nesting, cutting paths and plasma program (mitcad#2553;
// app/COMMANDS.md, "Nest Flat Patterns and the cutting program"): the Cut
// Sheet tab's Nest Components…, Show Cutting Paths and Cutting Program…
// and the cut sheet panel's rows of them, members of DrawingWorkspace kept
// apart from its own file. The model works the paths out
// (core/model-api/src/cut_sheets/cutting.rs); this file asks and shows.
#include "DrawingWorkspace.hpp"

#include <exception>
#include <initializer_list>
#include <optional>

#include <QComboBox>
#include <QDialog>
#include <QDialogButtonBox>
#include <QDir>
#include <QDoubleSpinBox>
#include <QFormLayout>
#include <QJsonArray>
#include <QLabel>
#include <QPushButton>
#include <QSettings>
#include <QSpinBox>
#include <QStringList>
#include <QVBoxLayout>
#include <QtLogging>

#include "../browser/DocumentHost.hpp"
#include "../cam/CamLengthBox.hpp"
#include "../framework/Command.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/LengthField.hpp"
#include "../framework/LengthUnits.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/SheetStockFields.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad::drawings {
namespace {

// The spacing and the edge clearance Nest Components… offers first: the
// last ones chosen, mm (Nest Flat Patterns' too).
const char* const kNestGapKey = "drawings/cutSheetNestGap";
const char* const kNestEdgeKey = "drawings/cutSheetNestEdge";

// The layout's problems of a cut_sheet_cutting answer, in the interface
// language.
QStringList cuttingProblems(const QJsonObject& cutting) {
  QStringList problems;
  for (const QJsonValue& value : cutting.value(QStringLiteral("problems")).toArray()) {
    problems << mitcad::modelMessage(userText(value.toObject().value(QStringLiteral("message")).toString()));
  }
  return problems;
}

// What a ready layout's program does, in words.
QString readyText(const QJsonObject& cutting, const QString& unit) {
  const int cuts = cutting.value(QStringLiteral("pierces")).toInt();
  const int holes = cutting.value(QStringLiteral("holes")).toInt();
  const double length = cutting.value(QStringLiteral("cut_length")).toDouble();
  const double seconds = cutting.value(QStringLiteral("arc_time")).toDouble();
  // Two counts: each its own text with its plural, put into a whole
  // sentence (docs/ui-conventions.md, rule 12).
  return DrawingWorkspace::tr("Ready to cut: %1 (%2), %3 cut, the arc on for %4 s.")
      .arg(DrawingWorkspace::tr("%n loop(s)", nullptr, cuts), DrawingWorkspace::tr("%n hole(s)", nullptr, holes),
           plainDecimal(length / lengthUnitSize(unit), decimalsInUnit(0, unit)) + kNoBreakSpace + unit)
      .arg(seconds, 0, 'f', 0);
}

} // namespace

void DrawingWorkspace::nestParts() {
  if (!isOpen() || !m_cutSheet) {
    return;
  }
  const QString unit = m_host.model().lengthUnit();
  QDialog dialog(this);
  dialog.setWindowTitle(tr("Nest Components"));
  auto* form = new QFormLayout(&dialog);
  QSpinBox* sheets = sheetstock::sheetsBox(QStringLiteral("cutSheetNestSheets"));
  LengthField* gap = sheetstock::spacingField(QStringLiteral("cutSheetNestGap"), unit, false);
  LengthField* edge = sheetstock::edgeField(QStringLiteral("cutSheetNestEdge"), unit);
  // As the sheet was nested last, else the last ones chosen.
  const double spacing = QSettings().value(QString::fromLatin1(kNestGapKey), 5.0).toDouble();
  gap->setMillimetres(spacing);
  edge->setMillimetres(QSettings().value(QString::fromLatin1(kNestEdgeKey), spacing).toDouble());
  if (const QJsonValue room = sheetstock::storedLength(m_answer, QStringLiteral("spacing")); !room.isNull()) {
    const QJsonValue border = sheetstock::storedLength(m_answer, QStringLiteral("edge"));
    gap->setLength(room);
    edge->setLength(border.isNull() ? room : border);
  }
  form->addRow(sheetstock::sheetsWords(), sheets);
  form->addRow(sheetstock::spacingWords(), gap);
  form->addRow(sheetstock::edgeWords(), edge);
  auto* how = new QLabel(tr("The components are laid out by their outlines, the largest first, also in the holes of "
                            "others where they fit. Those that do not fit go on to further cut sheets of the same "
                            "size."));
  how->setWordWrap(true);
  form->addRow(how);
  QLabel* wrong = sheetstock::problemLabel(QStringLiteral("cutSheetNestProblem"));
  form->addRow(wrong);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
  QPushButton* ok = buttons->button(QDialogButtonBox::Ok);
  ok->setText(tr("Nest"));
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  form->addRow(buttons);
  const auto update = [gap, edge, wrong, ok] {
    const QString problem = gap->problem();
    ok->setEnabled(sheetstock::showProblem(wrong, problem.isEmpty() ? edge->problem() : problem));
  };
  connect(gap, &LengthField::lengthChanged, &dialog, update);
  connect(edge, &LengthField::lengthChanged, &dialog, update);
  update();
  qDebug().noquote() << QStringLiteral("Cut sheet nest dialog opened");
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  if (const std::optional<double> room = gap->millimetres()) {
    QSettings().setValue(QString::fromLatin1(kNestGapKey), *room);
  }
  if (const std::optional<double> room = edge->millimetres()) {
    QSettings().setValue(QString::fromLatin1(kNestEdgeKey), *room);
  }
  QJsonObject fields{{QStringLiteral("gap"), gap->length()}, {QStringLiteral("edge"), edge->length()}};
  if (sheets->value() > 0) {
    fields.insert(QStringLiteral("sheets"), sheets->value());
  }
  nestNow(fields);
}

void DrawingWorkspace::nestNow(const QJsonObject& fields) {
  QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("nest_cut_sheet")},
                      {QStringLiteral("drawing"), m_drawing}};
  for (auto it = fields.begin(); it != fields.end(); ++it) {
    command.insert(it.key(), it.value());
  }
  // On the model's worker: a nesting that takes long shows its progress and
  // Cancel.
  QJsonObject result;
  if (!run(command, &result)) {
    return;
  }
  const int warnings = static_cast<int>(result.value(QStringLiteral("warnings")).toArray().size());
  const QJsonArray sheets = result.value(QStringLiteral("sheets")).toArray();
  qInfo().noquote() << QStringLiteral("Cut sheet nested: %1 sheet(s), %2 warning(s)").arg(sheets.size()).arg(warnings);
  // A warning is shown as the sheet is drawn again.
  if (warnings == 0) {
    setStatus(tr("Components nested on %n cut sheet(s): %1.", nullptr, static_cast<int>(sheets.size()))
                  .arg(sheetstock::sheetsUsed(sheets)),
              false);
  }
}

void DrawingWorkspace::setCuttingPaths(bool on) {
  if (on == m_cuttingPaths) {
    return;
  }
  m_cuttingPaths = on;
  m_loggedCutting.clear();
  qDebug().noquote() << QStringLiteral("Cut sheet cutting paths: %1").arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  refresh();
}

void DrawingWorkspace::showCutting(const QJsonObject& answer) {
  const QJsonObject cutting = answer.value(QStringLiteral("cutting_paths")).toObject();
  if (!m_cuttingPaths || cutting.isEmpty()) {
    m_loggedCutting.clear();
    return;
  }
  const QStringList problems = cuttingProblems(cutting);
  const QString line =
      problems.isEmpty()
          ? QStringLiteral("Cut sheet cutting: ready, %1 cuts, %2 holes")
                .arg(cutting.value(QStringLiteral("pierces")).toInt())
                .arg(cutting.value(QStringLiteral("holes")).toInt())
          : QStringLiteral("Cut sheet cutting: %1").arg(problems.join(QLatin1Char(' ')));
  if (line == m_loggedCutting) {
    return;
  }
  m_loggedCutting = line;
  qDebug().noquote() << line;
  if (problems.isEmpty()) {
    setStatus(readyText(cutting, m_host.model().lengthUnit()), false);
  } else {
    setStatus(problems.join(QLatin1Char(' ')), true);
  }
}

void DrawingWorkspace::addKerfRows() {
  // Whose kerf each component is cut with: its Sheet Rules', or one of the
  // sheet's own. The value last typed is offered, and taken once Own Value
  // is chosen and the field left.
  auto* kerf = new sheetstock::KerfField(QStringLiteral("cutSheetKerf"), m_host.model().lengthUnit());
  const QJsonValue stored = sheetstock::storedKerf(m_answer);
  kerf->setKerf(stored);
  const auto change = [this](const QJsonValue& value) {
    afterEvent([this, value] {
      run({{QStringLiteral("cmd"), QStringLiteral("edit_cut_sheet")},
           {QStringLiteral("drawing"), m_drawing},
           {QStringLiteral("kerf"), value}});
    });
  };
  connect(kerf->source(), &QComboBox::activated, this, [kerf, stored, change] {
    if (!kerf->fromRules()) {
      kerf->value()->setFocus(Qt::OtherFocusReason);
      kerf->value()->selectAll();
    } else if (!stored.isNull()) {
      change(QJsonValue(QJsonValue::Null));
    }
  });
  connect(kerf->value(), &QLineEdit::editingFinished, this, [this, kerf, change] {
    if (const QString problem = kerf->problem(); !problem.isEmpty()) {
      setStatus(problem, true);
      return;
    }
    const QJsonValue typed = kerf->kerf();
    if (!typed.isNull() && typed != sheetstock::storedKerf(m_answer)) {
      kerf->remember();
      change(typed);
    }
  });
  m_form->addRow(sheetstock::kerfWords(), kerf);
  // From Rules, the value they give.
  const QJsonValue common = m_answer.value(QStringLiteral("kerf"));
  if (stored.isNull() && common.isDouble() && common.toDouble() > 0.0) {
    auto* value = panelValue(lengthToRead(common.toDouble(), m_host.model().lengthUnit()));
    value->setObjectName(QStringLiteral("cutSheetRulesKerf"));
    m_form->addRow(QString(), value);
  }
  const auto say = [this](const QString& text, const char* name) {
    auto* said = new QLabel(text);
    said->setObjectName(QString::fromLatin1(name));
    said->setWordWrap(true);
    setWarningStyleSheet(said);
    m_form->addRow(said);
  };
  for (const QString& note : sheetstock::kerfNotes(m_answer)) {
    say(note, "cutSheetKerfNote");
  }
  for (const QJsonValue& value : m_answer.value(QStringLiteral("kerf_notes")).toArray()) {
    if (value.toObject().value(QStringLiteral("kind")).toString() == QStringLiteral("not_the_rules")) {
      auto* rules = new QPushButton(tr("Use the Rules' Kerf"));
      rules->setObjectName(QStringLiteral("cutSheetUseRulesKerf"));
      rules->setToolTip(tr("Cuts each component with the kerf of its own Sheet Rules"));
      connect(rules, &QPushButton::clicked, this, [change] { change(QJsonValue(QJsonValue::Null)); });
      m_form->addRow(QString(), rules);
    }
  }
}

void DrawingWorkspace::addOutOfDateRows() {
  const QJsonArray reasons = m_answer.value(QStringLiteral("out_of_date")).toArray();
  if (reasons.isEmpty()) {
    return;
  }
  QStringList words;
  for (const QJsonValue& reason : reasons) {
    words << mitcad::modelMessage(userText(reason.toString()));
  }
  auto* said = new QLabel(words.join(QLatin1Char('\n')));
  said->setObjectName(QStringLiteral("cutSheetOutOfDate"));
  said->setWordWrap(true);
  setWarningStyleSheet(said);
  m_form->addRow(said);
  auto* again = new QPushButton(tr("Nest Again"));
  again->setObjectName(QStringLiteral("cutSheetNestAgain"));
  again->setToolTip(tr("Nests the components again with the sheet's spacing and size as they are now"));
  connect(again, &QPushButton::clicked, this, [this] { afterEvent([this] { nestNow({}); }); });
  m_form->addRow(QString(), again);
}

void DrawingWorkspace::addCuttingRows() {
  addKerfRows();
  addOutOfDateRows();
  // With Show Cutting Paths on, whether the layout can be cut.
  const QJsonObject cutting = m_answer.value(QStringLiteral("cutting_paths")).toObject();
  if (m_cuttingPaths && !cutting.isEmpty()) {
    const QStringList problems = cuttingProblems(cutting);
    if (problems.isEmpty()) {
      auto* ready = new QLabel(readyText(cutting, m_host.model().lengthUnit()));
      ready->setWordWrap(true);
      m_form->addRow(ready);
    }
    for (const QString& problem : problems) {
      auto* said = new QLabel(problem);
      said->setWordWrap(true);
      setErrorStyleSheet(said);
      m_form->addRow(said);
    }
  }
  auto* nest = new QPushButton(tr("Nest Components…"));
  nest->setObjectName(QStringLiteral("cutSheetNest"));
  connect(nest, &QPushButton::clicked, this, [this] { afterEvent([this] { nestParts(); }); });
  m_form->addRow(QString(), nest);
  auto* program = new QPushButton(tr("Cutting Program…"));
  program->setObjectName(QStringLiteral("cutSheetProgram"));
  connect(program, &QPushButton::clicked, this,
          [this] { afterEvent([this] { postCuttingProgram(); }); });
  m_form->addRow(QString(), program);
}

void DrawingWorkspace::postCuttingProgram() {
  if (!isOpen() || !m_cutSheet) {
    return;
  }
  const QJsonObject stored = m_answer.value(QStringLiteral("cutting")).toObject();
  const QJsonValue storedKerf = sheetstock::storedKerf(m_answer);
  // Shown and typed in the design's unit, kept in mm; the program is written
  // in its own units.
  const QString unit = m_host.model().lengthUnit();
  QDialog dialog(this);
  dialog.setWindowTitle(tr("Cutting Program"));
  auto* column = new QVBoxLayout(&dialog);
  auto* about = new QLabel(tr("A plasma torch on a grbl 1.1 controller: the torch on M3, off M5, its height on Z. The "
                              "work zero is the sheet's lower left corner on its top surface. Bend lines and marks "
                              "are not cut."));
  about->setWordWrap(true);
  column->addWidget(about);
  auto* form = new QFormLayout;
  column->addLayout(form);
  const auto box = [](double value, double low, double high, int decimals, const QString& suffix, const char* name,
                      const QString& tooltip) {
    auto* spin = new QDoubleSpinBox;
    spin->setObjectName(QString::fromLatin1(name));
    spin->setRange(low, high);
    spin->setDecimals(decimals);
    spin->setSuffix(suffix);
    spin->setValue(value);
    spin->setToolTip(tooltip);
    return spin;
  };
  const auto number = [&stored](const char* key, double fallback) {
    return stored.value(QString::fromLatin1(key)).toDouble(fallback);
  };
  const auto length = [&unit](double value, double low, double high, int decimals, const char* name,
                              const QString& tooltip) {
    auto* spin = new cam::CamLengthBox(low, high, decimals, decimals > 1 ? 0.1 : 1.0, unit);
    spin->setObjectName(QString::fromLatin1(name));
    spin->setMillimetres(value);
    spin->setToolTip(tooltip);
    return spin;
  };
  auto* kerf = new sheetstock::KerfField(QStringLiteral("cutKerf"), unit);
  kerf->setKerf(storedKerf);
  cam::CamLengthBox* feed =
      length(number("feed", 2000.0), 1.0, 100000.0, 0, "cutFeed", tr("How fast the torch cuts"));
  feed->setSingleStep(millimetreUnit(unit) ? 100.0 : 1.0);
  feed->setSuffix(QLatin1Char(' ') + feedUnit(unit));
  cam::CamLengthBox* pierceHeight = length(number("pierce_height", 3.8), 0.01, 100.0, 2, "cutPierceHeight",
                                           tr("The torch's height above the sheet while it pierces"));
  QDoubleSpinBox* pierceDelay = box(number("pierce_delay", 0.5), 0.0, 60.0, 2, QStringLiteral(" s"), "cutPierceDelay",
                                    tr("How long the torch waits after it fires before it moves"));
  cam::CamLengthBox* cutHeight = length(number("cut_height", 1.5), 0.01, 100.0, 2, "cutCutHeight",
                                        tr("The torch's height above the sheet while it cuts"));
  cam::CamLengthBox* travelHeight = length(number("travel_height", 10.0), 0.1, 1000.0, 1, "cutTravelHeight",
                                           tr("The height the torch moves across the sheet at"));
  cam::CamLengthBox* leadIn = length(number("lead_in", 4.0), 0.0, 100.0, 1, "cutLeadIn",
                                     tr("The longest straight run from the pierce point onto the outline"));
  auto* units = new QComboBox;
  units->setObjectName(QStringLiteral("cutUnits"));
  units->addItem(tr("Millimeters"), QStringLiteral("millimetres"));
  units->addItem(tr("Inches"), QStringLiteral("inches"));
  units->setCurrentIndex(stored.value(QStringLiteral("units")).toString() == QStringLiteral("inches") ? 1 : 0);
  units->setToolTip(tr("The units of the program's numbers"));
  form->addRow(sheetstock::kerfWords(), kerf);
  form->addRow(tr("&Feed"), feed);
  form->addRow(tr("&Pierce height"), pierceHeight);
  form->addRow(tr("Pierce &delay"), pierceDelay);
  form->addRow(tr("&Cut height"), cutHeight);
  form->addRow(tr("&Travel height"), travelHeight);
  form->addRow(tr("&Lead-in"), leadIn);
  form->addRow(tr("&Units"), units);
  auto* state = new QLabel;
  state->setObjectName(QStringLiteral("cutProgramState"));
  state->setWordWrap(true);
  column->addWidget(state);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  QPushButton* save = buttons->addButton(tr("Save Program…"), QDialogButtonBox::AcceptRole);
  save->setObjectName(QStringLiteral("cutProgramSave"));
  connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  column->addWidget(buttons);
  const auto settings = [=] {
    QJsonObject values{{QStringLiteral("feed"), feed->millimetres()},
                       {QStringLiteral("pierce_height"), pierceHeight->millimetres()},
                       {QStringLiteral("pierce_delay"), pierceDelay->value()},
                       {QStringLiteral("cut_height"), cutHeight->millimetres()},
                       {QStringLiteral("travel_height"), travelHeight->millimetres()},
                       {QStringLiteral("lead_in"), leadIn->millimetres()},
                       {QStringLiteral("units"), units->currentData().toString()}};
    // The line numbers as the cut sheet keeps them.
    values.insert(QStringLiteral("line_numbers"), stored.value(QStringLiteral("line_numbers")).toBool());
    return values;
  };
  // Tried with the dialog's values: the model says whether the layout can
  // be cut with them, and why not.
  const auto check = [this, settings, kerf, state, save] {
    if (const QString problem = kerf->problem(); !problem.isEmpty()) {
      state->setText(problem);
      setErrorStyleSheet(state);
      save->setEnabled(false);
      return;
    }
    QJsonObject answer;
    try {
      answer = readModel().queryObject({{QStringLiteral("query"), QStringLiteral("cut_sheet_cutting")},
                                           {QStringLiteral("drawing"), m_drawing},
                                           {QStringLiteral("cutting"), settings()},
                                           {QStringLiteral("kerf"), kerf->kerf()},
                                           {QStringLiteral("geometry"), false}});
    } catch (const std::exception& e) {
      state->setText(mitcad::modelMessage(userText(QString::fromUtf8(e.what()))));
      setErrorStyleSheet(state);
      save->setEnabled(false);
      return;
    }
    const QStringList problems = cuttingProblems(answer);
    const bool ready = answer.value(QStringLiteral("ready")).toBool();
    if (ready) {
      state->setText(readyText(answer, m_host.model().lengthUnit()));
      state->setStyleSheet(QString());
    } else {
      state->setText(problems.join(QLatin1Char('\n')));
      setErrorStyleSheet(state);
    }
    save->setEnabled(ready);
    qDebug().noquote() << QStringLiteral("Cutting program check: %1")
                              .arg(ready ? QStringLiteral("ready") : logname::text(problems.join(QLatin1Char(' '))));
  };
  for (QDoubleSpinBox* spin : std::initializer_list<QDoubleSpinBox*>{feed, pierceHeight, pierceDelay, cutHeight,
                                                                     travelHeight, leadIn}) {
    connect(spin, &QDoubleSpinBox::valueChanged, &dialog, [check] { check(); });
  }
  connect(kerf, &sheetstock::KerfField::kerfChanged, &dialog, [check] { check(); });
  connect(units, &QComboBox::currentIndexChanged, &dialog, [check] { check(); });
  check();
  qDebug().noquote() << QStringLiteral("Cutting program dialog opened");
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const QJsonObject chosen = settings();
  const QJsonValue chosenKerf = kerf->kerf();
  kerf->remember();
  // The settings kept with the cut sheet when they changed and the model
  // can change now (one undo step); the program takes them either way.
  if ((chosen != stored || chosenKerf != storedKerf) && m_host.canChangeModel()) {
    run({{QStringLiteral("cmd"), QStringLiteral("edit_cut_sheet")},
         {QStringLiteral("drawing"), m_drawing},
         {QStringLiteral("kerf"), chosenKerf},
         {QStringLiteral("cutting"), chosen}});
  }
  const QString suggested =
      QDir(dialogStartFolder(DialogGroup::Export, QDir::homePath())).filePath(m_name + QStringLiteral(".nc"));
  const QString path = dialogSaveFileName(this, tr("Save Cutting Program"), suggested, tr("G-code (*.nc)"));
  if (path.isEmpty()) {
    return;
  }
  rememberDialogFolder(DialogGroup::Export, path);
  QJsonObject result;
  qDebug().noquote() << QStringLiteral("Cutting program: %1").arg(QDir::toNativeSeparators(path));
  if (!m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("post_cut_sheet")},
                               {QStringLiteral("drawing"), m_drawing},
                               {QStringLiteral("path"), path},
                               {QStringLiteral("cutting"), chosen},
                               {QStringLiteral("kerf"), chosenKerf}},
                              &result)) {
    setStatus(mitcad::modelMessage(userText(m_host.lastError())), true);
    return;
  }
  const int cuts = result.value(QStringLiteral("pierces")).toInt();
  qInfo().noquote() << QStringLiteral("Cutting program written %1: cut sheet %2, %3 cuts, %4 lines")
                           .arg(path, m_name)
                           .arg(cuts)
                           .arg(result.value(QStringLiteral("lines")).toInt());
  setStatus(tr("Saved the cutting program %1 (%n loop(s)).", nullptr, cuts).arg(QDir::toNativeSeparators(path)),
            false);
}

} // namespace mitcad::drawings
