// SPDX-License-Identifier: MIT
// The drawing panel without a sideways scroll bar (mitcad#5543,
// app/COMMANDS.md "2D drafting: the drawing panel's layers, defaults and
// selection", docs/ui-conventions.md "The drafting layers"):
// - the Layer Properties dialog: every layer with all its columns (the
//   full DraftLayerList), the panel's compact list keeping only Current,
//   On, Freeze, Lock and the name;
// - the Model tab with nothing selected: what new entities take, the
//   drawing's current variables (CLAYER, CECOLOR, CELTYPE, CELTSCALE,
//   CELWEIGHT, CETRANSPARENCY, TEXTSTYLE, TEXTSIZE, DIMSTYLE, CPLOTSTYLE)
//   read from drafting_layers' `variables` and each set by
//   drafting_set_variables, one undo step;
// - the Properties section's header of the Model tab's selection: its type
//   filter ("All (5)", "Line (3)"; a type chosen narrows the selection to
//   its entities) and Quick Select… (its dialog, mitcad#5453) and Select
//   Objects (the command line's select).
#include "DrawingWorkspace.hpp"

#include <algorithm>
#include <cmath>

#include <QComboBox>
#include <QDebug>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonObject>
#include <QJsonValue>
#include <QLineEdit>
#include <QSizePolicy>
#include <QStandardItemModel>
#include <QStringList>
#include <QTimer>
#include <QToolButton>
#include <QVBoxLayout>

#include "../framework/Icons.hpp"
#include "../framework/UiSizes.hpp"
#include "DraftChoices.hpp"
#include "DraftLayerList.hpp"
#include "../browser/DocumentHost.hpp"

