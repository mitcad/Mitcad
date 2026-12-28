// SPDX-License-Identifier: MIT
// The form of library sheet rules (mitcad#6984; SheetRulesForm.hpp).
#include "SheetRulesForm.hpp"

#include <algorithm>
#include <initializer_list>
#include <utility>

#include <QAbstractItemView>
#include <QComboBox>
#include <QCoreApplication>
#include <QDebug>
#include <QDialogButtonBox>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QFormLayout>
#include <QFrame>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QPushButton>
#include <QTableWidget>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>

#include "../commands/SheetLimitInputs.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FitToScreen.hpp"
#include "../framework/Numbers.hpp"
#include "../mcp/LogNames.hpp"

namespace mitcad {

// A length in the design's unit. A value nobody changed keeps the
// millimetres it was set to, whatever the box rounds them to.
class LengthBox : public DecimalSpinBox {
public:
  LengthBox(const QString& unit, double millimetres, QWidget* parent) : DecimalSpinBox(parent), m_unit(millimetres) {
    setDecimals(m_unit > 1.0 ? 6 : 4);
    setSingleStep(m_unit > 1.0 ? 0.01 : 0.1);
    setSuffix(QChar(0x00a0) + unit);
  }

  void setMillimetres(double millimetres) {
    setValue(millimetres / m_unit);
    m_given = millimetres;
    m_shown = value();
  }

