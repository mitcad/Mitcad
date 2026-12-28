// SPDX-License-Identifier: MIT
// Plot to the system's printer (mitcad#4756, app/COMMANDS.md "2D drafting:
// plot to the system's printer"): Plot typed on the command line asks for
// the printer with its sheets (plotRequested; the main window prints them,
// printing/MainWindowDraftPlot.cpp), and the sheets of a print or a plot
// written as their SVG files with each sheet's plot settings: whether it is
// fitted to its paper and the plot style table it is plotted with
// (`drafting_plot_setup`, mitcad#4749).
//
// Page setup in the sheet's panel (mitcad#5225, app/COMMANDS.md "2D
// drafting: page setup and plot styles"): the sheet's plot settings as
// rows of the panel after Template, each change one model command. Plot
// Style Table's Edit… and the Drawing tab's Plot Style Tables… open the Plot
// Style Table editor (mitcad#5328, PlotStyleTableDialog.hpp).
#include "DrawingWorkspace.hpp"

#include <algorithm>

#include <QCheckBox>
#include <QComboBox>
#include <QDebug>
#include <QDir>
#include <QFormLayout>
#include <QHash>
#include <QIcon>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QScrollBar>
#include <QSignalBlocker>
#include <QStringList>
#include <QRect>
#include <QStyle>
#include <QStyleOption>
#include <QToolButton>
#include <QVBoxLayout>
#include <QVariant>

#include "../browser/DocumentHost.hpp"
#include "../framework/DialogFolders.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"
#include "DrawingSheetView.hpp"
#include "PlotStyleTableDialog.hpp"

namespace mitcad::drawings {

void DrawingWorkspace::takeDraftPlot(const QJsonObject& response) {
  const QJsonValue plot = response.value(QStringLiteral("plot"));
  if (!plot.isObject()) {
    return;
  }
  QList<int> sheets;
  QStringList numbers;
  for (const QJsonValue& sheet : plot.toObject().value(QStringLiteral("sheets")).toArray()) {
    sheets << sheet.toInt();
    numbers << QString::number(sheet.toInt() + 1);
  }
  qDebug().noquote() << QStringLiteral("Drafting plot asked: %1, sheets %2")
                            .arg(plot.toObject().value(QStringLiteral("scope")).toString(),
                                 numbers.isEmpty() ? QStringLiteral("none") : numbers.join(QStringLiteral(", ")));
  if (sheets.isEmpty()) {
    setStatus(tr("The drawing has no sheet to plot: add a sheet first."), true);
    return;
  }
  emit plotRequested(sheets);
}

QVector<DrawingWorkspace::PrintSheet> DrawingWorkspace::writePrintSheets(const QString& folder,
                                                                         const QList<int>& sheets, QString& error,
                                                                         QStringList* warnings) {
  // Each sheet's plot settings: fitted to its paper or not, its plot style
  // table (the defaults for a sheet without 2D drafting).
  QHash<int, QJsonObject> settings;
  const QJsonObject setup = draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_plot_setup")},
                                                      {QStringLiteral("drawing"), m_drawing}});
  for (const QJsonValue& entry : setup.value(QStringLiteral("sheets")).toArray()) {
    const QJsonObject sheet = entry.toObject();
    settings.insert(sheet.value(QStringLiteral("sheet")).toInt(), sheet.value(QStringLiteral("settings")).toObject());
  }
  const QString title = m_title ? m_title() : QString();
  // One export_drawing: every sheet (one file each, the second sheet.svg's
  // sheet-2.svg, …) or one sheet (`sheet`).
  const auto write = [&](const QString& path, int sheet, QStringList& files) {
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("export_drawing")},
                        {QStringLiteral("path"), path},
                        {QStringLiteral("drawing"), m_drawing}};
    if (sheet >= 0) {
      command.insert(QStringLiteral("sheet"), sheet);
    }
    if (!title.isEmpty()) {
      command.insert(QStringLiteral("title"), title);
    }
    QJsonObject result;
    if (!m_host.runModelCommand(command, &result)) {
      error = mitcad::modelMessage(m_host.lastError());
      return false;
    }
    for (const QJsonValue& file : result.value(QStringLiteral("files")).toArray()) {
      files << file.toString();
    }
    if (files.isEmpty()) {
      files << path;
    }
    if (warnings != nullptr) {
      // Only what the sheets' plot settings could not do (a plot style
      // table not in the drawing): the drawing's own warnings (an
      // annotation's reference gone) its sheet says already, in words
      // (mitcad#5618).
      for (const QJsonValue& warning : result.value(QStringLiteral("plot_warnings")).toArray()) {
        // In plain words, in the interface language.
        const QString told = mitcad::modelMessage(userText(warning.toString()));
        if (!told.isEmpty() && !warnings->contains(told)) {
          *warnings << told;
        }
      }
    }
    return true;
  };
  QVector<PrintSheet> out;
  const auto add = [&](int sheet, const QString& file) {
    const QJsonObject of = settings.value(sheet);
    PrintSheet written;
    written.sheet = sheet;
    written.file = file;
    written.fit = of.value(QStringLiteral("fit")).toBool(false);
    const QString table = of.value(QStringLiteral("style_table")).toString().trimmed();
    if (of.value(QStringLiteral("plot_styles")).toBool(true) && !table.isEmpty()) {
      written.styleTable = table;
    }
    out << written;
  };
  if (sheets.isEmpty()) {
    QStringList files;
    if (!write(QDir(folder).filePath(QStringLiteral("sheet.svg")), -1, files)) {
      return {};
    }
    for (int i = 0; i < files.size(); ++i) {
      add(i, files.at(i));
    }
    return out;
  }
  for (const int sheet : sheets) {
    QStringList files;
    if (!write(QDir(folder).filePath(QStringLiteral("sheet-%1.svg").arg(sheet + 1)), sheet, files)) {
      return {};
    }
    add(sheet, files.first());
  }
  return out;
}

