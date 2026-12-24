// SPDX-License-Identifier: MIT
#include "PlotStyleTableDialog.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QCheckBox>
#include <QColor>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QDir>
#include <QFileInfo>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QInputDialog>
#include <QJsonArray>
#include <QLabel>
#include <QLineEdit>
#include <QListWidget>
#include <QPalette>
#include <QPushButton>
#include <QResizeEvent>
#include <QScreen>
#include <QScrollArea>
#include <QSignalBlocker>
#include <QSpinBox>
#include <QSplitter>
#include <QStyle>
#include <QVBoxLayout>
#include <QtLogging>

#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/FlowLayout.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../platform/MacDialogs.hpp"
#include "DraftLayerList.hpp"

namespace mitcad::drawings {
namespace {

// The dialog's width under which the styles stand above the settings.
constexpr int kStackedBelow = 520;

// The model's word for a setting that stays the object's own.
const QString kObject = QStringLiteral("object");
// The last choices of Color and Line weight, which ask for a value.
const QString kAsk = QStringLiteral("ask");

// The standard line weights, millimeters (core/drafting's
// DEFAULT_LINEWEIGHTS).
constexpr double kLineweights[] = {0.05, 0.09, 0.10, 0.13, 0.15, 0.18, 0.20, 0.25, 0.30, 0.35, 0.40, 0.45, 0.50,
                                   0.53, 0.60, 0.65, 0.70, 0.80, 0.90, 1.00, 1.06, 1.20, 1.40, 1.58, 2.00, 2.11};

struct Named {
  const char* value;
  const char* label;
};

const Named kLineEnds[] = {
    {"object", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Object's end style")},
    {"butt", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Butt")},
    {"square", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Square")},
    {"round", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Round")},
    {"diamond", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Diamond")}};

const Named kLineJoins[] = {
    {"object", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Object's join style")},
    {"miter", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Miter")},
    {"bevel", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Bevel")},
    {"round", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Round")},
    {"diamond", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Diamond")}};

const Named kFills[] = {
    {"object", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Object's fill style")},
    {"solid", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Solid")},
    {"checkerboard", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Checkerboard")},
    {"crosshatch", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Crosshatch")},
    {"diamonds", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Diamonds")},
    {"horizontal_bars", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Horizontal bars")},
    {"slant_left", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Slant left")},
    {"slant_right", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Slant right")},
    {"square_dots", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Square dots")},
    {"vertical_bars", QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Vertical bars")}};

// The fixed line types by their numbers.
const char* const kLinetypes[] = {
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Solid"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Dashed"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Dotted"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Dash dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Short dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Medium dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Long dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Short dash ×2"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Medium dash ×2"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Long dash ×2"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Medium dash long dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Medium dash short dash short dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Long dash short dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Long dash dot dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Long dash dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Medium dash dot short dash dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "Sparse dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO dash space"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO long dash dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO long dash double dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO long dash triple dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO long dash short dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO long dash double short dash"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO dash dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO double dash dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO dash double dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO double dash double dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO dash triple dot"),
    QT_TRANSLATE_NOOP("mitcad::drawings::PlotStyleTableDialog", "ISO double dash triple dot")};

// A setting's value for the log: the model's word or number.
QString logged(const QJsonValue& value) {
  return value.isDouble() ? QString::number(value.toDouble()) : value.toString();
}

QString lineweightText(double mm) {
  const double hundredths = mm * 100.0;
  if (std::abs(hundredths - std::round(hundredths)) < 1e-6) {
    return draftLineweightName(static_cast<int>(std::lround(hundredths)));
  }
  return PlotStyleTableDialog::tr("%1\u00a0mm").arg(QString::number(mm));
}

// A drop-down as wide as the form gives it, not as its longest choice.
void letNarrow(QComboBox* combo) {
  combo->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  combo->setMinimumContentsLength(12);
  combo->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
}

QPushButton* auxiliary(const char* name, const QString& label) {
  auto* button = new QPushButton(label);
  button->setObjectName(QString::fromLatin1(name));
  mac::auxiliaryButton(button);
  return button;
}

} // namespace

QStringList plotStyleLinetypeNames() {
  QStringList names;
  for (const char* name : kLinetypes) {
    names << PlotStyleTableDialog::tr(name);
  }
  return names;
}

PlotStyleTableDialog::PlotStyleTableDialog(PlotStyleHost host, const QString& table, QWidget* parent)
    : QDialog(parent), m_host(std::move(host)) {
  setObjectName(QStringLiteral("plotStyleTableDialog"));
  setWindowTitle(tr("Plot Style Tables"));
  auto* column = new QVBoxLayout(this);

  // The table edited, a new one, and what is said of it.
  auto* top = new QHBoxLayout;
  auto* tableLabel = new QLabel(tr("Plot style table"));
  m_tables = new QComboBox;
  m_tables->setObjectName(QStringLiteral("plotStyleTables"));
  m_tables->setToolTip(tr("The table edited: the drawing's own or one of MitCad's"));
  letNarrow(m_tables);
  tableLabel->setBuddy(m_tables);
  auto* create = auxiliary("plotStyleNewTable", tr("New Table…"));
  create->setToolTip(tr("Makes a plot style table in the drawing"));
  top->addWidget(tableLabel);
  top->addWidget(m_tables, 1);
  top->addWidget(create);
  column->addLayout(top);
  m_note = new QLabel(tr("One of MitCad's own tables. A change is kept in the drawing's copy of it."));
  m_note->setObjectName(QStringLiteral("plotStyleTableNote"));
  m_note->setWordWrap(true);
  setRoleStyleSheet(m_note, ColorRole::TextSecondary, QStringLiteral("color: %1;"));
  column->addWidget(m_note);
  auto* about = new QFormLayout;
  about->setRowWrapPolicy(QFormLayout::WrapLongRows);
  about->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  m_tableDescription = new QLineEdit;
  m_tableDescription->setObjectName(QStringLiteral("plotStyleTableDescription"));
  m_tableDescription->setToolTip(tr("What the table is for, kept in its file"));
  about->addRow(tr("Table description"), m_tableDescription);
  column->addLayout(about);

  // The styles left, the chosen one's settings right.
  m_split = new QSplitter(Qt::Horizontal);
  m_split->setObjectName(QStringLiteral("plotStyleSplit"));
  m_split->setChildrenCollapsible(false);
  m_split->addWidget(buildStyles());
  m_split->addWidget(buildSettings());
  m_split->setStretchFactor(0, 1);
  m_split->setStretchFactor(1, 2);
  column->addWidget(m_split, 1);

  // The message line takes no room while it is empty.
  m_message = new QLabel;
  m_message->setObjectName(QStringLiteral("plotStyleMessage"));
  m_message->setWordWrap(true);
  m_message->hide();
  column->addWidget(m_message);

  auto* buttons = new QDialogButtonBox;
  m_save = buttons->addButton(tr("Save As…"), QDialogButtonBox::ActionRole);
  m_save->setObjectName(QStringLiteral("plotStyleSaveAs"));
  m_save->setToolTip(tr("Writes the table as a file that other drawings and programs read"));
  auto* close = new QPushButton(tr("Close"));
  close->setObjectName(QStringLiteral("plotStyleClose"));
  buttons->addButton(close, QDialogButtonBox::RejectRole);
  mac::styleDialogButtons(buttons, close);
  column->addWidget(buttons);

  connect(m_tables, &QComboBox::activated, this, [this](int index) {
    const QString chosen = m_tables->itemData(index).toString();
    commitTyped();
    m_row = 0;
    showMessage(QString(), false);
    load(chosen);
  });
  connect(create, &QPushButton::clicked, this, &PlotStyleTableDialog::newTable);
  connect(m_tableDescription, &QLineEdit::editingFinished, this, &PlotStyleTableDialog::commitTyped);
  connect(m_save, &QPushButton::clicked, this, &PlotStyleTableDialog::saveAs);
  connect(close, &QPushButton::clicked, this, &QDialog::reject);

  QSize size(uiRoomSize(700), uiRoomSize(560));
  if (const QScreen* on = parent != nullptr ? parent->screen() : screen()) {
    // Within the screen, with room for the window's frame.
    size = size.boundedTo(on->availableGeometry().size() - QSize(24, 64));
  }
  resize(size);
  m_row = 0;
  load(table);
  m_styles->setFocus(Qt::OtherFocusReason);
}

QWidget* PlotStyleTableDialog::buildStyles() {
  auto* side = new QWidget;
  auto* column = new QVBoxLayout(side);
  column->setContentsMargins(0, 0, 0, 0);
  m_styles = new QListWidget;
  m_styles->setObjectName(QStringLiteral("plotStyleList"));
  m_styles->setAccessibleName(tr("Plot styles"));
  m_styles->setToolTip(tr("The table's plot styles; the chosen one's settings are shown beside"));
  m_styles->setMinimumSize(uiRoomSize(120), uiRoomSize(96));
  m_styles->setUniformItemSizes(true);
  column->addWidget(m_styles, 1);
  auto* tools = new QWidget;
  auto* flow = new FlowLayout(tools, 8);
  flow->setContentsMargins(0, 0, 0, 0);
  m_add = auxiliary("plotStyleAdd", tr("Add Style…"));
  m_rename = auxiliary("plotStyleRename", tr("Rename…"));
  m_delete = auxiliary("plotStyleDelete", tr("Delete Style"));
  flow->addWidget(m_add);
  flow->addWidget(m_rename);
  flow->addWidget(m_delete);
  column->addWidget(tools);
  connect(m_styles, &QListWidget::currentRowChanged, this, [this](int row) {
    if (m_loading || row < 0 || row == m_row) {
      return;
    }
    // A value typed for the style left goes to that one; the list stays on
    // the row chosen meanwhile.
    m_leaving = true;
    const bool taken = commitTyped();
    m_leaving = false;
    if (taken) {
      showMessage(QString(), false);
    }
    m_row = row;
    showStyle();
  });
  connect(m_add, &QPushButton::clicked, this, &PlotStyleTableDialog::askNewStyle);
  connect(m_rename, &QPushButton::clicked, this, &PlotStyleTableDialog::askStyleName);
  connect(m_delete, &QPushButton::clicked, this, &PlotStyleTableDialog::deleteStyle);
  return side;
}

QComboBox* PlotStyleTableDialog::choice(QFormLayout* form, const QString& name, const QString& label,
                                        const QString& key, const QString& tip) {
  auto* combo = new QComboBox;
  combo->setObjectName(name);
  combo->setToolTip(tip);
  letNarrow(combo);
  form->addRow(label, combo);
  if (!key.isEmpty()) {
    connect(combo, &QComboBox::activated, this, [this, combo, key](int index) {
      setValue(key, QJsonValue::fromVariant(combo->itemData(index)));
    });
  }
  return combo;
}

QCheckBox* PlotStyleTableDialog::check(QFormLayout* form, const QString& name, const QString& label,
                                       const QString& key, const QString& tip) {
  auto* box = new QCheckBox(label);
  box->setObjectName(name);
  box->setToolTip(tip);
  form->addRow(box);
  connect(box, &QCheckBox::clicked, this, [this, key](bool on) { setValue(key, on); });
  return box;
}

QSpinBox* PlotStyleTableDialog::number(QFormLayout* form, const QString& name, const QString& label,
                                       const QString& tip, int most) {
  auto* box = new QSpinBox;
  box->setObjectName(name);
  box->setToolTip(tip);
  box->setRange(0, most);
  form->addRow(label, box);
  // Taken by Enter or on leaving the field: one undo step for a value,
  // however many keys or arrow steps it took.
  connect(box, &QSpinBox::editingFinished, this, &PlotStyleTableDialog::commitTyped);
  return box;
}

QWidget* PlotStyleTableDialog::buildSettings() {
  auto* area = new QScrollArea;
  area->setObjectName(QStringLiteral("plotStyleSettings"));
  area->setWidgetResizable(true);
  area->setFrameShape(QFrame::NoFrame);
  area->setHorizontalScrollBarPolicy(Qt::ScrollBarAlwaysOff);
  auto* page = new QWidget;
  auto* form = new QFormLayout(page);
  form->setRowWrapPolicy(QFormLayout::WrapLongRows);
  form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);

  m_description = new QLineEdit;
  m_description->setObjectName(QStringLiteral("plotStyleDescription"));
  m_description->setToolTip(tr("What the style is for"));
  form->addRow(tr("Description"), m_description);
  connect(m_description, &QLineEdit::editingFinished, this, &PlotStyleTableDialog::commitTyped);

  m_color = choice(form, QStringLiteral("plotStyleColor"), tr("Color"), QString(),
                   tr("The color objects plot in, or each object's own"));
  connect(m_color, &QComboBox::activated, this, &PlotStyleTableDialog::chooseColor);
  m_dither = check(form, QStringLiteral("plotStyleDither"), tr("Dither"), QStringLiteral("dither"),
                   tr("Lets the plotter mix dots for a color it does not have"));
  m_grayscale = check(form, QStringLiteral("plotStyleGrayscale"), tr("Convert to grayscale"),
                      QStringLiteral("grayscale"), tr("Plots the color as a gray of the same lightness"));
  m_pen = number(form, QStringLiteral("plotStylePen"), tr("Pen"), tr("The pen of a pen plotter"), 32);
  m_pen->setSpecialValueText(tr("Automatic"));
  m_virtualPen = number(form, QStringLiteral("plotStyleVirtualPen"), tr("Virtual pen"),
                        tr("The pen number for a plotter that has no pens"), 255);
  m_virtualPen->setSpecialValueText(tr("Automatic"));
  m_screening = number(form, QStringLiteral("plotStyleScreening"), tr("Screening"),
                       tr("How much ink the color gets: 100\u00a0% is full, 0\u00a0% plots nothing"), 100);
  m_screening->setSuffix(QStringLiteral("\u00a0%"));

  m_linetype = choice(form, QStringLiteral("plotStyleLinetype"), tr("Line type"), QStringLiteral("linetype"),
                      tr("The line type objects plot with, or each object's own"));
  m_linetype->addItem(tr("Object's line type"), kObject);
  const QStringList linetypes = plotStyleLinetypeNames();
  for (int i = 0; i < linetypes.size(); ++i) {
    m_linetype->addItem(linetypes.at(i), i);
  }
  m_adaptive = check(form, QStringLiteral("plotStyleAdaptive"), tr("Fit pattern to line"),
                     QStringLiteral("adaptive"), tr("Adjusts the line type so that a line ends in a whole dash"));
  m_lineweight = choice(form, QStringLiteral("plotStyleLineweight"), tr("Line weight"), QString(),
                        tr("The width lines plot with, or each object's own"));
  connect(m_lineweight, &QComboBox::activated, this, &PlotStyleTableDialog::chooseLineweight);

  m_lineEnd = choice(form, QStringLiteral("plotStyleLineEnd"), tr("Line end style"), QStringLiteral("line_end"),
                     tr("How the ends of open lines are drawn"));
  for (const Named& end : kLineEnds) {
    m_lineEnd->addItem(tr(end.label), QString::fromLatin1(end.value));
  }
  m_lineJoin = choice(form, QStringLiteral("plotStyleLineJoin"), tr("Line join style"), QStringLiteral("line_join"),
                      tr("How the corners between a line's segments are drawn"));
  for (const Named& join : kLineJoins) {
    m_lineJoin->addItem(tr(join.label), QString::fromLatin1(join.value));
  }
  m_fill = choice(form, QStringLiteral("plotStyleFill"), tr("Fill style"), QStringLiteral("fill"),
                  tr("How filled areas are drawn"));
  for (const Named& fill : kFills) {
    m_fill->addItem(tr(fill.label), QString::fromLatin1(fill.value));
  }
  area->setWidget(page);
  area->setMinimumSize(uiRoomSize(240), uiRoomSize(120));
  return area;
}

void PlotStyleTableDialog::load(const QString& table) {
  QJsonObject setup = m_host.setup(QString());
  const QJsonArray tables = setup.value(QStringLiteral("tables")).toArray();
  m_colorDrawing = setup.value(QStringLiteral("color_dependent")).toBool(true);
  // The table asked for, else the first one.
  QJsonObject found;
  for (const QJsonValue& value : tables) {
    const QJsonObject entry = value.toObject();
    if (found.isEmpty() ||
        entry.value(QStringLiteral("name")).toString().compare(table, Qt::CaseInsensitive) == 0) {
      found = entry;
    }
  }
  m_name = found.value(QStringLiteral("name")).toString();
  m_builtin = found.value(QStringLiteral("builtin")).toBool();
  m_table = m_name.isEmpty() ? QJsonObject() : m_host.setup(m_name).value(QStringLiteral("table")).toObject();
  const int styles = static_cast<int>(m_table.value(QStringLiteral("styles")).toArray().size());
  m_row = std::clamp(m_row, 0, std::max(0, styles - 1));

  m_loading = true;
  m_tables->clear();
  for (const QJsonValue& value : tables) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    m_tables->addItem(name, name);
  }
  m_tables->setCurrentIndex(m_tables->findData(m_name));
  m_note->setVisible(m_builtin);
  m_tableDescription->setText(m_table.value(QStringLiteral("description")).toString());
  m_loading = false;

  showStyles();
  showStyle();
  const bool named = m_table.value(QStringLiteral("kind")).toString() == QStringLiteral("named");
  const QString line = QStringLiteral("Plot style table shown: %1, %2, %3 style(s), %4")
                           .arg(m_name, named ? QStringLiteral("named") : QStringLiteral("color"))
                           .arg(styles)
                           .arg(m_builtin ? QStringLiteral("MitCad's") : QStringLiteral("the drawing's"));
  if (line != m_loggedTable) {
    m_loggedTable = line;
    qInfo().noquote() << line;
  }
}

void PlotStyleTableDialog::showStyles() {
  const bool named = m_table.value(QStringLiteral("kind")).toString() == QStringLiteral("named");
  const QJsonArray styles = m_table.value(QStringLiteral("styles")).toArray();
  // The rows are made again only when they differ: a value taken as a click
  // leaves its field must not move the row under the pointer.
  QStringList listed{named ? QStringLiteral("named") : QStringLiteral("color")};
  for (const QJsonValue& value : styles) {
    listed << value.toObject().value(QStringLiteral("name")).toString();
  }
  m_loading = true;
  if (listed != m_listed) {
    m_listed = listed;
    m_styles->clear();
    const int side = style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, m_styles);
    const QColor edge = palette().color(QPalette::Text);
    for (int i = 0; i < styles.size(); ++i) {
      const QJsonObject entry = styles.at(i).toObject();
      auto* item = new QListWidgetItem;
      if (named) {
        item->setText(entry.value(QStringLiteral("name")).toString());
      } else {
        // The colors with a name of their own are named beside the number.
        const int index = i + 1;
        item->setText(index <= 8 ? tr("Color %1 (%2)").arg(index).arg(draftColorName(index))
                                 : tr("Color %1").arg(index));
        item->setIcon(draftSwatch(entry.value(QStringLiteral("index_rgb")).toString(), side, edge));
      }
      m_styles->addItem(item);
    }
  }
  if (!m_leaving) {
    m_styles->setCurrentRow(styles.isEmpty() ? -1 : m_row);
  }
  m_loading = false;
}

QJsonObject PlotStyleTableDialog::chosenStyle() const {
  return m_table.value(QStringLiteral("styles")).toArray().at(m_row).toObject();
}

QJsonValue PlotStyleTableDialog::styleKey() const {
  // A color-dependent table's by its color, a named table's by name.
  if (m_table.value(QStringLiteral("kind")).toString() == QStringLiteral("color")) {
    return m_row + 1;
  }
  return chosenStyle().value(QStringLiteral("name"));
}

void PlotStyleTableDialog::fillColors(const QString& color) {
  m_color->clear();
  const int side = style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, m_color);
  const QColor edge = palette().color(QPalette::Text);
  m_color->addItem(tr("Object's color"), kObject);
  const QString black = QStringLiteral("#000000");
  m_color->addItem(draftSwatch(black, side, edge), tr("Black"), black);
  // The index colors 1 to 8, as the drafting's Color choices name them.
  static const char* const kNamed[] = {"#ff0000", "#ffff00", "#00ff00", "#00ffff",
                                       "#0000ff", "#ff00ff", "#ffffff", "#808080"};
  int index = 1;
  for (const char* rgb : kNamed) {
    const QString value = QString::fromLatin1(rgb);
    m_color->addItem(draftSwatch(value, side, edge), draftColorName(index), value);
    ++index;
  }
  if (!color.isEmpty() && m_color->findData(color) < 0) {
    m_color->addItem(draftSwatch(color, side, edge), color, color);
  }
  m_color->addItem(tr("True Color…"), kAsk);
  m_color->setCurrentIndex(m_color->findData(color));
}

void PlotStyleTableDialog::fillLineweights(const QJsonValue& weight) {
  m_lineweight->clear();
  m_lineweight->addItem(tr("Object's line weight"), kObject);
  int current = weight.isDouble() ? -1 : 0;
  const double own = weight.toDouble();
  const auto add = [this, &current, &weight, own](double mm) {
    m_lineweight->addItem(lineweightText(mm), mm);
    if (weight.isDouble() && std::abs(mm - own) < 1e-6) {
      current = m_lineweight->count() - 1;
    }
  };
  for (const double mm : kLineweights) {
    add(mm);
  }
  if (current < 0) {
    add(own);
  }
  m_lineweight->addItem(tr("Other Line Weight…"), kAsk);
  m_lineweight->setCurrentIndex(current);
}

void PlotStyleTableDialog::showStyle() {
  const QJsonObject shown = chosenStyle();
  const bool any = !shown.isEmpty();
  m_loading = true;
  const auto value = [&shown](const char* key) { return shown.value(QLatin1String(key)); };
  m_description->setText(value("description").toString());
  fillColors(value("color").toString());
  m_dither->setChecked(value("dither").toBool());
  m_grayscale->setChecked(value("grayscale").toBool());
  m_pen->setValue(value("pen").toInt());
  m_virtualPen->setValue(value("virtual_pen").toInt());
  m_screening->setValue(value("screening").toInt(100));
  const QJsonValue linetype = value("linetype");
  m_linetype->setCurrentIndex(
      m_linetype->findData(linetype.isDouble() ? QVariant(linetype.toInt()) : QVariant(linetype.toString())));
  m_adaptive->setChecked(value("adaptive").toBool());
  fillLineweights(value("lineweight"));
  m_lineEnd->setCurrentIndex(m_lineEnd->findData(value("line_end").toString()));
  m_lineJoin->setCurrentIndex(m_lineJoin->findData(value("line_join").toString()));
  m_fill->setCurrentIndex(m_fill->findData(value("fill").toString()));
  m_loading = false;

  // Which of the styles' tools the table and the chosen style take, and why
  // not.
  const bool named = m_table.value(QStringLiteral("kind")).toString() == QStringLiteral("named");
  const QString fixed = tr("A color-dependent table has one style for each color");
  const QString normal = tr("Every named table keeps its Normal style");
  m_add->setEnabled(named);
  m_add->setToolTip(named ? tr("Adds a plot style that keeps each object as it is") : fixed);
  m_rename->setEnabled(named && m_row > 0);
  m_rename->setToolTip(!named ? fixed : m_row > 0 ? tr("Gives the chosen plot style another name") : normal);
  m_delete->setEnabled(named && m_row > 0);
  m_delete->setToolTip(!named ? fixed : m_row > 0 ? tr("Takes the chosen plot style out of the table") : normal);
  m_split->widget(1)->setEnabled(any);
  m_tableDescription->setEnabled(any);
  m_save->setEnabled(any);

  if (!any) {
    return;
  }
  const QString line =
      QStringLiteral("Plot style shown: %1: color %2, screening %3, line type %4, line weight %5, end %6, join %7, "
                     "fill %8")
          .arg(value("name").toString(), logged(value("color")), logged(value("screening")),
               logged(value("linetype")), logged(value("lineweight")), logged(value("line_end")),
               logged(value("line_join")), logged(value("fill")));
  if (line != m_loggedStyle) {
    m_loggedStyle = line;
    qInfo().noquote() << line;
  }
}

bool PlotStyleTableDialog::edit(const QJsonObject& change) {
  if (m_running || m_name.isEmpty()) {
    return false;
  }
  m_running = true;
  QJsonObject result;
  QString error;
  const bool ok = m_host.run({{QStringLiteral("table"), m_name}, {QStringLiteral("edit"), change}}, &result, &error);
  m_running = false;
  showMessage(ok ? QString() : error, true);
  // The table as it is now, changed or not.
  load(m_name);
  return ok;
}

void PlotStyleTableDialog::setValue(const QString& key, const QJsonValue& value) {
  // A value typed in a field and not taken yet goes first.
  if (m_loading || !commitTyped()) {
    showStyle();
    return;
  }
  // The same choice again changes nothing: no undo step.
  const QJsonValue before = chosenStyle().value(key);
  const bool same = (before.isDouble() && value.isDouble()) ? before.toDouble() == value.toDouble() : before == value;
  if (same) {
    return;
  }
  edit({{QStringLiteral("styles"),
         QJsonArray{QJsonObject{{QStringLiteral("style"), styleKey()}, {key, value}}}}});
}

bool PlotStyleTableDialog::commitTyped() {
  if (m_loading || m_running || m_table.isEmpty()) {
    return true;
  }
  QJsonObject change;
  if (m_tableDescription->text() != m_table.value(QStringLiteral("description")).toString()) {
    change.insert(QStringLiteral("description"), m_tableDescription->text());
  }
  const QJsonObject shown = chosenStyle();
  QJsonObject typed;
  if (!shown.isEmpty()) {
    if (m_description->text() != shown.value(QStringLiteral("description")).toString()) {
      typed.insert(QStringLiteral("description"), m_description->text());
    }
    const auto take = [&shown, &typed](QSpinBox* box, const char* key) {
      box->interpretText();
      if (box->value() != shown.value(QLatin1String(key)).toInt()) {
        typed.insert(QLatin1String(key), box->value());
      }
    };
    take(m_pen, "pen");
    take(m_virtualPen, "virtual_pen");
    take(m_screening, "screening");
  }
  if (!typed.isEmpty()) {
    typed.insert(QStringLiteral("style"), styleKey());
    change.insert(QStringLiteral("styles"), QJsonArray{typed});
  }
  return change.isEmpty() || edit(change);
}

void PlotStyleTableDialog::chooseColor(int index) {
  QString color = m_color->itemData(index).toString();
  if (color == kAsk) {
    const QColor before(chosenStyle().value(QStringLiteral("color")).toString());
    const QColor chosen = dialogColor(before.isValid() ? before : QColor(Qt::black), this, tr("True Color"));
    if (!chosen.isValid()) {
      showStyle();
      return;
    }
    color = chosen.name();
  }
  setValue(QStringLiteral("color"), color);
}

void PlotStyleTableDialog::chooseLineweight(int index) {
  QVariant weight = m_lineweight->itemData(index);
  if (weight.toString() == kAsk) {
    const double before = chosenStyle().value(QStringLiteral("lineweight")).toDouble(0.25);
    bool ok = false;
    const double chosen =
        QInputDialog::getDouble(this, tr("Line Weight"), tr("Line weight (mm):"), before, 0.01, 10.0, 2, &ok);
    if (!ok) {
      showStyle();
      return;
    }
    weight = chosen;
  }
  setValue(QStringLiteral("lineweight"), QJsonValue::fromVariant(weight));
}

bool PlotStyleTableDialog::createTable(const QString& name, const QString& kind, QString* error) {
  if (m_running) {
    return false;
  }
  m_running = true;
  QJsonObject result;
  const bool ok = m_host.run({{QStringLiteral("create"), QJsonObject{{QStringLiteral("name"), name},
                                                                     {QStringLiteral("kind"), kind}}}},
                             &result, error);
  m_running = false;
  if (!ok) {
    return false;
  }
  showMessage(QString(), false);
  m_row = 0;
  // Its file name as the model wrote it, with its extension.
  load(result.value(QStringLiteral("created")).toObject().value(QStringLiteral("name")).toString());
  return true;
}

void PlotStyleTableDialog::newTable() {
  if (!commitTyped()) {
    return;
  }
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("plotStyleNewTableDialog"));
  dialog.setWindowTitle(tr("New Plot Style Table"));
  auto* column = new QVBoxLayout(&dialog);
  auto* form = new QFormLayout;
  form->setFieldGrowthPolicy(QFormLayout::AllNonFixedFieldsGrow);
  auto* name = new QLineEdit;
  name->setObjectName(QStringLiteral("plotStyleNewTableName"));
  name->setToolTip(tr("The table's file name; its ending is added"));
  form->addRow(tr("Name"), name);
  auto* kind = new QComboBox;
  kind->setObjectName(QStringLiteral("plotStyleNewTableKind"));
  kind->setToolTip(tr("Whether objects take a style by their color or by the style's name"));
  kind->addItem(tr("Color-dependent (.ctb)"), QStringLiteral("color"));
  kind->addItem(tr("Named (.stb)"), QStringLiteral("named"));
  // The kind the drawing plots with.
  kind->setCurrentIndex(m_colorDrawing ? 0 : 1);
  form->addRow(tr("Plot styles"), kind);
  column->addLayout(form);
  auto* problem = new QLabel;
  problem->setObjectName(QStringLiteral("plotStyleNewTableMessage"));
  problem->setWordWrap(true);
  setErrorStyleSheet(problem);
  problem->hide();
  column->addWidget(problem);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Cancel);
  QPushButton* create = buttons->addButton(tr("Create"), QDialogButtonBox::AcceptRole);
  create->setObjectName(QStringLiteral("plotStyleNewTableCreate"));
  create->setEnabled(false);
  mac::styleDialogButtons(buttons, create, true);
  column->addWidget(buttons);
  connect(name, &QLineEdit::textChanged, &dialog,
          [create](const QString& text) { create->setEnabled(!text.trimmed().isEmpty()); });
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  connect(buttons, &QDialogButtonBox::accepted, &dialog, [this, &dialog, name, kind, problem] {
    QString error;
    if (createTable(name->text().trimmed(), kind->currentData().toString(), &error)) {
      dialog.accept();
      return;
    }
    problem->setText(error);
    problem->setVisible(!error.isEmpty());
  });
  prepareModal(&dialog);
  execDialog(&dialog);
}

bool PlotStyleTableDialog::addStyle(const QString& name) {
  if (!edit({{QStringLiteral("add"), QJsonArray{name}}})) {
    return false;
  }
  // The new style is the table's last: chosen, to be set next.
  m_styles->setCurrentRow(m_styles->count() - 1);
  return true;
}

bool PlotStyleTableDialog::renameStyle(const QString& name) {
  const QString before = chosenStyle().value(QStringLiteral("name")).toString();
  if (name.trimmed() == before) {
    return true;
  }
  return edit({{QStringLiteral("rename"),
                QJsonArray{QJsonObject{{QStringLiteral("from"), before}, {QStringLiteral("to"), name}}}}});
}

void PlotStyleTableDialog::askNewStyle() {
  if (!commitTyped()) {
    return;
  }
  bool ok = false;
  const QString name = dialogText(this, tr("Add Style"), tr("Name:"), QString(), &ok);
  if (ok) {
    addStyle(name);
  }
}

void PlotStyleTableDialog::askStyleName() {
  if (!commitTyped()) {
    return;
  }
  bool ok = false;
  const QString name = dialogText(this, tr("Rename Style"), tr("Name:"),
                                  chosenStyle().value(QStringLiteral("name")).toString(), &ok);
  if (ok) {
    renameStyle(name);
  }
}

void PlotStyleTableDialog::deleteStyle() {
  // Undo brings it back: not asked.
  if (commitTyped()) {
    edit({{QStringLiteral("delete"), QJsonArray{chosenStyle().value(QStringLiteral("name"))}}});
  }
}

void PlotStyleTableDialog::saveAs() {
  if (!commitTyped() || m_running) {
    return;
  }
  const bool named = m_table.value(QStringLiteral("kind")).toString() == QStringLiteral("named");
  const QString ending = named ? QStringLiteral(".stb") : QStringLiteral(".ctb");
  const QString suggested = QDir(dialogStartFolder(DialogGroup::Export, QDir::homePath())).filePath(m_name);
  QString path = dialogSaveFileName(this, tr("Save Plot Style Table"), suggested,
                                    named ? tr("Named plot style table (*.stb)")
                                          : tr("Color-dependent plot style table (*.ctb)"));
  if (path.isEmpty()) {
    return;
  }
  if (!path.endsWith(ending, Qt::CaseInsensitive)) {
    // The file dialog asked about the name typed, not about this one.
    path += ending;
    if (QFileInfo::exists(path) &&
        sheetQuestion(this, tr("Save Plot Style Table"),
                      tr("There is already a file %1. Replace it?").arg(QFileInfo(path).fileName()),
                      QMessageBox::Yes | QMessageBox::No, QMessageBox::No) != QMessageBox::Yes) {
      return;
    }
  }
  rememberDialogFolder(DialogGroup::Export, path);
  m_running = true;
  QJsonObject result;
  QString error;
  const bool ok = m_host.run({{QStringLiteral("table"), m_name}, {QStringLiteral("save"), path}}, &result, &error);
  m_running = false;
  if (!ok) {
    showMessage(error, true);
    return;
  }
  qInfo().noquote() << QStringLiteral("Plot style table saved: %1").arg(path);
  showMessage(tr("Saved %1.").arg(QDir::toNativeSeparators(path)), false);
}

void PlotStyleTableDialog::showMessage(const QString& text, bool error) {
  m_message->setText(text);
  if (error) {
    setErrorStyleSheet(m_message);
  } else {
    setRoleStyleSheet(m_message, ColorRole::SuccessText, QStringLiteral("color: %1;"));
  }
  m_message->setVisible(!text.isEmpty());
}

void PlotStyleTableDialog::done(int result) {
  // A refused value keeps the dialog open once, its reason shown; the field
  // shows the table's value again, so that the next Close closes.
  if (!m_running && !commitTyped()) {
    return;
  }
  QDialog::done(result);
}

void PlotStyleTableDialog::resizeEvent(QResizeEvent* event) {
  QDialog::resizeEvent(event);
  const Qt::Orientation wanted = event->size().width() < uiRoomSize(kStackedBelow) ? Qt::Vertical : Qt::Horizontal;
  if (m_split != nullptr && m_split->orientation() != wanted) {
    m_split->setOrientation(wanted);
  }
}

} // namespace mitcad::drawings