  double millimetres() const { return value() == m_shown ? m_given : value() * m_unit; }

private:
  double m_unit;
  double m_given = 0.0;
  double m_shown = 0.0;
};

namespace {

using Options = QVector<QPair<QString, QString>>;

// The options' labels are the sheet commands' (commands/SheetCommands.cpp),
// in the catalogues' context Choice.
void fill(QComboBox* box, const Options& options) {
  for (const auto& [value, label] : options) {
    box->addItem(QCoreApplication::translate("Choice", label.toUtf8().constData()), value);
  }
}

const Options& flutes() {
  static const Options options{{QStringLiteral("F"), QStringLiteral("F")},   {QStringLiteral("E"), QStringLiteral("E")},
                               {QStringLiteral("B"), QStringLiteral("B")},   {QStringLiteral("C"), QStringLiteral("C")},
                               {QStringLiteral("A"), QStringLiteral("A")},   {QStringLiteral("EB"), QStringLiteral("EB")},
                               {QStringLiteral("BC"), QStringLiteral("BC")}};
  return options;
}

QString chosen(const QComboBox* box) { return box->currentData().toString(); }

// Chooses a value; one the list does not have is added as it is, so that
// saving keeps it.
void choose(QComboBox* box, const QString& value) {
  int index = box->findData(value);
  if (index < 0) {
    box->addItem(value, value);
    index = box->count() - 1;
  }
  box->setCurrentIndex(index);
}

QString text(const QJsonObject& object, const char* field) { return object.value(QLatin1String(field)).toString(); }

const QString kOwnRows = QStringLiteral("own");

} // namespace

QJsonObject SheetRulesForm::startingRules() {
  const auto relief = [] {
    return QJsonObject{{QStringLiteral("type"), QStringLiteral("round")},
                       {QStringLiteral("width"), 1.0},
                       {QStringLiteral("depth"), 2.0}};
  };
  return {{QStringLiteral("thickness"), 1.0},
          {QStringLiteral("bend_radius"), 1.0},
          {QStringLiteral("allowance"),
           QJsonObject{{QStringLiteral("type"), QStringLiteral("k_factor")}, {QStringLiteral("k"), 0.44}}},
          {QStringLiteral("reference_side"), QStringLiteral("front")},
          {QStringLiteral("bend_relief"), relief()},
          {QStringLiteral("corner_relief"), relief()}};
}

SheetRulesForm::SheetRulesForm(const QString& title, const QJsonObject& item, Setup setup, QWidget* parent)
    : QDialog(parent), m_setup(std::move(setup)) {
  setObjectName(QStringLiteral("sheetRulesForm"));
  setWindowTitle(title);
  auto* page = new QWidget;
  m_form = new QFormLayout(page);
  const auto combo = [this](const char* name, const QString& tip, const Options& options) {
    auto* box = new QComboBox(this);
    box->setObjectName(QLatin1String(name));
    box->setToolTip(tip);
    fill(box, options);
    return box;
  };
  const auto line = [this](const char* name, const QString& tip) {
    auto* edit = new QLineEdit(this);
    edit->setObjectName(QLatin1String(name));
    edit->setToolTip(tip);
    return edit;
  };

  m_name = line("sheetRulesName", tr("The rules' name, unique in their library"));
  m_category = new QComboBox(this);
  m_category->setObjectName(QStringLiteral("sheetRulesCategory"));
  m_category->setToolTip(tr("Free text the list groups the rules by, such as a process, a press or a customer"));
  m_category->setEditable(true);
  m_category->setInsertPolicy(QComboBox::NoInsert);
  m_category->addItem(QString());
  m_category->addItems(m_setup.categories);
  m_material = new QComboBox(this);
  m_material->setObjectName(QStringLiteral("sheetRulesMaterial"));
  m_material->setToolTip(tr("Rules for a sheet's material are offered first; they never set a material"));
  m_material->addItem(tr("Any material"), QString());
  for (const auto& [id, name] : std::as_const(m_setup.materials)) {
    m_material->addItem(name, id);
  }
  m_process = combo("sheetRulesProcess",
                    tr("From the part's material, else metal; metal folds, board creases, laser sheet joins"),
                    {{QStringLiteral("material"), QStringLiteral("From Material")},
                     {QStringLiteral("metal"), QStringLiteral("Metal")},
                     {QStringLiteral("board"), QStringLiteral("Board")},
                     {QStringLiteral("laser_sheet"), QStringLiteral("Laser Sheet")}});
  m_thickness = lengthBox(QStringLiteral("sheetRulesThickness"),
                          tr("The sheet's thickness, for every face and flange of these rules"), 1.0);
  m_radius = lengthBox(QStringLiteral("sheetRulesRadius"), tr("The default inside radius of bends"), 1.0);
  m_method = combo("sheetRulesAllowance", tr("How a fold's flat length is worked out"),
                   {{QStringLiteral("k_factor"), QStringLiteral("K-Factor")},
                    {QStringLiteral("bend_allowance"), QStringLiteral("Bend Allowance")},
                    {QStringLiteral("bend_deduction"), QStringLiteral("Bend Deduction")},
                    {QStringLiteral("crease_table"), QStringLiteral("Crease Table")},
                    {QStringLiteral("kerf_bend"), QStringLiteral("Kerf Bend")},
                    {QStringLiteral("bend_table"), QStringLiteral("Bend Table")},
                    {QStringLiteral("equation"), QStringLiteral("Equation")}});
  m_kFactor = line("sheetRulesKFactor",
                   tr("Where the neutral surface lies in the thickness, from 0 inside to 1 outside"));
  m_allowance = lengthBox(QStringLiteral("sheetRulesBendAllowance"),
                          tr("The measured flat length of a 90° fold; other angles in proportion"), 2.0);
  m_deduction = lengthBox(QStringLiteral("sheetRulesBendDeduction"),
                          tr("The measured bend deduction of a 90° fold; may be close to 0 for a sharp crease"), 1.0,
                          true);
  m_flute = combo("sheetRulesFlute", tr("The board's flute, which the crease table's rows match"),
                  Options{{QString(), QStringLiteral("None")}} + flutes());

  m_creases = new QWidget(this);
  auto* creases = new QVBoxLayout(m_creases);
  creases->setContentsMargins(0, 0, 0, 0);
  m_creaseTable = new QTableWidget(0, 7, m_creases);
  m_creaseTable->setObjectName(QStringLiteral("sheetRulesCreases"));
  m_creaseTable->setHorizontalHeaderLabels(
      {tr("Thickness"), tr("Flute"), tr("Direction"), tr("Front"), tr("Measured"), tr("Value per 90°"), QString()});
  m_creaseTable->horizontalHeader()->setSectionResizeMode(QHeaderView::ResizeToContents);
  m_creaseTable->verticalHeader()->hide();
  m_creaseTable->setSelectionMode(QAbstractItemView::NoSelection);
  m_creaseTable->setMinimumHeight(140);
  auto* addRow = new QPushButton(tr("Add Row"), m_creases);
  addRow->setObjectName(QStringLiteral("sheetRulesAddCrease"));
  addRow->setToolTip(tr("Another measured crease; a fold takes the matching row of the nearest thickness"));
  connect(addRow, &QPushButton::clicked, this, [this] {
    addCreaseRow({{QStringLiteral("thickness"), m_thickness->millimetres()}, {QStringLiteral("deduction"), 4.0}});
  });
  creases->addWidget(m_creaseTable);
  creases->addWidget(addRow, 0, Qt::AlignLeft);

  m_bendTableRow = new QWidget(this);
  auto* tables = new QVBoxLayout(m_bendTableRow);
  tables->setContentsMargins(0, 0, 0, 0);
  m_bendTable = combo("sheetRulesBendTable", tr("Bend allowances by thickness, radius and angle"),
                      {{QStringLiteral("steel"), QStringLiteral("Steel")},
                       {QStringLiteral("stainless_steel"), QStringLiteral("Stainless Steel")},
                       {QStringLiteral("aluminium"), QStringLiteral("Aluminum")}});
  m_bendTableText = new QLabel(m_bendTableRow);
  m_bendTableText->setObjectName(QStringLiteral("sheetRulesBendTableText"));
  m_bendTableText->setWordWrap(true);
  auto* readTable = new QPushButton(tr("Import CSV…"), m_bendTableRow);
  readTable->setObjectName(QStringLiteral("sheetRulesReadTable"));
  readTable->setToolTip(tr("Reads a table's rows from a CSV file; the rules keep the rows, not the file"));
  auto* writeTable = new QPushButton(tr("Export CSV…"), m_bendTableRow);
  writeTable->setObjectName(QStringLiteral("sheetRulesWriteTable"));
  writeTable->setToolTip(tr("Writes the table to a CSV file, to be changed and read again"));
  connect(readTable, &QPushButton::clicked, this, &SheetRulesForm::readBendTable);
  connect(writeTable, &QPushButton::clicked, this, &SheetRulesForm::writeBendTable);
  auto* tableButtons = new QHBoxLayout;
  tableButtons->addWidget(readTable);
  tableButtons->addWidget(writeTable);
  tableButtons->addStretch(1);
  tables->addWidget(m_bendTable);
  tables->addWidget(m_bendTableText);
  tables->addLayout(tableButtons);

  m_equation = line("sheetRulesEquation", tr("The flat length of a fold in terms of thickness, radius and angle"));
  m_slitLength = lengthBox(QStringLiteral("sheetRulesSlitLength"),
                           tr("How long each slit of the kerf bend's lattice is, along the bend line"), 20.0);
  m_slitGap = lengthBox(QStringLiteral("sheetRulesSlitGap"), tr("The material left between two slits of a row"), 3.0);
  m_slitPitch = lengthBox(QStringLiteral("sheetRulesSlitPitch"),
                          tr("How far apart the rows of slits are across the bend"), 1.5);
  m_slitWidth = lengthBox(QStringLiteral("sheetRulesSlitWidth"), tr("How wide each slit is; 0: the kerf"), 0.0);
  m_kerf = lengthBox(QStringLiteral("sheetRulesKerf"),
                     tr("The width the cutting beam takes away: kerf compensation and a kerf bend's slit width"), 0.0);
  m_side = combo("sheetRulesSide", tr("Front: the material lies above the sketch; Back: below it"),
                 {{QStringLiteral("front"), QStringLiteral("Front")}, {QStringLiteral("back"), QStringLiteral("Back")}});
  m_bendRelief.type = combo("sheetRulesBendRelief", tr("Used where a flange, bend or fold ends inside the sheet"),
                            {{QStringLiteral("rectangular"), QStringLiteral("Rectangular")},
                             {QStringLiteral("round"), QStringLiteral("Round")},
                             {QStringLiteral("slit"), QStringLiteral("Tear")}});
  m_bendRelief.width = lengthBox(QStringLiteral("sheetRulesBendReliefWidth"),
                                 tr("How wide a bend relief cuts into the face"), 1.0);
  m_bendRelief.depth = lengthBox(QStringLiteral("sheetRulesBendReliefDepth"),
                                 tr("From where the bend starts on the face to the relief's tip, a Round relief's half "
                                    "circle included"),
                                 2.0);
  m_cornerRelief.type = combo("sheetRulesCornerRelief",
                              tr("Used where two bends meet: at Flange corners and by Corner Relief"),
                              {{QStringLiteral("rectangular"), QStringLiteral("Rectangular")},
                               {QStringLiteral("round"), QStringLiteral("Round")},
                               {QStringLiteral("tear"), QStringLiteral("Tear")}});
  m_cornerRelief.width = lengthBox(QStringLiteral("sheetRulesCornerReliefWidth"),
                                   tr("The width of the relief cut where two bends meet"), 1.0);

  m_form->addRow(tr("Name"), m_name);
  m_form->addRow(tr("Category"), m_category);
  m_form->addRow(tr("Material"), m_material);
  m_form->addRow(tr("Process"), m_process);
  m_form->addRow(tr("Thickness"), m_thickness);
  m_form->addRow(tr("Bend radius"), m_radius);
  m_form->addRow(tr("Allowance"), m_method);
  m_form->addRow(tr("K-factor"), m_kFactor);
  m_form->addRow(tr("Allowance per 90°"), m_allowance);
  m_form->addRow(tr("Deduction per 90°"), m_deduction);
  m_form->addRow(tr("Flute"), m_flute);
  m_form->addRow(tr("Crease table"), m_creases);
  m_form->addRow(tr("Bend table"), m_bendTableRow);
  m_form->addRow(tr("Equation"), m_equation);
  m_form->addRow(tr("Slit length"), m_slitLength);
  m_form->addRow(tr("Slit gap"), m_slitGap);
  m_form->addRow(tr("Row pitch"), m_slitPitch);
  m_form->addRow(tr("Slit width"), m_slitWidth);
  m_form->addRow(tr("Kerf"), m_kerf);
  m_form->addRow(tr("Sketch side"), m_side);
  m_form->addRow(tr("Bend relief"), m_bendRelief.type);
  m_form->addRow(tr("Bend relief width"), m_bendRelief.width);
  m_form->addRow(tr("Bend relief depth"), m_bendRelief.depth);
  m_form->addRow(tr("Corner relief"), m_cornerRelief.type);
  m_form->addRow(tr("Corner relief width"), m_cornerRelief.width);
  addLimitRows();

  auto* scroll = new FittingScrollArea(this);
  scroll->setWidgetResizable(true);
  scroll->setFrameShape(QFrame::NoFrame);
  scroll->setWidget(page);
  m_message = new QLabel(this);
  m_message->setObjectName(QStringLiteral("sheetRulesFormMessage"));
  m_message->setWordWrap(true);
  m_message->hide();
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel, this);
  m_ok = buttons->button(QDialogButtonBox::Ok);
  m_ok->setObjectName(QStringLiteral("sheetRulesOk"));
  connect(buttons, &QDialogButtonBox::accepted, this, &SheetRulesForm::commit);
  connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
  auto* layout = new QVBoxLayout(this);
  layout->addWidget(scroll, 1);
  layout->addWidget(m_message);
  layout->addWidget(buttons);