QStringList DrawingWorkspace::sheetPlotStyleNames() const {
  const QJsonObject setup = draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_plot_setup")},
                                                      {QStringLiteral("drawing"), m_drawing},
                                                      {QStringLiteral("sheet"), m_sheet}});
  if (setup.isEmpty() || setup.value(QStringLiteral("color_dependent")).toBool(true)) {
    return {};
  }
  QStringList names;
  const auto add = [&names](const QString& name) {
    if (!name.isEmpty() && !names.contains(name, Qt::CaseInsensitive)) {
      names << name;
    }
  };
  // The sheet's named table's styles, Normal first, in the table's order.
  const QString table = setup.value(QStringLiteral("sheets"))
                            .toArray()
                            .at(0)
                            .toObject()
                            .value(QStringLiteral("settings"))
                            .toObject()
                            .value(QStringLiteral("style_table"))
                            .toString();
  if (!table.isEmpty()) {
    const QJsonObject whole = draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_plot_setup")},
                                                        {QStringLiteral("drawing"), m_drawing},
                                                        {QStringLiteral("sheet"), m_sheet},
                                                        {QStringLiteral("table"), table}})
                                  .value(QStringLiteral("table"))
                                  .toObject();
    if (whole.value(QStringLiteral("kind")).toString() == QStringLiteral("named")) {
      for (const QJsonValue& style : whole.value(QStringLiteral("styles")).toArray()) {
        add(style.toObject().value(QStringLiteral("name")).toString());
      }
    }
  }
  // Then the drawing's names its layers and entities may have.
  for (const QJsonValue& name : setup.value(QStringLiteral("plot_styles")).toArray()) {
    add(name.toString());
  }
  return names;
}

void DrawingWorkspace::runPlotSettingsCommand(const QJsonObject& command) {
  // After the signal that asked for it: its answer builds the panel again,
  // and a refusal (said in the status bar) puts back what it showed.
  afterEvent([this, command] {
    if (!isOpen()) {
      return;
    }
    QJsonObject result;
    if (run(command, &result)) {
      // A table whose kind does not fit the drawing's plot style mode:
      // said in words, in the interface language.
      QStringList told;
      for (const QJsonValue& warning : result.value(QStringLiteral("warnings")).toArray()) {
        told << mitcad::modelMessage(userText(warning.toString()));
      }
      if (!told.isEmpty()) {
        setStatus(told.join(QLatin1Char(' ')), false);
      }
    }
    fillPanel();
  });
}