namespace mitcad::drawings {
namespace {

// A color of a Color choice (256 by layer, 0 by block, an index or
// "#rrggbb") as CECOLOR takes it, in the model's English words.
QString colorVariable(const QJsonValue& color) {
  if (color.isString()) {
    return color.toString();
  }
  switch (color.toInt(256)) {
  case 256:
    return QStringLiteral("ByLayer");
  case 0:
    return QStringLiteral("ByBlock");
  default:
    break;
  }
  return QString::number(color.toInt());
}

// A line weight's number (-1 by layer, -2 by block, -3 the default, else
// hundredths of a millimeter) from CELWEIGHT's value ("ByLayer", "0.35 mm").
int lineweightNumber(const QString& value) {
  const QString text = value.trimmed();
  if (text.compare(QStringLiteral("ByLayer"), Qt::CaseInsensitive) == 0) {
    return -1;
  }
  if (text.compare(QStringLiteral("ByBlock"), Qt::CaseInsensitive) == 0) {
    return -2;
  }
  QString number = text;
  number.remove(QStringLiteral("mm"), Qt::CaseInsensitive);
  bool ok = false;
  const double mm = number.trimmed().toDouble(&ok);
  return ok ? static_cast<int>(std::lround(mm * 100.0)) : -3;
}

// A line weight's number as CELWEIGHT takes it.
QString lineweightVariable(int weight) {
  switch (weight) {
  case -1:
    return QStringLiteral("ByLayer");
  case -2:
    return QStringLiteral("ByBlock");
  case -3:
    return QStringLiteral("Default");
  default:
    break;
  }
  return QStringLiteral("%1 mm").arg(weight / 100.0, 0, 'f', 2);
}

// A choice of names (styles, layers) with the one chosen; elided to the
// panel's width, each name whole in its tooltip.
QComboBox* nameChoice(const QStringList& names, const QString& chosen) {
  auto* combo = new QComboBox;
  combo->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  combo->setMinimumContentsLength(6);
  combo->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  for (const QString& name : names) {
    combo->addItem(name, name);
    combo->setItemData(combo->count() - 1, name, Qt::ToolTipRole);
  }
  if (!chosen.isEmpty() && combo->findData(chosen, Qt::UserRole, Qt::MatchFixedString) < 0) {
    combo->addItem(chosen, chosen);
  }
  combo->setCurrentIndex(chosen.isEmpty() ? -1 : combo->findData(chosen, Qt::UserRole, Qt::MatchFixedString));
  return combo;
}

// The names of a `drafting_text_styles` or `drafting_dim_styles` answer.
QStringList styleNames(const QJsonObject& answer) {
  QStringList names;
  for (const QJsonValue& style : answer.value(QStringLiteral("styles")).toArray()) {
    names << style.toObject().value(QStringLiteral("name")).toString();
  }
  return names;
}

// An editable choice of ByLayer and ByBlock (and `more`) where a value is
// also typed (Transparency, Plot Style): the model's English word as each
// item's data.
QComboBox* typedChoice(const QStringList& more, const QString& value) {
  auto* combo = new QComboBox;
  combo->setEditable(true);
  combo->setInsertPolicy(QComboBox::NoInsert);
  combo->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  combo->setMinimumContentsLength(6);
  combo->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  combo->addItem(DrawingWorkspace::tr("ByLayer"), QStringLiteral("ByLayer"));
  combo->addItem(DrawingWorkspace::tr("ByBlock"), QStringLiteral("ByBlock"));
  for (const QString& name : more) {
    combo->addItem(name, name);
  }
  const int at = combo->findData(value, Qt::UserRole, Qt::MatchFixedString);
  if (at >= 0) {
    combo->setCurrentIndex(at);
  } else {
    combo->setEditText(value);
  }
  return combo;
}

// What a typed choice holds as the model takes it: an item's English word,
// or the text typed.
QString typedValue(const QComboBox* combo) {
  const int at = combo->findText(combo->currentText(), Qt::MatchFixedString);
  return at >= 0 ? combo->itemData(at).toString() : combo->currentText().trimmed();
}

} // namespace

void DrawingWorkspace::showDraftLayerProperties(int view) {
  if (!isOpen()) {
    return;
  }
  const QString drawing = m_drawing;
  QDialog dialog(this);
  dialog.setObjectName(QStringLiteral("draftLayerPropertiesDialog"));
  dialog.setWindowTitle(tr("Layer Properties"));
  auto* box = new QVBoxLayout(&dialog);
  // The full list: every column, scrolling sideways in a narrow dialog
  // (the dialog is resized, the panel never scrolls sideways).
  auto* list = new DraftLayerList(&dialog);
  list->setObjectName(QStringLiteral("draftLayerPropertiesList"));
  box->addWidget(list);
  auto* buttons = new QDialogButtonBox(QDialogButtonBox::Close, &dialog);
  box->addWidget(buttons);
  connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  const auto fill = [this, drawing, view, list] {
    QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_layers")},
                      {QStringLiteral("drawing"), drawing}};
    if (view != 0) {
      query.insert(QStringLiteral("view"), view);
    }
    const QJsonObject answer = draftingQuery(query);
    list->setLayers(answer.value(QStringLiteral("layers")).toArray(), view != 0,
                    !answer.value(QStringLiteral("color_dependent")).toBool(true));
  };
  fill();
  list->selectHandle(m_draftLayer);
  // Each change one model command, after the signal that asked for it
  // (a rename's edit ends first), then the list filled again.
  const auto apply = [this, &dialog, fill](const QJsonObject& command) {
    QTimer::singleShot(0, &dialog, onceReadable(m_host, &dialog, [this, command, fill] {
                         run(command);
                         fill();
                       }));
  };
  connect(list, &DraftLayerList::toggled, &dialog,
          [drawing, view, apply](const QString& layer, const QString& key, bool value) {
            if (key == QStringLiteral("viewport_frozen")) {
              const QString which = value ? QStringLiteral("freeze") : QStringLiteral("thaw");
              apply(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_viewport_layers")},
                                {QStringLiteral("drawing"), drawing},
                                {QStringLiteral("view"), view},
                                {which, QJsonArray{layer}}});
              return;
            }
            apply(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_edit_layer")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("layer"), layer},
                              {key, value}});
          });
  connect(list, &DraftLayerList::renamed, &dialog, [drawing, apply](const QString& layer, const QString& name) {
    apply(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_edit_layer")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("layer"), layer},
                      {QStringLiteral("name"), name}});
  });
  connect(list, &DraftLayerList::currentChosen, &dialog, [drawing, apply](const QString& layer) {
    apply(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_current_layer")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("layer"), layer}});
  });
  // Wide enough for its columns where the screen has room.
  dialog.resize(std::max(480, list->header()->length() + 2 * list->frameWidth() + 32), 420);
  qDebug().noquote() << QStringLiteral("Drafting Layer Properties shown: %1 layers").arg(list->topLevelItemCount());
  dialog.exec();
  m_draftLayer = list->selectedHandle();
  fillPanel();
}