  load(item);
  connect(m_method, &QComboBox::currentIndexChanged, this, &SheetRulesForm::updateRows);
  connect(m_bendRelief.type, &QComboBox::currentIndexChanged, this, &SheetRulesForm::updateRows);
  connect(m_bendTable, &QComboBox::currentIndexChanged, this, &SheetRulesForm::showBendTable);
  updateRows();
  showBendTable();
  fitWindowToContents(this);
}

LengthBox* SheetRulesForm::lengthBox(const QString& name, const QString& tip, double millimetres, bool negative) {
  auto* box = new LengthBox(m_setup.unit, m_setup.millimetres, this);
  box->setObjectName(name);
  box->setToolTip(tip);
  box->setRange(negative ? -100000.0 : 0.0, 100000.0);
  box->setMillimetres(millimetres);
  return box;
}

// What the shop can cut and bend (mitcad#7292), as the Sheet Rules panel's
// Manufacturing limits section has it.
void SheetRulesForm::addLimitRows() {
  auto* heading = new QLabel(tr("Manufacturing limits"), this);
  QFont font = heading->font();
  font.setBold(true);
  heading->setFont(font);
  m_form->addRow(heading);
  for (const cmd::SheetLimitSize& size : cmd::sheetLimitSizes()) {
    Limit limit;
    limit.field = QString::fromLatin1(size.field);
    limit.standard = size.times;
    const QString tip = QCoreApplication::translate("QObject", size.tooltip);
    auto* row = new QWidget(this);
    auto* cells = new QHBoxLayout(row);
    cells->setContentsMargins(0, 0, 0, 0);
    auto* times = new DecimalSpinBox(row);
    times->setObjectName(QStringLiteral("sheetRules_%1_times").arg(limit.field));
    times->setToolTip(tip);
    times->setDecimals(3);
    times->setRange(0.0, 1000.0);
    times->setSingleStep(0.5);
    limit.times = times;
    limit.length = lengthBox(QStringLiteral("sheetRules_%1_length").arg(limit.field), tip, size.times);
    limit.as = new QComboBox(row);
    limit.as->setObjectName(QStringLiteral("sheetRules_%1_as").arg(limit.field));
    limit.as->setToolTip(tr("Whether the size follows the sheet's thickness or is a length of its own"));
    fill(limit.as, {{QStringLiteral("times"), QStringLiteral("Times the Thickness")},
                    {QStringLiteral("length"), QStringLiteral("Length")}});
    cells->addWidget(limit.times, 1);
    cells->addWidget(limit.length, 1);
    cells->addWidget(limit.as);
    const auto shown = [limit] {
      const bool length = chosen(limit.as) == QStringLiteral("length");
      limit.times->setVisible(!length);
      limit.length->setVisible(length);
    };
    connect(limit.as, &QComboBox::currentIndexChanged, row, shown);
    shown();
    m_form->addRow(QCoreApplication::translate("QObject", size.label), row);
    m_limits.append(limit);
  }
  const auto machine = [this](const char* name, const QString& label, const QString& tip) {
    LengthBox* box = lengthBox(QLatin1String(name), tip, 0.0);
    // 0 is no size: the check leaves it out.
    box->setSpecialValueText(tr("Not checked"));
    m_form->addRow(label, box);
    return box;
  };
  m_blankWidth = machine("sheetRulesBlankWidth", tr("Largest blank width"),
                         tr("The width of the largest sheet the machine takes; 0: not checked"));
  m_blankLength = machine("sheetRulesBlankLength", tr("Largest blank length"),
                          tr("The length of the largest sheet the machine takes; 0: not checked"));
  m_longestBend = machine("sheetRulesLongestBend", tr("Longest bend"),
                          tr("The longest bend the press makes; 0: not checked"));
}