void DrawingWorkspace::addPlotSettingsRows() {
  if (!isOpen()) {
    return;
  }
  const QJsonObject setup = draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_plot_setup")},
                                                      {QStringLiteral("drawing"), m_drawing},
                                                      {QStringLiteral("sheet"), m_sheet}});
  if (setup.isEmpty()) {
    return;
  }
  const QJsonObject settings = setup.value(QStringLiteral("sheets"))
                                   .toArray()
                                   .at(0)
                                   .toObject()
                                   .value(QStringLiteral("settings"))
                                   .toObject();
  const QString drawing = m_drawing;
  const int sheet = m_sheet;
  const auto edit = [this, drawing, sheet](const QString& key, const QJsonValue& value) {
    runPlotSettingsCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_page_setup")},
                                       {QStringLiteral("drawing"), drawing},
                                       {QStringLiteral("sheet"), sheet},
                                       {key, value}});
  };

  // Page Setup: a page setup of the drawing's file taken by name, shown
  // when the file has any; the one the settings came from chosen.
  const QJsonArray setups = setup.value(QStringLiteral("page_setups")).toArray();
  const QString takenSetup = settings.value(QStringLiteral("page_setup")).toString();
  if (!setups.isEmpty()) {
    auto* from = new QComboBox;
    from->setObjectName(QStringLiteral("drawingPageSetup"));
    from->setToolTip(tr("Takes the plot settings of a page setup of the drawing's file"));
    for (const QJsonValue& value : setups) {
      const QString name = value.toObject().value(QStringLiteral("name")).toString();
      from->addItem(name, name);
    }
    from->setCurrentIndex(takenSetup.isEmpty() ? -1 : from->findData(takenSetup, Qt::UserRole, Qt::MatchFixedString));
    connect(from, &QComboBox::activated, this,
            [from, edit](int index) { edit(QStringLiteral("from"), from->itemData(index).toString()); });
    addFittedRow(tr("Page Setup"), from);
  }

  // Plot Style Table: None first, the drawing's own tables and MitCad's,
  // a table the sheet names that is not there, then Load… and Edit….
  const QString ownTable = settings.value(QStringLiteral("style_table")).toString();
  auto* table = new QComboBox;
  table->setObjectName(QStringLiteral("drawingPlotStyleTable"));
  table->setToolTip(tr("The plot style table the sheet plots with"));
  table->addItem(tr("None"), QString());
  for (const QJsonValue& value : setup.value(QStringLiteral("tables")).toArray()) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    table->addItem(name, name);
  }
  if (!ownTable.isEmpty() && table->findData(ownTable, Qt::UserRole, Qt::MatchFixedString) < 0) {
    table->addItem(ownTable, ownTable);
  }
  table->addItem(tr("Load…"), QString());
  const int loadIndex = table->count() - 1;
  // The Plot Style Table editor on the sheet's table (mitcad#5328).
  table->addItem(tr("Edit…"), QString());
  const int editIndex = table->count() - 1;
  table->setCurrentIndex(ownTable.isEmpty() ? 0 : table->findData(ownTable, Qt::UserRole, Qt::MatchFixedString));
  connect(table, &QComboBox::activated, this, [this, table, loadIndex, editIndex, edit, drawing, sheet](int index) {
    if (index == editIndex) {
      // After the popup has closed; the panel is built again when the
      // editor closes, its choice the sheet's table again.
      QTimer::singleShot(0, this, [this] { editPlotStyleTables(); });
      return;
    }
    if (index != loadIndex) {
      edit(QStringLiteral("style_table"), table->itemData(index).toString());
      return;
    }
    // The system's open dialog after the popup has closed; the file read
    // into the drawing and taken by the sheet in one undo step.
    afterEvent([this, drawing, sheet] {
      const QString path = dialogOpenFileName(this, tr("Load Plot Style Table"),
                                              dialogStartFolder(DialogGroup::Import, QDir::homePath()),
                                              tr("Plot style tables (*.ctb *.stb);;All files (*)"));
      if (path.isEmpty()) {
        fillPanel();
        return;
      }
      rememberDialogFolder(DialogGroup::Import, path);
      runPlotSettingsCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_plot_style_table")},
                                         {QStringLiteral("drawing"), drawing},
                                         {QStringLiteral("path"), path},
                                         {QStringLiteral("sheet"), sheet}});
    });
  });
  addFittedRow(tr("Plot Style Table"), table);

  // The switches, each a field of drafting_page_setup.
  // A boolean's check box carries its label (UI conventions, "A field
  // row"), as Show Line Weights does: no long label widening the form's
  // label column (mitcad#5347).
  const auto toggle = [this, &settings, edit](const char* object, const QString& label, const char* key,
                                              bool fallback, const QString& tip) {
    auto* check = new QCheckBox(label);
    check->setObjectName(QString::fromLatin1(object));
    check->setChecked(settings.value(QLatin1String(key)).toBool(fallback));
    check->setToolTip(tip);
    const QString field = QString::fromLatin1(key);
    connect(check, &QCheckBox::toggled, this, [edit, field](bool on) { edit(field, on); });
    m_form->addRow(check);
  };
  toggle("drawingPlotWithPlotStyles", tr("Plot with Plot Styles"), "plot_styles", true,
         tr("Plots with the plot style table's colors and line weights"));
  toggle("drawingPlotLineWeights", tr("Plot Line Weights"), "lineweights", true,
         tr("Plots the objects' line weights; off, every line the thinnest"));
  toggle("drawingScaleLineWeights", tr("Scale Line Weights"), "scale_lineweights", false,
         tr("Scales the line weights with a sheet fitted to its paper"));
  toggle("drawingDisplayPlotStyles", tr("Display Plot Styles"), "display_plot_styles", false,
         tr("Shows the sheet as it plots, with its plot style table"));

  // Current Plot Style: the style new entities take, in a drawing of
  // named plot styles alone.
  const bool named = !setup.value(QStringLiteral("color_dependent")).toBool(true);
  const QString current = setup.value(QStringLiteral("current_plot_style")).toString();
  if (named) {
    auto* style = new QComboBox;
    style->setObjectName(QStringLiteral("drawingCurrentPlotStyle"));
    style->setToolTip(tr("The plot style new entities take"));
    style->addItem(tr("ByLayer"), QStringLiteral("ByLayer"));
    style->addItem(tr("ByBlock"), QStringLiteral("ByBlock"));
    for (const QString& name : sheetPlotStyleNames()) {
      style->addItem(name, name);
    }
    if (!current.isEmpty() && style->findData(current, Qt::UserRole, Qt::MatchFixedString) < 0) {
      style->addItem(current, current);
    }
    style->setCurrentIndex(style->findData(current, Qt::UserRole, Qt::MatchFixedString));
    connect(style, &QComboBox::activated, this, [this, style, drawing](int index) {
      runPlotSettingsCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_current_plot_style")},
                                         {QStringLiteral("drawing"), drawing},
                                         {QStringLiteral("style"), style->itemData(index).toString()}});
    });
    addFittedRow(tr("Current Plot Style"), style);
  }

  // Logged when it changes (the UI tests read it).
  const auto onOff = [&settings](const char* key, bool fallback) {
    return settings.value(QLatin1String(key)).toBool(fallback) ? QStringLiteral("on") : QStringLiteral("off");
  };
  const QString line =
      QStringLiteral("Drawing plot settings: sheet %1, table %2, plot styles %3, line weights %4, scaled %5, "
                     "display %6, page setup %7, mode %8%9")
          .arg(sheet + 1)
          .arg(ownTable.isEmpty() ? QStringLiteral("none") : ownTable, onOff("plot_styles", true),
               onOff("lineweights", true), onOff("scale_lineweights", false), onOff("display_plot_styles", false),
               takenSetup.isEmpty() ? QStringLiteral("none") : takenSetup,
               named ? QStringLiteral("named") : QStringLiteral("color"),
               named ? QStringLiteral(", current %1").arg(current) : QString());
  if (line != m_loggedPlotSettings) {
    m_loggedPlotSettings = line;
    qDebug().noquote() << line;
  }
}