QWidget* DrawingWorkspace::draftSelectTools(const QString& name) {
  auto* row = new QWidget;
  row->setObjectName(name);
  auto* line = new QHBoxLayout(row);
  line->setContentsMargins(0, 0, 0, 0);
  line->setSpacing(2);
  const int side = uiIconSize(16);
  const auto button = [row, line, side](const char* object, const char* icon, const QString& text,
                                        const QString& tip) {
    auto* b = new QToolButton(row);
    b->setObjectName(QString::fromLatin1(object));
    b->setIcon(themeIcon(QString::fromLatin1(icon)));
    b->setIconSize(QSize(side, side));
    b->setText(text);
    b->setToolTip(QStringLiteral("%1: %2").arg(text, tip));
    b->setAccessibleName(text);
    b->setToolButtonStyle(Qt::ToolButtonIconOnly);
    b->setAutoRaise(true);
    line->addWidget(b);
    return b;
  };
  // Quick Select's dialog (mitcad#5453), as the Drafting tab's Quick
  // Select… opens it.
  QToolButton* quick = button("draftQuickSelect", "quick-select", tr("Quick Select…"),
                              tr("Selects the entities of a type whose property matches a value"));
  QToolButton* pick = button("draftSelectObjects", "select", tr("Select Objects"),
                             tr("Makes the entities picked in the view the selection; Enter ends"));
  connect(quick, &QToolButton::clicked, this, [this] {
    afterEvent([this] { openDraftQuickSelect(); });
  });
  // Select Objects starts from nothing selected: with a selection there,
  // Select would take it at once (noun-verb).
  connect(pick, &QToolButton::clicked, this, [this] {
    const QString drawing = m_drawing;
    afterEvent([this, drawing] {
      if (!isOpen()) {
        return;
      }
      run(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_select")},
                      {QStringLiteral("drawing"), drawing},
                      {QStringLiteral("how"), QStringLiteral("clear")}});
      refreshDraftSelection();
      startDraftCommand(QStringLiteral("select"));
    });
  });
  return row;
}

void DrawingWorkspace::addDraftSelectionHeader(const QJsonObject& answer, std::optional<int> sheet) {
  if (sheet) {
    return;
  }
  const QString drawing = m_drawing;
  const QJsonArray types = answer.value(QStringLiteral("types")).toArray();
  const int count = answer.value(QStringLiteral("count")).toInt();
  auto* row = draftSelectTools(QStringLiteral("draftPropertiesHeader"));
  // The type filter before the buttons: All, then each type with its
  // count, as the model names the types (Quick Select's names).
  auto* filter = new QComboBox(row);
  filter->setObjectName(QStringLiteral("draftPropertiesType"));
  filter->setToolTip(tr("Narrows the selection to the entities of one type"));
  filter->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  filter->setMinimumContentsLength(6);
  filter->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
  filter->addItem(tr("All (%1)").arg(count), QString());
  for (const QJsonValue& value : types) {
    const QJsonObject type = value.toObject();
    const QString name = type.value(QStringLiteral("name")).toString(type.value(QStringLiteral("type")).toString());
    filter->addItem(QStringLiteral("%1 (%2)").arg(name).arg(type.value(QStringLiteral("count")).toInt()),
                    type.value(QStringLiteral("type")).toString());
  }
  filter->setCurrentIndex(0);
  // One type: nothing to narrow.
  filter->setEnabled(types.size() > 1);
  static_cast<QHBoxLayout*>(row->layout())->insertWidget(0, filter, 1);
  m_form->addRow(row);
  connect(filter, &QComboBox::activated, this, [this, drawing, filter](int index) {
    const QString type = filter->itemData(index).toString();
    if (type.isEmpty()) {
      return;
    }
    runDraftCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_select")},
                                {QStringLiteral("drawing"), drawing},
                                {QStringLiteral("how"), QStringLiteral("filter")},
                                {QStringLiteral("filter"), QJsonObject{{QStringLiteral("scope"), QStringLiteral("selection")},
                                                                       {QStringLiteral("type"), type}}}});
  });
}