void SheetRulesForm::loadLimits() {
  const QJsonObject given = m_rules.value(QStringLiteral("manufacturing")).toObject();
  for (const Limit& limit : std::as_const(m_limits)) {
    const QJsonObject size = given.value(limit.field).toObject();
    const QJsonValue length = size.value(QStringLiteral("length"));
    limit.times->setValue(size.value(QStringLiteral("times")).toDouble(limit.standard));
    if (length.isDouble()) {
      limit.length->setMillimetres(length.toDouble());
    }
    choose(limit.as, length.isDouble() ? QStringLiteral("length") : QStringLiteral("times"));
  }
  const QJsonObject blank = given.value(QStringLiteral("largest_blank")).toObject();
  m_blankWidth->setMillimetres(blank.value(QStringLiteral("width")).toDouble());
  m_blankLength->setMillimetres(blank.value(QStringLiteral("length")).toDouble());
  m_longestBend->setMillimetres(given.value(QStringLiteral("longest_bend")).toDouble());
}

QJsonObject SheetRulesForm::limits() const {
  QJsonObject out;
  for (const Limit& limit : m_limits) {
    if (chosen(limit.as) == QStringLiteral("length")) {
      out.insert(limit.field, QJsonObject{{QStringLiteral("length"), limit.length->millimetres()}});
    } else if (limit.times->value() != limit.standard) {
      out.insert(limit.field, QJsonObject{{QStringLiteral("times"), limit.times->value()}});
    }
  }
  const double width = m_blankWidth->millimetres();
  const double length = m_blankLength->millimetres();
  if (width > 0.0 || length > 0.0) {
    // One side given is a square sheet.
    out.insert(QStringLiteral("largest_blank"),
               QJsonObject{{QStringLiteral("width"), width > 0.0 ? width : length},
                           {QStringLiteral("length"), length > 0.0 ? length : width}});
  }
  if (m_longestBend->millimetres() > 0.0) {
    out.insert(QStringLiteral("longest_bend"), m_longestBend->millimetres());
  }
  return out;
}