void DrawingWorkspace::editPlotStyleTables() {
  if (!isOpen() || m_cutSheet) {
    return;
  }
  if (!m_host.canChangeModel()) {
    setStatus(m_host.changeBlockedReason(), true);
    fillPanel();
    return;
  }
  const QString drawing = m_drawing;
  PlotStyleHost host;
  host.setup = [this, drawing](const QString& table) {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_plot_setup")},
                      {QStringLiteral("drawing"), drawing}};
    if (!table.isEmpty()) {
      query.insert(QStringLiteral("table"), table);
    }
    return draftingQuery(query);
  };
  // As run(), a refusal said in the editor instead of the status bar behind
  // it.
  host.run = [this, drawing](const QJsonObject& fields, QJsonObject* result, QString* error) {
    if (!m_host.canChangeModel()) {
      *error = m_host.changeBlockedReason();
      return false;
    }
    QJsonObject command = fields;
    command.insert(QStringLiteral("cmd"), QStringLiteral("drafting_plot_style_table"));
    command.insert(QStringLiteral("drawing"), drawing);
    qDebug().noquote() << QStringLiteral("Drawing command: %1")
                              .arg(QString::fromUtf8(QJsonDocument(command).toJson(QJsonDocument::Compact)));
    if (m_host.runModelCommand(command, result)) {
      return true;
    }
    if (!m_host.lastCancelled()) {
      qDebug().noquote() << QStringLiteral("Drawing command refused: %1").arg(logname::text(m_host.lastError()));
      *error = mitcad::modelMessage(userText(m_host.lastError()));
    }
    m_sheetView->clearEdit();
    return false;
  };
  // It opens on the table the shown sheet plots with.
  QString table;
  for (const QJsonValue& value : host.setup(QString()).value(QStringLiteral("sheets")).toArray()) {
    const QJsonObject sheet = value.toObject();
    if (sheet.value(QStringLiteral("sheet")).toInt(-1) == m_sheet) {
      table = sheet.value(QStringLiteral("settings")).toObject().value(QStringLiteral("style_table")).toString();
    }
  }
  PlotStyleTableDialog dialog(host, table, this);
  prepareModal(&dialog);
  execDialog(&dialog);
  // The tables the panel lists and the choice that opened the editor.
  if (isOpen()) {
    fillPanel();
  }
}