void DrawingWorkspace::addDraftDefaultsSection() {
  if (!isOpen()) {
    return;
  }
  const QString drawing = m_drawing;
  const QJsonObject layers = draftingQuery(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_layers")},
                                                       {QStringLiteral("drawing"), drawing}});
  if (layers.isEmpty()) {
    return;
  }
  const QJsonObject variables = layers.value(QStringLiteral("variables")).toObject();
  const QJsonObject textStyles = draftingQuery(QJsonObject{
      {QStringLiteral("query"), QStringLiteral("drafting_text_styles")}, {QStringLiteral("drawing"), drawing}});
  const QJsonObject dimStyles = draftingQuery(QJsonObject{
      {QStringLiteral("query"), QStringLiteral("drafting_dim_styles")}, {QStringLiteral("drawing"), drawing}});
  {
    const QString logged = QString::fromUtf8(QJsonDocument(variables).toJson(QJsonDocument::Compact));
    if (logged != m_loggedDraftDefaults) {
      m_loggedDraftDefaults = logged;
      qDebug().noquote() << QStringLiteral("Drafting defaults: %1").arg(logged);
    }
  }
  const auto value = [&variables](const char* name) { return variables.value(QLatin1String(name)).toString(); };
  // One variable set, one undo step; a refusal is said in the status bar
  // and the panel shows the value kept.
  const auto set = [this, drawing, variables](const QString& name, const QString& typed) {
    if (typed.isEmpty() || typed == variables.value(name).toString()) {
      return;
    }
    runDraftCommand(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_set_variables")},
                                {QStringLiteral("drawing"), drawing},
                                {QStringLiteral("variables"), QJsonObject{{name, typed}}}});
  };

  QToolButton* heading = foldingHeading(QStringLiteral("draftDefaultsToggle"), tr("New Entities"),
                                        tr("Shows or hides what new entities are drawn with"));
  m_form->addRow(heading);
  const int from = m_form->rowCount();
  {
    // Quick Select and Select Objects packed to the left, the room after
    // them empty: alone in their row, fixed-size buttons were spread apart
    // across the panel (mitcad#5543). The Properties header's type filter
    // takes that room instead (addDraftSelectionHeader).
    QWidget* select = draftSelectTools(QStringLiteral("draftDefaultsSelect"));
    static_cast<QHBoxLayout*>(select->layout())->addStretch(1);
    m_form->addRow(select);
  }

  // Layer: the layers but the frozen ones, which cannot be current.
  QStringList names;
  QStringList frozen;
  for (const QJsonValue& entry : layers.value(QStringLiteral("layers")).toArray()) {
    const QJsonObject layer = entry.toObject();
    const QString name = layer.value(QStringLiteral("name")).toString();
    names << name;
    if (layer.value(QStringLiteral("frozen")).toBool()) {
      frozen << name;
    }
  }
  QComboBox* layer = nameChoice(names, value("CLAYER"));
  layer->setObjectName(QStringLiteral("draftDefaultLayer"));
  if (auto* model = qobject_cast<QStandardItemModel*>(layer->model())) {
    for (int i = 0; i < layer->count(); ++i) {
      if (frozen.contains(layer->itemText(i))) {
        model->item(i)->setEnabled(false);
      }
    }
  }
  addFittedRow(tr("Layer"), layer);
  connect(layer, &QComboBox::activated, this,
          [layer, set](int index) { set(QStringLiteral("CLAYER"), layer->itemData(index).toString()); });

  // Color: ByLayer, ByBlock, the index colors and the dialogs.
  const QJsonValue color = layers.value(QStringLiteral("new_color"));
  QComboBox* colors = colorChoice(color, layers.value(QStringLiteral("new_rgb")).toString(), true);
  colors->setObjectName(QStringLiteral("draftDefaultColor"));
  addFittedRow(tr("Color"), colors);
  connect(colors, &QComboBox::activated, this, [this, colors, color, set](int index) {
    const QString key = colors->itemData(index).toString();
    afterEvent([this, key, color, set] {
      const QJsonValue chosen = chosenColor(key, this, color);
      if (chosen.isUndefined()) {
        fillPanel();
        return;
      }
      set(QStringLiteral("CECOLOR"), colorVariable(chosen));
    });
  });

  QComboBox* linetype = linetypeChoice(layers.value(QStringLiteral("linetypes")).toArray(), value("CELTYPE"), true);
  linetype->setObjectName(QStringLiteral("draftDefaultLinetype"));
  addFittedRow(tr("Line Type"), linetype);
  connect(linetype, &QComboBox::activated, this,
          [linetype, set](int index) { set(QStringLiteral("CELTYPE"), linetype->itemData(index).toString()); });

  auto* linetypeScale = new QLineEdit(value("CELTSCALE"));
  linetypeScale->setObjectName(QStringLiteral("draftDefaultLinetypeScale"));
  linetypeScale->setToolTip(tr("Scales the dashes of new entities' line types"));
  addFittedRow(tr("Line Type Scale"), linetypeScale);
  connect(linetypeScale, &QLineEdit::editingFinished, this,
          [linetypeScale, set] { set(QStringLiteral("CELTSCALE"), linetypeScale->text().trimmed()); });

  QComboBox* lineweight = lineweightChoice(layers.value(QStringLiteral("lineweights")).toArray(),
                                           QJsonValue(lineweightNumber(value("CELWEIGHT"))), true);
  lineweight->setObjectName(QStringLiteral("draftDefaultLineweight"));
  addFittedRow(tr("Line Weight"), lineweight);
  connect(lineweight, &QComboBox::activated, this, [lineweight, set](int index) {
    set(QStringLiteral("CELWEIGHT"), lineweightVariable(lineweight->itemData(index).toInt()));
  });

  // Transparency: ByLayer, ByBlock or a percent typed.
  QComboBox* transparency = typedChoice({}, value("CETRANSPARENCY"));
  transparency->setObjectName(QStringLiteral("draftDefaultTransparency"));
  transparency->setToolTip(tr("ByLayer, ByBlock or a percent from 0 for opaque to 90"));
  addFittedRow(tr("Transparency"), transparency);
  connect(transparency, &QComboBox::activated, this,
          [transparency, set] { set(QStringLiteral("CETRANSPARENCY"), typedValue(transparency)); });
  connect(transparency->lineEdit(), &QLineEdit::editingFinished, this,
          [transparency, set] { set(QStringLiteral("CETRANSPARENCY"), typedValue(transparency)); });

  QComboBox* textStyle = nameChoice(styleNames(textStyles), value("TEXTSTYLE"));
  textStyle->setObjectName(QStringLiteral("draftDefaultTextStyle"));
  addFittedRow(tr("Text Style"), textStyle);
  connect(textStyle, &QComboBox::activated, this,
          [textStyle, set](int index) { set(QStringLiteral("TEXTSTYLE"), textStyle->itemData(index).toString()); });

  auto* textHeight = new QLineEdit(value("TEXTSIZE"));
  textHeight->setObjectName(QStringLiteral("draftDefaultTextHeight"));
  textHeight->setToolTip(tr("The height of new texts whose style has none of its own"));
  addFittedRow(tr("Text Height"), textHeight);
  connect(textHeight, &QLineEdit::editingFinished, this,
          [textHeight, set] { set(QStringLiteral("TEXTSIZE"), textHeight->text().trimmed()); });

  QComboBox* dimStyle = nameChoice(styleNames(dimStyles), value("DIMSTYLE"));
  dimStyle->setObjectName(QStringLiteral("draftDefaultDimStyle"));
  addFittedRow(tr("Dimension Style"), dimStyle);
  connect(dimStyle, &QComboBox::activated, this,
          [dimStyle, set](int index) { set(QStringLiteral("DIMSTYLE"), dimStyle->itemData(index).toString()); });

  // Plot Style in a drawing of named plot styles only: ByLayer, ByBlock,
  // Normal, the layers' styles, or a name typed.
  if (!layers.value(QStringLiteral("color_dependent")).toBool(true)) {
    QStringList styles{QStringLiteral("Normal")};
    for (const QJsonValue& entry : layers.value(QStringLiteral("layers")).toArray()) {
      const QString style = entry.toObject().value(QStringLiteral("plot_style")).toString();
      if (!style.isEmpty() && !styles.contains(style, Qt::CaseInsensitive)) {
        styles << style;
      }
    }
    QComboBox* plotStyle = typedChoice(styles, value("CPLOTSTYLE"));
    plotStyle->setObjectName(QStringLiteral("draftDefaultPlotStyle"));
    addFittedRow(tr("Plot Style"), plotStyle);
    connect(plotStyle, &QComboBox::activated, this,
            [plotStyle, set] { set(QStringLiteral("CPLOTSTYLE"), typedValue(plotStyle)); });
    connect(plotStyle->lineEdit(), &QLineEdit::editingFinished, this,
            [plotStyle, set] { set(QStringLiteral("CPLOTSTYLE"), typedValue(plotStyle)); });
  }
  foldRows(heading, from, &m_draftDefaultsOpen);
}

} // namespace mitcad::drawings