void SheetRulesForm::load(const QJsonObject& item) {
  m_name->setText(text(item, "name"));
  m_category->setCurrentText(text(item, "category"));
  const QJsonObject material = item.value(QStringLiteral("material")).toObject();
  const QString id = text(material, "id");
  if (m_material->findData(id) < 0) {
    // A material of another computer or design: kept as it is.
    m_material->addItem(text(material, "name"), id);
    m_setup.materialNames.insert(id, text(material, "name"));
  }
  choose(m_material, id);

  m_rules = item.value(QStringLiteral("rules")).toObject();
  const auto length = [](LengthBox* box, const QJsonObject& object, const char* field) {
    const QJsonValue value = object.value(QLatin1String(field));
    if (value.isDouble()) {
      box->setMillimetres(value.toDouble());
    }
  };
  choose(m_process, m_rules.value(QStringLiteral("process")).toString(QStringLiteral("material")));
  length(m_thickness, m_rules, "thickness");
  length(m_radius, m_rules, "bend_radius");
  length(m_kerf, m_rules, "kerf");
  choose(m_flute, text(m_rules, "flute"));
  choose(m_side, m_rules.value(QStringLiteral("reference_side")).toString(QStringLiteral("front")));
  const QJsonObject bend = m_rules.value(QStringLiteral("bend_relief")).toObject();
  choose(m_bendRelief.type, text(bend, "type"));
  length(m_bendRelief.width, bend, "width");
  length(m_bendRelief.depth, bend, "depth");
  const QJsonObject corner = m_rules.value(QStringLiteral("corner_relief")).toObject();
  choose(m_cornerRelief.type, text(corner, "type"));
  length(m_cornerRelief.width, corner, "width");
  loadLimits();

  const QJsonObject given = m_rules.value(QStringLiteral("allowance")).toObject();
  const QString method = text(given, "type");
  choose(m_method, method);
  m_kFactor->setText(QString::number(given.value(QStringLiteral("k")).toDouble(0.44), 'g', 12));
  length(m_allowance, given, "allowance");
  length(m_deduction, given, "deduction");
  length(m_slitLength, given, "slit_length");
  length(m_slitGap, given, "gap");
  length(m_slitPitch, given, "pitch");
  length(m_slitWidth, given, "slit_width");
  m_equation->setText(method == QStringLiteral("equation") ? text(given, "expression")
                                                           : QStringLiteral("angle * (radius + 0.44 * thickness)"));
  if (method == QStringLiteral("crease_table")) {
    for (const QJsonValue& row : given.value(QStringLiteral("rows")).toArray()) {
      addCreaseRow(row.toObject());
    }
  } else {
    addCreaseRow({{QStringLiteral("thickness"), 4.0}, {QStringLiteral("deduction"), 4.0}});
  }
  if (method == QStringLiteral("bend_table")) {
    const QString preset = text(given, "preset");
    if (preset.isEmpty()) {
      m_ownTable = given;
      m_bendTable->addItem(QCoreApplication::translate("Choice", "Rows of These Rules"), kOwnRows);
      choose(m_bendTable, kOwnRows);
    } else {
      choose(m_bendTable, preset);
    }
  }
}