int DrawingWorkspace::fieldTextInset() const {
  // Where a line edit of the panel's style starts its text (mitcad#5381):
  // its contents as the style lays them out (a style sheet's padding
  // too), its text margins and QLineEdit's own 2 px round its text.
  QLineEdit probe;
  probe.setFont(m_panel->font());
  probe.ensurePolished();
  QStyleOptionFrame option;
  option.initFrom(&probe);
  option.rect = QRect(QPoint(0, 0), probe.sizeHint());
  option.lineWidth = probe.hasFrame() ? probe.style()->pixelMetric(QStyle::PM_DefaultFrameWidth, &option, &probe) : 0;
  option.midLineWidth = 0;
  option.state |= QStyle::State_Sunken;
  option.features = QStyleOptionFrame::None;
  const QRect contents = probe.style()->subElementRect(QStyle::SE_LineEditContents, &option, &probe);
  constexpr int kOwnMargin = 2;
  return std::max(0, contents.left() + probe.textMargins().left() + kOwnMargin);
}

void DrawingWorkspace::alignWithFields(QLabel* value) const {
  value->setIndent(fieldTextInset());
}

QLabel* DrawingWorkspace::panelValue(const QString& text) const {
  auto* value = new QLabel(text);
  alignWithFields(value);
  return value;
}

int DrawingWorkspace::panelFormWidth() const {
  // The panel's width less its margins (8 each side) and, as the fields
  // scroll in a narrow window, the scroll bar and the gap kept before it.
  const int bar = m_panel->style()->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, m_panel);
  return std::max(1, m_panel->width() - 16 - bar - 6);
}