void SheetRulesForm::addCreaseRow(const QJsonObject& row) {
  const int index = m_creaseTable->rowCount();
  m_creaseTable->insertRow(index);
  const auto combo = [this](const QString& tip, const Options& options, const QString& value) {
    auto* box = new QComboBox(m_creaseTable);
    box->setToolTip(tip);
    fill(box, options);
    choose(box, value);
    return box;
  };
  const QString any = QStringLiteral("any");
  const bool measured = row.contains(QStringLiteral("allowance"));
  CreaseRow made;
  made.thickness = lengthBox(QStringLiteral("sheetRulesCreaseThickness"),
                             tr("The board's thickness; a fold takes the matching row of the nearest thickness"),
                             row.value(QStringLiteral("thickness")).toDouble());
  made.flute = combo(tr("The flute this row is for; Any: every flute"), Options{{any, QStringLiteral("Any")}} + flutes(),
                     row.value(QStringLiteral("flute")).toString(any));
  made.direction = combo(tr("For creases along the flutes, across them, or either"),
                         {{any, QStringLiteral("Any")},
                          {QStringLiteral("along"), QStringLiteral("Along the Flutes")},
                          {QStringLiteral("across"), QStringLiteral("Across the Flutes")}},
                         row.value(QStringLiteral("direction")).toString(any));
  made.side = combo(tr("For folds with the sheet's front inside the fold, outside it, or either"),
                    {{any, QStringLiteral("Either Side")},
                     {QStringLiteral("inner"), QStringLiteral("Inside the Fold")},
                     {QStringLiteral("outer"), QStringLiteral("Outside the Fold")}},
                    row.value(QStringLiteral("side")).toString(any));
  made.kind = combo(tr("Whether the value is a measured deduction or a flat length"),
                    {{QStringLiteral("deduction"), QStringLiteral("Deduction")},
                     {QStringLiteral("allowance"), QStringLiteral("Allowance")}},
                    measured ? QStringLiteral("allowance") : QStringLiteral("deduction"));
  made.value = lengthBox(
      QStringLiteral("sheetRulesCreaseValue"), tr("The measured deduction or flat length of a 90° crease"),
      row.value(measured ? QStringLiteral("allowance") : QStringLiteral("deduction")).toDouble(), true);
  auto* remove = new QToolButton(m_creaseTable);
  remove->setText(tr("Remove"));
  remove->setToolTip(tr("Removes this row"));
  // Once the click is over: the button goes with its row.
  connect(remove, &QToolButton::clicked, this, [this, thickness = made.thickness] {
    QTimer::singleShot(0, this, [this, thickness] { removeCreaseRow(thickness); });
  });
  int column = 0;
  for (QWidget* cell : std::initializer_list<QWidget*>{made.thickness, made.flute, made.direction, made.side, made.kind,
                                                       made.value, remove}) {
    m_creaseTable->setCellWidget(index, column++, cell);
  }
  m_creaseRows.append(made);
}

void SheetRulesForm::removeCreaseRow(const LengthBox* thickness) {
  const auto found = std::find_if(m_creaseRows.cbegin(), m_creaseRows.cend(),
                                  [thickness](const CreaseRow& row) { return row.thickness == thickness; });
  if (found == m_creaseRows.cend()) {
    return;
  }
  const int index = static_cast<int>(found - m_creaseRows.cbegin());
  m_creaseRows.removeAt(index);
  m_creaseTable->removeRow(index);
}

QJsonObject SheetRulesForm::bendTable() const {
  const QString table = chosen(m_bendTable);
  if (table == kOwnRows) {
    return m_ownTable;
  }
  return {{QStringLiteral("type"), QStringLiteral("bend_table")}, {QStringLiteral("preset"), table}};
}

void SheetRulesForm::showBendTable() {
  if (chosen(m_method) != QStringLiteral("bend_table") || !m_setup.bendTable) {
    return;
  }
  const QJsonObject answer = m_setup.bendTable(bendTable());
  const QString error = text(answer, "error");
  m_bendTableText->setText(
      error.isEmpty()
          ? tr("%n row(s). Values between rows are interpolated; a fold outside the table is refused.", nullptr,
               static_cast<int>(answer.value(QStringLiteral("rows")).toArray().size()))
          : error);
}

void SheetRulesForm::readBendTable() {
  const QString path = dialogOpenFileName(this, tr("Bend Table"), QString(), tr("CSV files (*.csv *.txt);;All files (*)"));
  if (path.isEmpty()) {
    return;
  }
  QFile file(path);
  if (!file.open(QIODevice::ReadOnly | QIODevice::Text)) {
    sheetWarning(this, tr("Bend Table"), tr("%1 could not be read.").arg(QDir::toNativeSeparators(path)));
    return;
  }
  const QJsonObject read =
      m_setup.bendTable ? m_setup.bendTable({{QStringLiteral("type"), QStringLiteral("bend_table")},
                                             {QStringLiteral("csv"), QString::fromUtf8(file.readAll())}})
                        : QJsonObject();
  const QString error = text(read, "error");
  if (!error.isEmpty()) {
    sheetWarning(this, tr("Bend Table"),
                 tr("%1 is no bend table: %2").arg(QFileInfo(path).fileName(), error));
    return;
  }
  // The rows themselves: the rules never need the file again.
  m_ownTable = {{QStringLiteral("type"), QStringLiteral("bend_table")},
                {QStringLiteral("values"), read.value(QStringLiteral("values"))},
                {QStringLiteral("rows"), read.value(QStringLiteral("rows"))}};
  if (m_bendTable->findData(kOwnRows) < 0) {
    m_bendTable->addItem(QCoreApplication::translate("Choice", "Rows of These Rules"), kOwnRows);
  }
  choose(m_bendTable, kOwnRows);
  showBendTable();
  qInfo().noquote() << QStringLiteral("Sheet rules library: bend table read from %1")
                           .arg(logname::file(QFileInfo(path).fileName()));
}

void SheetRulesForm::writeBendTable() {
  const QJsonObject answer = m_setup.bendTable ? m_setup.bendTable(bendTable()) : QJsonObject();
  const QString error = text(answer, "error");
  if (!error.isEmpty()) {
    sheetWarning(this, tr("Export Bend Table"), tr("Could not export the bend table: %1").arg(error));
    return;
  }
  const QString path = dialogSaveFileName(this, tr("Export Bend Table"), QStringLiteral("bend-table.csv"),
                                          tr("CSV files (*.csv)"));
  if (path.isEmpty()) {
    return;
  }
  QFile file(path);
  const QByteArray csv = text(answer, "csv").toUtf8();
  if (!file.open(QIODevice::WriteOnly | QIODevice::Truncate) || file.write(csv) != csv.size()) {
    sheetWarning(this, tr("Export Bend Table"),
                 tr("The bend table could not be written to %1.").arg(QDir::toNativeSeparators(path)));
  }
}

void SheetRulesForm::updateRows() {
  const QString method = chosen(m_method);
  const auto shown = [this, &method](QWidget* field, const char* wanted) {
    m_form->setRowVisible(field, method == QLatin1String(wanted));
  };
  shown(m_kFactor, "k_factor");
  shown(m_allowance, "bend_allowance");
  shown(m_deduction, "bend_deduction");
  shown(m_flute, "crease_table");
  shown(m_creases, "crease_table");
  shown(m_bendTableRow, "bend_table");
  shown(m_equation, "equation");
  for (QWidget* field : std::initializer_list<QWidget*>{m_slitLength, m_slitGap, m_slitPitch, m_slitWidth}) {
    shown(field, "kerf_bend");
  }
  // A Tear has no size; a saved Legacy Tear Slot's depth is not used.
  const QString relief = chosen(m_bendRelief.type);
  m_form->setRowVisible(m_bendRelief.width, relief != QStringLiteral("slit"));
  m_form->setRowVisible(m_bendRelief.depth, relief != QStringLiteral("slit") && relief != QStringLiteral("tear"));
  showBendTable();
}