void DrawingWorkspace::addFittedRow(const QString& text, QWidget* control) {
  auto* label = new QLabel(text);
  const int form = panelFormWidth();
  const QFontMetrics metrics(label->font());
  const int labelWidth = metrics.horizontalAdvance(text);
  // What the control needs to show its value whole: a drop-down its
  // longest choice, a field its text, a value label its text; 64 px at
  // least (UI conventions, "One width for every control").
  int need = 64;
  if (auto* combo = qobject_cast<QComboBox*>(control)) {
    need = std::max(need, combo->sizeHint().width());
    // A choice kept short for a narrow panel (its size hint a few
    // letters, mitcad#5543: Current Layer, New Entities' Layer) needs its
    // chosen value whole, with its icon, beside the label; otherwise it
    // goes under it, never cut there.
    if (!combo->currentText().isEmpty()) {
      const QIcon icon = combo->itemIcon(combo->currentIndex());
      const int iconWidth = icon.isNull() ? 0 : combo->iconSize().width() + 4;
      need = std::max(need, iconWidth + combo->fontMetrics().horizontalAdvance(combo->currentText()) +
                                combo->style()->pixelMetric(QStyle::PM_ScrollBarExtent, nullptr, combo) + 16);
    }
  } else if (auto* edit = qobject_cast<QLineEdit*>(control)) {
    need = std::max(need, edit->fontMetrics().horizontalAdvance(edit->text()) + 16);
  } else if (auto* value = qobject_cast<QLabel*>(control)) {
    value->setWordWrap(true);
    // Its text where the fields' values start (mitcad#5381).
    alignWithFields(value);
    need = std::max(need, std::min(value->indent() + value->fontMetrics().horizontalAdvance(value->text()), form / 2));
  }
  const int spacing = 8;
  if (labelWidth * 100 <= form * 45 && labelWidth + spacing + need <= form) {
    m_form->addRow(label, control);
    return;
  }
  // The narrow form's row: the label above its control, 2 px over it, the
  // control the row's width.
  auto* row = new QWidget;
  if (!control->objectName().isEmpty()) {
    row->setObjectName(control->objectName() + QStringLiteral("Row"));
  }
  // The control logged for the UI tests by its own name (logButtons).
  row->setProperty("mitcadFittedControl", QVariant::fromValue<QObject*>(control));
  auto* column = new QVBoxLayout(row);
  column->setContentsMargins(0, 0, 0, 0);
  column->setSpacing(2);
  label->setWordWrap(true);
  label->setBuddy(control);
  column->addWidget(label);
  column->addWidget(control);
  m_form->addRow(row);
}

QToolButton* DrawingWorkspace::foldingHeading(const QString& name, const QString& text, const QString& tip) {
  // As Drawing settings' heading (UI conventions, Typography): 0.85,
  // DemiBold, dim, a folding arrow before it.
  auto* heading = new QToolButton;
  heading->setObjectName(name);
  heading->setText(text);
  heading->setToolTip(tip);
  heading->setCheckable(true);
  heading->setAutoRaise(true);
  heading->setToolButtonStyle(Qt::ToolButtonTextBesideIcon);
  heading->setIconSize(QSize(9, 9));
  heading->setFocusPolicy(Qt::TabFocus);
  QFont font = heading->font();
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * 0.85);
  }
  font.setWeight(QFont::DemiBold);
  heading->setFont(font);
  setRoleStyleSheet(heading, ColorRole::TextSecondary,
                    QStringLiteral("QToolButton { color: %1; border: none; background: transparent; padding: 2px 0px; }"));
  return heading;
}

void DrawingWorkspace::foldRows(QToolButton* heading, int from, bool* open) {
  const int to = m_form->rowCount();
  const auto fold = [this, heading, from, to](bool shown) {
    heading->setArrowType(shown ? Qt::DownArrow : Qt::RightArrow);
    for (int row = from; row < to; ++row) {
      m_form->setRowVisible(row, shown);
    }
  };
  {
    const QSignalBlocker block(heading);
    heading->setChecked(*open);
  }
  fold(*open);
  const QString name = heading->text();
  connect(heading, &QToolButton::toggled, this, [open, fold, name](bool shown) {
    *open = shown;
    qDebug().noquote() << QStringLiteral("Drawing panel section %1 %2")
                              .arg(name, shown ? QStringLiteral("open") : QStringLiteral("folded"));
    fold(shown);
  });
}

void DrawingWorkspace::capFormLabels() {
  // No label wider than 45 % of the form (UI conventions, the narrow
  // form; mitcad#5347): one long label beside its field made the label
  // column wide for every row, and the values beside short labels wrapped
  // one word a line or were cut. A longer one wraps within that width,
  // and takes all of it: a wrapped label's own size hint is a half or a
  // quarter of its width, so the label column followed the widest short
  // label, and a row shown later with a label a pixel wider (a table's
  // Split Direction, mitcad#5596) narrowed every field (mitcad#5618).
  const int most = panelFormWidth() * 45 / 100;
  for (int row = 0; row < m_form->rowCount(); ++row) {
    const QLayoutItem* item = m_form->itemAt(row, QFormLayout::LabelRole);
    auto* label = item != nullptr ? qobject_cast<QLabel*>(item->widget()) : nullptr;
    if (label == nullptr || label->text().isEmpty()) {
      continue;
    }
    const bool wraps = label->fontMetrics().horizontalAdvance(label->text()) > most;
    if (wraps) {
      label->setWordWrap(true);
    }
    label->setMinimumWidth(wraps ? most : 0);
    label->setMaximumWidth(most);
  }
}

} // namespace mitcad::drawings