QJsonObject SheetRulesForm::allowance() const {
  const QString method = chosen(m_method);
  QJsonObject out{{QStringLiteral("type"), method}};
  if (method == QStringLiteral("k_factor")) {
    // A number, else the text: the model refuses it in words.
    const auto k = parsePlainNumber(m_kFactor->text());
    out.insert(QStringLiteral("k"), k ? QJsonValue(*k) : QJsonValue(m_kFactor->text().trimmed()));
  } else if (method == QStringLiteral("bend_allowance")) {
    out.insert(QStringLiteral("allowance"), m_allowance->millimetres());
  } else if (method == QStringLiteral("bend_deduction")) {
    out.insert(QStringLiteral("deduction"), m_deduction->millimetres());
  } else if (method == QStringLiteral("bend_table")) {
    return bendTable();
  } else if (method == QStringLiteral("equation")) {
    out.insert(QStringLiteral("expression"), m_equation->text().trimmed());
  } else if (method == QStringLiteral("kerf_bend")) {
    out.insert(QStringLiteral("slit_length"), m_slitLength->millimetres());
    out.insert(QStringLiteral("gap"), m_slitGap->millimetres());
    out.insert(QStringLiteral("pitch"), m_slitPitch->millimetres());
    if (m_slitWidth->millimetres() > 0.0) {
      out.insert(QStringLiteral("slit_width"), m_slitWidth->millimetres());
    }
  } else if (method == QStringLiteral("crease_table")) {
    // What a crease table keeps beside its rows stays.
    const QJsonObject before = m_rules.value(QStringLiteral("allowance")).toObject();
    if (text(before, "type") == method) {
      out = before;
    }
    QJsonArray rows;
    for (const CreaseRow& row : m_creaseRows) {
      QJsonObject written{{QStringLiteral("thickness"), row.thickness->millimetres()},
                          {chosen(row.kind), row.value->millimetres()}};
      const std::initializer_list<std::pair<QString, const QComboBox*>> choices{
          {QStringLiteral("flute"), row.flute},
          {QStringLiteral("direction"), row.direction},
          {QStringLiteral("side"), row.side}};
      for (const auto& [field, box] : choices) {
        if (chosen(box) != QStringLiteral("any")) {
          written.insert(field, chosen(box));
        }
      }
      rows.append(written);
    }
    out.insert(QStringLiteral("rows"), rows);
  }
  return out;
}

QJsonObject SheetRulesForm::fields() const {
  QJsonObject rules = m_rules;
  const auto optional = [&rules](const QString& field, const QJsonValue& value, bool given) {
    if (given) {
      rules.insert(field, value);
    } else {
      rules.remove(field);
    }
  };
  rules.insert(QStringLiteral("thickness"), m_thickness->millimetres());
  rules.insert(QStringLiteral("bend_radius"), m_radius->millimetres());
  rules.insert(QStringLiteral("allowance"), allowance());
  rules.insert(QStringLiteral("reference_side"), chosen(m_side));
  optional(QStringLiteral("process"), chosen(m_process), chosen(m_process) != QStringLiteral("material"));
  optional(QStringLiteral("kerf"), m_kerf->millimetres(), m_kerf->millimetres() > 0.0);
  if (chosen(m_method) == QStringLiteral("crease_table")) {
    optional(QStringLiteral("flute"), chosen(m_flute), !chosen(m_flute).isEmpty());
  }
  QJsonObject bend = rules.value(QStringLiteral("bend_relief")).toObject();
  bend.insert(QStringLiteral("type"), chosen(m_bendRelief.type));
  bend.insert(QStringLiteral("width"), m_bendRelief.width->millimetres());
  bend.insert(QStringLiteral("depth"), m_bendRelief.depth->millimetres());
  rules.insert(QStringLiteral("bend_relief"), bend);
  // Its depth, which no corner relief is cut by, stays as it is.
  QJsonObject corner = rules.value(QStringLiteral("corner_relief")).toObject();
  corner.insert(QStringLiteral("type"), chosen(m_cornerRelief.type));
  corner.insert(QStringLiteral("width"), m_cornerRelief.width->millimetres());
  rules.insert(QStringLiteral("corner_relief"), corner);
  const QJsonObject manufacturing = limits();
  optional(QStringLiteral("manufacturing"), manufacturing, !manufacturing.isEmpty());

  const QString material = chosen(m_material);
  return {{QStringLiteral("name"), m_name->text().trimmed()},
          {QStringLiteral("category"), m_category->currentText().trimmed()},
          {QStringLiteral("material"),
           material.isEmpty()
               ? QJsonValue(QJsonValue::Null)
               : QJsonValue(QJsonObject{{QStringLiteral("id"), material},
                                        {QStringLiteral("name"), m_setup.materialNames.value(material, material)}})},
          {QStringLiteral("rules"), rules}};
}

void SheetRulesForm::commit() {
  const QString refusal = m_setup.save ? m_setup.save(fields()) : QString();
  if (refusal.isEmpty()) {
    accept();
    return;
  }
  // The form stays open with what was typed.
  m_message->setText(refusal);
  m_message->show();
  qDebug().noquote() << QStringLiteral("Sheet rules form refused: %1").arg(logname::text(refusal));
}

} // namespace mitcad
