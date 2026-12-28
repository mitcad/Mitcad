// SPDX-License-Identifier: MIT
// Layers, line types and the Properties palette of 2D drafting in the
// Drawing workspace (mitcad#4743, app/COMMANDS.md "2D drafting: layers and
// the Properties palette", docs/ui-conventions.md "The drafting layers"):
// the sheet panel's Layers section (the layer list, its tools, the
// selected layer's Color, Line Type, Line Weight and Description, then
// Load Line Type, Line Type Scale and Show Line Weights), a model space
// viewport's with its VP Freeze column, and the Properties section of the
// sheet's paper space entities among the selected items (Layer, Color,
// Line Type, Line Weight, Line Type Scale, one entity's own geometry, its
// layer's tools and Match Properties). Each reads the model's
// drafting_layers or drafting_properties once as the panel is built and
// runs one model command, one undo step, per change. Since mitcad#5217
// also the Model tab's selection (asked with `selected`), Transparency,
// Plot Style in a drawing of named plot styles, a layer's Transparency,
// and a selection of one kind's own rows (DraftPropertyRow).
// The layer tools of mitcad#5224: Delete Layer (a used layer after a
// question: its entities moved to another layer or erased), Merge Layers…
// (a dialog of the layers and the target), Thaw All, Turn All On and Unlock
// All.
#include "DrawingWorkspace.hpp"

#include <algorithm>
#include <exception>
#include <optional>

#include <QCheckBox>
#include <QColor>
#include <QColorDialog>
#include <QComboBox>
#include <QCoreApplication>
#include <QDebug>
#include <QDialog>
#include <QDialogButtonBox>
#include <QFont>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHeaderView>
#include <QIcon>
#include <QInputDialog>
#include <QJsonArray>
#include <QJsonDocument>
#include <QJsonValue>
#include <QLabel>
#include <QLineEdit>
#include <QPair>
#include <QPalette>
#include <QPushButton>
#include <QScrollBar>
#include <QSignalBlocker>
#include <QStandardItemModel>
#include <QStyle>
#include <QToolButton>
#include <QVBoxLayout>

#include "../browser/DocumentHost.hpp"
#include "../framework/FlowLayout.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PlaceWatcher.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "../mcp/LogNames.hpp"
#include "DraftChoices.hpp"
#include "DraftLayerList.hpp"
#include "DrawingSheetView.hpp"

namespace mitcad::drawings {
namespace {

QString compactJson(const QJsonObject& object) {
  return QString::fromUtf8(QJsonDocument(object).toJson(QJsonDocument::Compact));
}

// A sheet item's number as its paper space entity's handle.
QString handleText(int id) {
  return QString::number(id, 16).toUpper();
}

// A layer of `drafting_layers`' list by its handle.
QJsonObject layerOf(const QJsonArray& layers, const QString& handle) {
  for (const QJsonValue& value : layers) {
    if (value.toObject().value(QStringLiteral("handle")).toString() == handle) {
      return value.toObject();
    }
  }
  return QJsonObject();
}

} // namespace

// The choices the Layers section shares with the drawing panel's defaults
// (DraftChoices.hpp, mitcad#5543).

// A number typed in a field, '.' or ',' its decimal sign.
std::optional<double> typedNumber(const QString& text) {
  bool ok = false;
  const double value = QString(text).trimmed().replace(QLatin1Char(','), QLatin1Char('.')).toDouble(&ok);
  return ok ? std::optional<double>(value) : std::nullopt;
}

namespace {

// The index colors a Color choice names in words, with their swatches
// (the standard index colors, as the model draws them).
struct IndexColor {
  int index;
  const char* rgb;
};
constexpr IndexColor kIndexColors[] = {{1, "#ff0000"}, {2, "#ffff00"}, {3, "#00ff00"}, {4, "#00ffff"},
                                       {5, "#0000ff"}, {6, "#ff00ff"}, {7, "#ffffff"}, {8, "#808080"}};

// The role marking a Color choice's own color (one not among the index
// colors it names), which goes when another is shown.
constexpr int kOwnColorRole = Qt::UserRole + 1;

// A color as a choice's data: the index's number or the true color's
// "#rrggbb"; empty for none (they differ).
QString colorKey(const QJsonValue& color) {
  if (color.isString()) {
    return color.toString();
  }
  return color.isDouble() ? QString::number(color.toInt()) : QString();
}

} // namespace

// Shows a color in a Color choice, adding it (before Index Color… and
// True Color…) when the choice does not name it; null shows none chosen.
void showColor(QComboBox* combo, const QJsonValue& color, const QString& rgb) {
  const QSignalBlocker block(combo);
  const int own = combo->findData(true, kOwnColorRole);
  if (own >= 0) {
    combo->removeItem(own);
  }
  const QString key = colorKey(color);
  int index = key.isEmpty() ? -1 : combo->findData(key);
  if (index < 0 && !key.isEmpty()) {
    const int side = combo->style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, combo);
    index = std::max(0, combo->count() - 2);
    const QIcon swatch = draftSwatch(rgb, side, combo->palette().color(QPalette::Text));
    combo->insertItem(index, swatch, draftColorName(color), key);
    combo->setItemData(index, true, kOwnColorRole);
  }
  combo->setCurrentIndex(index);
}

// The Color choice: ByLayer and ByBlock for an entity's (`byLayer`), the
// index colors named in words beside their swatches, then Index Color…
// and True Color…, each asking in a dialog.
QComboBox* colorChoice(const QJsonValue& color, const QString& rgb, bool byLayer) {
  auto* combo = new QComboBox;
  const int side = combo->style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, combo);
  const QColor edge = combo->palette().color(QPalette::Text);
  if (byLayer) {
    combo->addItem(draftColorName(256), QStringLiteral("256"));
    combo->addItem(draftColorName(0), QStringLiteral("0"));
  }
  for (const IndexColor& index : kIndexColors) {
    combo->addItem(draftSwatch(QString::fromLatin1(index.rgb), side, edge), draftColorName(index.index),
                   QString::number(index.index));
  }
  combo->addItem(DrawingWorkspace::tr("Index Color…"), QStringLiteral("index"));
  combo->addItem(DrawingWorkspace::tr("True Color…"), QStringLiteral("true"));
  showColor(combo, color, rgb);
  return combo;
}

// The color a Color choice's item gives: its own, or one asked for in a
// dialog (Index Color…, True Color…), from `before`; undefined when the
// dialog was cancelled.
QJsonValue chosenColor(const QString& key, QWidget* parent, const QJsonValue& before) {
  if (key == QStringLiteral("index")) {
    bool ok = false;
    const int start = before.isDouble() && before.toInt() > 0 && before.toInt() < 256 ? before.toInt() : 1;
    const int index = QInputDialog::getInt(parent, DrawingWorkspace::tr("Index Color"),
                                           DrawingWorkspace::tr("Color index (1 to 255):"), start, 1, 255, 1, &ok);
    return ok ? QJsonValue(index) : QJsonValue(QJsonValue::Undefined);
  }
  if (key == QStringLiteral("true")) {
    const QColor start = before.isString() ? QColor(before.toString()) : QColor(Qt::white);
    const QColor color = QColorDialog::getColor(start, parent, DrawingWorkspace::tr("True Color"));
    return color.isValid() ? QJsonValue(color.name()) : QJsonValue(QJsonValue::Undefined);
  }
  bool number = false;
  const int index = key.toInt(&number);
  return number ? QJsonValue(index) : QJsonValue(key);
}

// The Line Type choice: ByLayer and ByBlock for an entity's (`byLayer`),
// then the drawing's loaded line types (not its table's own ByLayer and
// ByBlock entries), each with its description as its tooltip.
QComboBox* linetypeChoice(const QJsonArray& linetypes, const QString& current, bool byLayer) {
  auto* combo = new QComboBox;
  if (byLayer) {
    combo->addItem(draftLinetypeName(QStringLiteral("ByLayer")), QStringLiteral("ByLayer"));
    combo->addItem(draftLinetypeName(QStringLiteral("ByBlock")), QStringLiteral("ByBlock"));
  }
  for (const QJsonValue& value : linetypes) {
    const QJsonObject linetype = value.toObject();
    const QString name = linetype.value(QStringLiteral("name")).toString();
    if (name.compare(QStringLiteral("ByLayer"), Qt::CaseInsensitive) == 0 ||
        name.compare(QStringLiteral("ByBlock"), Qt::CaseInsensitive) == 0) {
      continue;
    }
    combo->addItem(name, name);
    combo->setItemData(combo->count() - 1, linetype.value(QStringLiteral("description")).toString(),
                       Qt::ToolTipRole);
  }
  combo->setCurrentIndex(current.isEmpty() ? -1 : combo->findData(current, Qt::UserRole, Qt::MatchFixedString));
  return combo;
}

// The Line Weight choice: ByLayer and ByBlock for an entity's
// (`byLayer`), then Default and the standard weights `drafting_layers`
// lists; `current` null shows none chosen.
QComboBox* lineweightChoice(const QJsonArray& weights, const QJsonValue& current, bool byLayer) {
  auto* combo = new QComboBox;
  if (byLayer) {
    combo->addItem(draftLineweightName(-1), -1);
    combo->addItem(draftLineweightName(-2), -2);
  }
  for (const QJsonValue& weight : weights) {
    combo->addItem(draftLineweightName(weight.toInt()), weight.toInt());
  }
  combo->setCurrentIndex(current.isDouble() ? combo->findData(current.toInt()) : -1);
  return combo;
}

namespace {

// The most entities of a model space selection whose Match Properties
// lists them by their handles.
constexpr int kMatchSources = 50;

// A question's icon beside its text, as a Question dialog shows it.
QHBoxLayout* questionRow(QWidget* dialog, const QString& text, const QString& informative) {
  auto* row = new QHBoxLayout;
  auto* icon = new QLabel(dialog);
  const int side = dialog->style()->pixelMetric(QStyle::PM_MessageBoxIconSize, nullptr, dialog);
  icon->setPixmap(dialog->style()->standardIcon(QStyle::SP_MessageBoxQuestion, nullptr, dialog).pixmap(side, side));
  icon->setAlignment(Qt::AlignTop);
  row->addWidget(icon);
  auto* words = new QVBoxLayout;
  auto* lead = new QLabel(text, dialog);
  lead->setWordWrap(true);
  words->addWidget(lead);
  auto* more = new QLabel(informative, dialog);
  more->setWordWrap(true);
  words->addWidget(more);
  row->addLayout(words, 1);
  return row;
}

// Delete Layer of a used layer (mitcad#5224): a Question dialog (Undo takes
// the delete back) saying how many entities it has, with the layer they
// move to (layer 0 first) and Move and Delete, Erase and Delete or Cancel.
// The target layer's name to move them to, empty to erase them, none
// for Cancel. Names, not handles: the commands take a name first, and a
// layer may be named as another's handle ("A").
std::optional<QString> askDeleteLayer(QWidget* parent, const QJsonObject& layer, const QJsonArray& layers,
                                      int count) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("draftDeleteLayerDialog"));
  dialog.setWindowTitle(DrawingWorkspace::tr("Delete Layer"));
  auto* box = new QVBoxLayout(&dialog);
  const QString name = layer.value(QStringLiteral("name")).toString();
  const QString has = count == 1 ? DrawingWorkspace::tr("Layer “%1” has 1 entity.").arg(name)
                                 : DrawingWorkspace::tr("Layer “%1” has %2 entities.").arg(name).arg(count);
  const QString choice =
      count == 1 ? DrawingWorkspace::tr("Move it to another layer, or erase it with the layer. Undo takes it back.")
                 : DrawingWorkspace::tr("Move them to another layer, or erase them with the layer. Undo takes it back.");
  box->addLayout(questionRow(&dialog, has, choice));
  auto* form = new QFormLayout;
  auto* target = new QComboBox(&dialog);
  target->setObjectName(QStringLiteral("draftDeleteLayerTarget"));
  const QString handle = layer.value(QStringLiteral("handle")).toString();
  for (const QJsonValue& value : layers) {
    const QJsonObject other = value.toObject();
    const QString otherHandle = other.value(QStringLiteral("handle")).toString();
    if (otherHandle != handle) {
      const QString otherName = other.value(QStringLiteral("name")).toString();
      target->addItem(otherName, otherName);
    }
  }
  // Layer 0 the default (the list has it first).
  target->setCurrentIndex(std::max(0, target->findText(QStringLiteral("0"))));
  form->addRow(DrawingWorkspace::tr("Move To"), target);
  box->addLayout(form);
  auto* buttons = new QDialogButtonBox(&dialog);
  QPushButton* moveButton = buttons->addButton(DrawingWorkspace::tr("Move and Delete"), QDialogButtonBox::AcceptRole);
  moveButton->setObjectName(QStringLiteral("draftDeleteLayerMove"));
  moveButton->setDefault(true);
  moveButton->setEnabled(target->count() > 0);
  QPushButton* eraseButton =
      buttons->addButton(DrawingWorkspace::tr("Erase and Delete"), QDialogButtonBox::DestructiveRole);
  eraseButton->setObjectName(QStringLiteral("draftDeleteLayerErase"));
  buttons->addButton(QDialogButtonBox::Cancel);
  box->addWidget(buttons);
  bool erase = false;
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  QObject::connect(eraseButton, &QPushButton::clicked, &dialog, [&dialog, &erase] {
    erase = true;
    dialog.accept();
  });
  if (dialog.exec() != QDialog::Accepted) {
    return std::nullopt;
  }
  return erase ? QString() : target->currentData().toString();
}

// Merge Layers… (mitcad#5224): the layers to merge away as check boxes
// (the selected one checked; layer 0 is never merged away) and the layer
// they merge into, Merge or Cancel. The chosen layers' names and the
// target's, none for Cancel (names: see askDeleteLayer).
std::optional<QPair<QJsonArray, QString>> askMergeLayers(QWidget* parent, const QJsonArray& layers,
                                                         const QString& selected) {
  QDialog dialog(parent);
  dialog.setObjectName(QStringLiteral("draftMergeLayersDialog"));
  dialog.setWindowTitle(DrawingWorkspace::tr("Merge Layers"));
  auto* box = new QVBoxLayout(&dialog);
  box->addWidget(new QLabel(DrawingWorkspace::tr("Layers to merge"), &dialog));
  QList<QPair<QCheckBox*, QString>> checks;
  for (const QJsonValue& value : layers) {
    const QJsonObject layer = value.toObject();
    const QString name = layer.value(QStringLiteral("name")).toString();
    if (name == QStringLiteral("0")) {
      continue;
    }
    auto* check = new QCheckBox(name, &dialog);
    check->setObjectName(QStringLiteral("draftMergeLayer"));
    check->setChecked(layer.value(QStringLiteral("handle")).toString() == selected);
    box->addWidget(check);
    checks.append(qMakePair(check, name));
  }
  auto* form = new QFormLayout;
  auto* into = new QComboBox(&dialog);
  into->setObjectName(QStringLiteral("draftMergeInto"));
  for (const QJsonValue& value : layers) {
    const QJsonObject layer = value.toObject();
    const QString name = layer.value(QStringLiteral("name")).toString();
    into->addItem(name, name);
  }
  into->setCurrentIndex(std::max(0, into->findText(QStringLiteral("0"))));
  form->addRow(DrawingWorkspace::tr("Into"), into);
  box->addLayout(form);
  auto* buttons = new QDialogButtonBox(&dialog);
  QPushButton* mergeButton = buttons->addButton(DrawingWorkspace::tr("Merge"), QDialogButtonBox::AcceptRole);
  mergeButton->setObjectName(QStringLiteral("draftMergeLayersOk"));
  mergeButton->setDefault(true);
  buttons->addButton(QDialogButtonBox::Cancel);
  box->addWidget(buttons);
  // Merge once a layer is chosen that is not the target.
  const auto allow = [&checks, into, mergeButton] {
    bool any = false;
    bool target = false;
    for (const auto& [check, name] : checks) {
      any = any || check->isChecked();
      target = target || (check->isChecked() && name == into->currentData().toString());
    }
    mergeButton->setEnabled(any && !target);
  };
  for (const auto& pair : checks) {
    QObject::connect(pair.first, &QCheckBox::toggled, &dialog, allow);
  }
  QObject::connect(into, &QComboBox::currentIndexChanged, &dialog, allow);
  allow();
  QObject::connect(buttons, &QDialogButtonBox::accepted, &dialog, &QDialog::accept);
  QObject::connect(buttons, &QDialogButtonBox::rejected, &dialog, &QDialog::reject);
  if (dialog.exec() != QDialog::Accepted) {
    return std::nullopt;
  }
  QJsonArray chosen;
  for (const auto& [check, name] : checks) {
    if (check->isChecked()) {
      chosen.append(name);
    }
  }
  return qMakePair(chosen, into->currentData().toString());
}

} // namespace

void DrawingWorkspace::runDraftCommand(const QJsonObject& command) {
  // After the signal that asked for it (a list's click, a choice's
  // popup): its answer builds the panel again. A refusal (said in the
  // status bar) puts back what the panel showed.
  afterEvent([this, command] {
    if (isOpen()) {
      run(command);
      // The Model tab's selection drawn as the change left it (its
      // highlight and grips on the changed entities, mitcad#5347).
      if (m_modelShown) {
        refreshDraftSelection();
      } else if (sheetSelectionShown()) {
        refreshSheetSelection(); // a sheet's likewise (mitcad#7453)
      }
      fillPanel();
    }
  });
}

void DrawingWorkspace::addDraftLayersSection(int view) {
  if (!isOpen()) {
    return;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("drafting_layers")},
                    {QStringLiteral("drawing"), m_drawing}};
  if (view != 0) {
    query.insert(QStringLiteral("view"), view);
  }
  QJsonObject answer;
  try {
    answer = readModel().queryObject(query);
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Drafting layers not read: %1")
                              .arg(logname::text(QString::fromUtf8(error.what())));
    return;
  }
  const QJsonArray layers = answer.value(QStringLiteral("layers")).toArray();
  const QString drawing = m_drawing;
  // Its heading folds the section, as Drawing settings' does (mitcad#5347).
  QToolButton* layersHeading = foldingHeading(QStringLiteral("draftLayersToggle"), tr("Layers"),
                                              tr("Shows or hides the drawing's layers"));
  m_form->addRow(layersHeading);
  const int layersFrom = m_form->rowCount();

  // The current layer (mitcad#5543): a choice of the layers, each with its
  // On, Freeze and Lock states and its swatch, the current one chosen; a
  // frozen layer is offered but off (it cannot be made current). The
  // choice keeps the panel's width: a long name is cut in it, whole in
  // its tooltip and in the open list.
  auto* currentLayer = new QComboBox;
  currentLayer->setObjectName(QStringLiteral("draftCurrentLayer"));
  currentLayer->setToolTip(tr("Current Layer: the layer new entities are drawn on"));
  {
    const int side = style()->pixelMetric(QStyle::PM_SmallIconSize, nullptr, this);
    const QColor edge = palette().color(QPalette::Text);
    currentLayer->setIconSize(draftLayerStatesIconSize(side));
    currentLayer->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
    currentLayer->setMinimumContentsLength(6);
    currentLayer->setSizePolicy(QSizePolicy::Expanding, QSizePolicy::Fixed);
    const QString currentName = answer.value(QStringLiteral("current")).toString();
    auto* model = qobject_cast<QStandardItemModel*>(currentLayer->model());
    for (const QJsonValue& value : layers) {
      const QJsonObject layer = value.toObject();
      const QString name = layer.value(QStringLiteral("name")).toString();
      currentLayer->addItem(draftLayerStatesIcon(layer, side, edge), name, name);
      const int at = currentLayer->count() - 1;
      currentLayer->setItemData(at, name, Qt::ToolTipRole);
      if (model != nullptr && layer.value(QStringLiteral("frozen")).toBool()) {
        model->item(at)->setEnabled(false);
      }
    }
    currentLayer->setCurrentIndex(currentLayer->findData(currentName));
  }
  // Beside its label only with its icons and the current name whole there
  // (addFittedRow).
  addFittedRow(tr("Current Layer"), currentLayer);
  connect(currentLayer, &QComboBox::activated, this, [this, drawing, currentLayer, answer](int index) {
    const QString layer = currentLayer->itemData(index).toString();
    if (layer.isEmpty() || layer == answer.value(QStringLiteral("current")).toString()) {
      return;
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_current_layer")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("layer"), layer}};
    runDraftCommand(command);
  });

  // The list: its rows, up to eight before it scrolls, in its compact form
  // (mitcad#5543): Current as a mark, On, Freeze and Lock as icons, the
  // name elided after its swatch, never a sideways scroll bar; the other
  // columns are Layer Properties' and the selected layer's fields below.
  auto* list = new DraftLayerList;
  list->setObjectName(QStringLiteral("draftLayerList"));
  list->setCompact(true);
  // A drawing of named plot styles shows each layer's (mitcad#5225).
  const bool namedStyles = !answer.value(QStringLiteral("color_dependent")).toBool(true);
  list->setLayers(layers, view != 0, namedStyles);
  list->selectHandle(m_draftLayer);
  {
    const int rows = static_cast<int>(std::clamp<qsizetype>(layers.size(), 1, 8));
    const int row = std::max(list->sizeHintForRow(0), list->fontMetrics().height() + 4);
    list->setFixedHeight(rows * row + 2 * list->frameWidth());
  }
  m_form->addRow(list);
  // Its cells' places logged again once it is laid out (the UI tests
  // click them).
  new PlaceWatcher(list, [this] { logButtons(); });
  // A viewport's list shows its VP Freeze column after the names
  // (DraftLayerList::setLayers, mitcad#5347): in sight without scrolling.
  // Every layer command names the layer by its name, as Delete Layer and
  // Merge Layers… do (mitcad#5311, askDeleteLayer): the commands take a
  // name first, and a layer may be named as another's handle ("A").
  connect(list, &DraftLayerList::toggled, this,
          [this, drawing, view](const QString& layer, const QString& key, bool value) {
            if (key == QStringLiteral("viewport_frozen")) {
              const QString which = value ? QStringLiteral("freeze") : QStringLiteral("thaw");
              const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_viewport_layers")},
                                        {QStringLiteral("drawing"), drawing},
                                        {QStringLiteral("view"), view},
                                        {which, QJsonArray{layer}}};
              runDraftCommand(command);
              return;
            }
            const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_edit_layer")},
                                      {QStringLiteral("drawing"), drawing},
                                      {QStringLiteral("layer"), layer},
                                      {key, value}};
            runDraftCommand(command);
          });
  // A rename: the old name as `layer`, the new one as `name`.
  connect(list, &DraftLayerList::renamed, this, [this, drawing](const QString& layer, const QString& name) {
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_edit_layer")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("layer"), layer},
                              {QStringLiteral("name"), name}};
    runDraftCommand(command);
  });
  connect(list, &DraftLayerList::currentChosen, this, [this, drawing](const QString& layer) {
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_current_layer")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("layer"), layer}};
    runDraftCommand(command);
  });

  // The layer tools: icon buttons (mitcad#5543), each named with what it
  // does in its tooltip, packed to the left in one line, wrapping onto
  // another only where the panel is too narrow for them all (six to a row
  // wrapped them in a panel wide enough for one); never wider than the
  // panel, so no sideways scroll bar.
  auto* tools = new QWidget;
  tools->setObjectName(QStringLiteral("draftLayerTools"));
  auto* flow = new FlowLayout(tools, 2);
  const int toolIcon = uiIconSize(16);
  const auto tool = [tools, flow, toolIcon](const char* name, const char* icon, const QString& text,
                                            const QString& tip) {
    auto* button = new QToolButton(tools);
    button->setObjectName(QString::fromLatin1(name));
    button->setIcon(themeIcon(QString::fromLatin1(icon)));
    button->setIconSize(QSize(toolIcon, toolIcon));
    button->setText(text);
    button->setToolTip(QStringLiteral("%1: %2").arg(text, tip));
    button->setAccessibleName(text);
    button->setToolButtonStyle(Qt::ToolButtonIconOnly);
    button->setAutoRaise(true);
    flow->addWidget(button);
    return button;
  };
  QToolButton* add = tool("draftLayerNew", "layer-new", tr("New Layer"), tr("Adds a layer with the next free name"));
  QToolButton* properties = tool("draftLayerProperties", "layers", tr("Layer Properties…"),
                                 tr("Shows every layer with all its columns, to change any of them"));
  QToolButton* current = tool("draftLayerMakeCurrent", "layer-current", tr("Make Current"),
                              tr("Makes the selected layer the one new entities are drawn on"));
  // Delete Layer and Merge Layers… (mitcad#5224).
  QToolButton* remove = tool("draftLayerDelete", "layer-delete", tr("Delete Layer"),
                             tr("Deletes the selected layer, asking first what becomes of its entities"));
  QToolButton* merge = tool("draftLayerMerge", "layer-merge", tr("Merge Layers…"),
                            tr("Moves the entities of chosen layers to another layer and deletes them"));
  QToolButton* isolate = tool("draftLayerIsolate", "layer-isolate", tr("Isolate Layer"),
                              tr("Turns every other layer off and locks it, keeping their states"));
  QToolButton* unisolate = tool("draftLayerUnisolate", "layer-unisolate", tr("Unisolate"),
                                tr("Gives the layers back the states they had before Isolate Layer"));
  // Thaw All, Turn All On and Unlock All beside Unisolate (mitcad#5224),
  // with the ribbon's icons of the same commands.
  QToolButton* thawAll = tool("draftLayerThawAll", "layer-thaw", tr("Thaw All"), tr("Thaws every frozen layer"));
  QToolButton* onAll = tool("draftLayerOnAll", "eye", tr("Turn All On"), tr("Turns every layer that is off on"));
  QToolButton* unlockAll =
      tool("draftLayerUnlockAll", "layer-unlock", tr("Unlock All"), tr("Unlocks every locked layer"));
  QToolButton* previous = tool("draftLayerPrevious", "layer-previous", tr("Layer Previous"),
                               tr("Gives the layers back their states before the last change"));
  connect(properties, &QToolButton::clicked, this, [this, view] {
    afterEvent([this, view] { showDraftLayerProperties(view); });
  });
  unisolate->setEnabled(answer.value(QStringLiteral("isolated")).toBool());
  previous->setEnabled(answer.value(QStringLiteral("previous")).toInt() > 0);
  {
    bool anyFrozen = false;
    bool anyOff = false;
    bool anyLocked = false;
    for (const QJsonValue& value : layers) {
      const QJsonObject layer = value.toObject();
      anyFrozen = anyFrozen || layer.value(QStringLiteral("frozen")).toBool();
      anyOff = anyOff || !layer.value(QStringLiteral("on")).toBool(true);
      anyLocked = anyLocked || layer.value(QStringLiteral("locked")).toBool();
    }
    thawAll->setEnabled(anyFrozen);
    onAll->setEnabled(anyOff);
    unlockAll->setEnabled(anyLocked);
    // A merge needs a layer to merge away besides its target.
    merge->setEnabled(layers.size() > 1);
  }
  m_form->addRow(tools);
  const auto everyLayer = [this, drawing](const char* operation) {
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_all_layers")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("operation"), QString::fromLatin1(operation)}};
    runDraftCommand(command);
  };
  connect(thawAll, &QToolButton::clicked, this, [everyLayer] { everyLayer("thaw"); });
  connect(onAll, &QToolButton::clicked, this, [everyLayer] { everyLayer("on"); });
  connect(unlockAll, &QToolButton::clicked, this, [everyLayer] { everyLayer("unlock"); });
  connect(remove, &QToolButton::clicked, this, [this, drawing, list, layers] {
    const QString handle = list->selectedHandle();
    const QJsonObject layer = layerOf(layers, handle);
    if (layer.isEmpty()) {
      return;
    }
    // After the click: the question, if any, then the command.
    afterEvent([this, drawing, layer, layers] {
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_delete_layers")},
                          {QStringLiteral("drawing"), drawing},
                          {QStringLiteral("layers"), QJsonArray{layer.value(QStringLiteral("name")).toString()}}};
      // A used layer only after the choice of what becomes of its
      // entities; an unused one at once.
      const int count = layer.value(QStringLiteral("entities")).toInt(0);
      if (count > 0) {
        const std::optional<QString> target = askDeleteLayer(this, layer, layers, count);
        if (!target) {
          fillPanel();
          return;
        }
        if (target->isEmpty()) {
          command.insert(QStringLiteral("entities"), QStringLiteral("erase"));
        } else {
          command.insert(QStringLiteral("entities"), QStringLiteral("move"));
          command.insert(QStringLiteral("to"), *target);
        }
      }
      run(command);
      fillPanel();
    });
  });
  connect(merge, &QToolButton::clicked, this, [this, drawing, list, layers] {
    const QString selected = list->selectedHandle();
    afterEvent([this, drawing, selected, layers] {
      const std::optional<QPair<QJsonArray, QString>> chosen = askMergeLayers(this, layers, selected);
      if (!chosen) {
        fillPanel();
        return;
      }
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_merge_layers")},
                                {QStringLiteral("drawing"), drawing},
                                {QStringLiteral("layers"), chosen->first},
                                {QStringLiteral("into"), chosen->second}};
      run(command);
      fillPanel();
    });
  });
  connect(add, &QToolButton::clicked, this, [this, drawing] {
    afterEvent([this, drawing] {
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_add_layer")},
                                {QStringLiteral("drawing"), drawing}};
      QJsonObject result;
      // The new layer selected, its name ready to be edited in place.
      if (run(command, &result)) {
        m_draftLayer = result.value(QStringLiteral("layer")).toString();
      }
      fillPanel();
    });
  });
  connect(current, &QToolButton::clicked, this, [this, drawing, list] {
    const QString layer = list->selectedName();
    if (layer.isEmpty()) {
      return;
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_current_layer")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("layer"), layer}};
    runDraftCommand(command);
  });
  connect(isolate, &QToolButton::clicked, this, [this, drawing, list] {
    const QString layer = list->selectedName();
    if (layer.isEmpty()) {
      return;
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_isolate_layers")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("layers"), QJsonArray{layer}}};
    runDraftCommand(command);
  });
  connect(unisolate, &QToolButton::clicked, this, [this, drawing] {
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_unisolate_layers")},
                              {QStringLiteral("drawing"), drawing}};
    runDraftCommand(command);
  });
  connect(previous, &QToolButton::clicked, this, [this, drawing] {
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_layer_previous")},
                              {QStringLiteral("drawing"), drawing}};
    runDraftCommand(command);
  });

  // The selected layer's Color, Line Type, Line Weight and Description:
  // shown for the row selected (in place, so that a click on a row's
  // toggle is not lost to a rebuild), off without one.
  QComboBox* color = colorChoice(QJsonValue(), QString(), false);
  color->setObjectName(QStringLiteral("draftLayerColor"));
  addFittedRow(tr("Color"), color);
  QComboBox* linetype =
      linetypeChoice(answer.value(QStringLiteral("linetypes")).toArray(), QString(), false);
  linetype->setObjectName(QStringLiteral("draftLayerLinetype"));
  addFittedRow(tr("Line Type"), linetype);
  QComboBox* lineweight =
      lineweightChoice(answer.value(QStringLiteral("lineweights")).toArray(), QJsonValue(), false);
  lineweight->setObjectName(QStringLiteral("draftLayerLineweight"));
  addFittedRow(tr("Line Weight"), lineweight);
  // Its entities' Transparency by layer, a percent (mitcad#5217).
  auto* transparency = new QLineEdit;
  transparency->setObjectName(QStringLiteral("draftLayerTransparency"));
  transparency->setToolTip(tr("A percent from 0 for opaque to 90"));
  addFittedRow(tr("Transparency"), transparency);
  // Whether it is printed (mitcad#5543: the compact list has no Plot
  // column).
  auto* plot = new QCheckBox(tr("Plot"));
  plot->setObjectName(QStringLiteral("draftLayerPlot"));
  plot->setToolTip(tr("Prints the layer's entities; off, they are drawn but not printed"));
  m_form->addRow(plot);
  // Its Plot Style in a drawing of named plot styles (mitcad#5225): the
  // styles of the sheet's table and the drawing's names.
  QComboBox* plotStyle = nullptr;
  if (namedStyles) {
    plotStyle = new QComboBox;
    plotStyle->setObjectName(QStringLiteral("draftLayerPlotStyle"));
    for (const QString& name : sheetPlotStyleNames()) {
      plotStyle->addItem(name, name);
    }
    addFittedRow(tr("Plot Style"), plotStyle);
  }
  auto* description = new QLineEdit;
  description->setObjectName(QStringLiteral("draftLayerDescription"));
  addFittedRow(tr("Description"), description);
  const auto showLayer = [list, layers, color, linetype, lineweight, transparency, plot, plotStyle, description,
                          current, isolate, remove] {
    const QString handle = list->selectedHandle();
    const QJsonObject layer = layerOf(layers, handle);
    const bool chosen = !layer.isEmpty();
    showColor(color, layer.value(QStringLiteral("color")), layer.value(QStringLiteral("rgb")).toString());
    {
      const QSignalBlocker block(linetype);
      const QString name = layer.value(QStringLiteral("linetype")).toString();
      linetype->setCurrentIndex(name.isEmpty() ? -1 : linetype->findData(name, Qt::UserRole, Qt::MatchFixedString));
    }
    {
      const QSignalBlocker block(lineweight);
      const QJsonValue weight = layer.value(QStringLiteral("lineweight"));
      lineweight->setCurrentIndex(weight.isDouble() ? lineweight->findData(weight.toInt()) : -1);
    }
    if (plotStyle != nullptr) {
      // A layer without a style of its own plots with Normal, as the list
      // shows it; a name no table has is offered as it is.
      const QSignalBlocker block(plotStyle);
      QString name = layer.value(QStringLiteral("plot_style")).toString();
      if (chosen && name.isEmpty()) {
        name = QStringLiteral("Normal");
      }
      if (!name.isEmpty() && plotStyle->findData(name, Qt::UserRole, Qt::MatchFixedString) < 0) {
        plotStyle->addItem(name, name);
      }
      plotStyle->setCurrentIndex(name.isEmpty() ? -1 : plotStyle->findData(name, Qt::UserRole, Qt::MatchFixedString));
      plotStyle->setEnabled(chosen);
    }
    {
      const QSignalBlocker block(transparency);
      transparency->setText(chosen ? QString::number(layer.value(QStringLiteral("transparency")).toInt()) : QString());
    }
    {
      const QSignalBlocker block(description);
      description->setText(layer.value(QStringLiteral("description")).toString());
    }
    {
      const QSignalBlocker block(plot);
      plot->setChecked(layer.value(QStringLiteral("plot")).toBool(true));
    }
    for (QWidget* field : {static_cast<QWidget*>(color), static_cast<QWidget*>(linetype),
                           static_cast<QWidget*>(lineweight), static_cast<QWidget*>(transparency),
                           static_cast<QWidget*>(plot),
                           static_cast<QWidget*>(description), static_cast<QWidget*>(isolate)}) {
      field->setEnabled(chosen);
    }
    const bool isCurrent = layer.value(QStringLiteral("current")).toBool();
    current->setEnabled(chosen && !isCurrent);
    // Layer 0 and the current layer are not deleted (the model says why
    // for the others it refuses).
    remove->setEnabled(chosen && !isCurrent && layer.value(QStringLiteral("name")).toString() != QStringLiteral("0"));
  };
  showLayer();
  connect(list, &QTreeWidget::itemSelectionChanged, this, [this, list, showLayer] {
    m_draftLayer = list->selectedHandle();
    showLayer();
  });
  // The selected layer's field changed, the layer named by its name
  // (mitcad#5311, as the list's own commands above).
  const auto edit = [this, drawing, list](const QString& key, const QJsonValue& value) {
    const QString layer = list->selectedName();
    if (layer.isEmpty()) {
      return;
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_edit_layer")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("layer"), layer},
                              {key, value}};
    runDraftCommand(command);
  };
  connect(color, &QComboBox::activated, this, [this, color, list, layers, edit](int index) {
    const QString key = color->itemData(index).toString();
    const QJsonValue before = layerOf(layers, list->selectedHandle()).value(QStringLiteral("color"));
    // A dialog's choice after the popup has closed.
    afterEvent([this, key, before, edit] {
      const QJsonValue value = chosenColor(key, this, before);
      if (value.isUndefined()) {
        fillPanel();
        return;
      }
      edit(QStringLiteral("color"), value);
    });
  });
  connect(linetype, &QComboBox::activated, this, [linetype, edit](int index) {
    edit(QStringLiteral("linetype"), linetype->itemData(index).toString());
  });
  connect(lineweight, &QComboBox::activated, this, [lineweight, edit](int index) {
    edit(QStringLiteral("lineweight"), lineweight->itemData(index).toInt());
  });
  connect(transparency, &QLineEdit::editingFinished, this, [this, drawing, transparency, list, layers, edit] {
    if (list->selectedHandle().isEmpty()) {
      return;
    }
    const int before = layerOf(layers, list->selectedHandle()).value(QStringLiteral("transparency")).toInt();
    const std::optional<double> typed = typedNumber(QString(transparency->text()).remove(QLatin1Char('%')));
    if (!typed || *typed < 0.0 || *typed > 90.0) {
      // About the layer edit it was for: put right by its next success
      // (mitcad#5381).
      setRefusalStatus(tr("Type the transparency as a percent from 0 to 90."),
                       QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_edit_layer")},
                                   {QStringLiteral("drawing"), drawing},
                                   {QStringLiteral("layer"), list->selectedName()}});
      return;
    }
    if (*typed != before) {
      edit(QStringLiteral("transparency"), *typed);
    }
  });
  connect(plot, &QCheckBox::toggled, this, [edit](bool on) { edit(QStringLiteral("plot"), on); });
  if (plotStyle != nullptr) {
    connect(plotStyle, &QComboBox::activated, this, [plotStyle, edit](int index) {
      edit(QStringLiteral("plot_style"), plotStyle->itemData(index).toString());
    });
  }
  connect(description, &QLineEdit::editingFinished, this, [description, list, layers, edit] {
    const QString before =
        layerOf(layers, list->selectedHandle()).value(QStringLiteral("description")).toString();
    if (description->text() != before) {
      edit(QStringLiteral("description"), description->text());
    }
  });
  if (view != 0) {
    foldRows(layersHeading, layersFrom, &m_draftLayersOpen);
    return;
  }

  // The drawing's line types and line display.
  auto* load = new QComboBox;
  load->setObjectName(QStringLiteral("draftLoadLinetype"));
  load->setToolTip(tr("Loads a line type of the library into the drawing"));
  for (const QJsonValue& name : answer.value(QStringLiteral("library")).toArray()) {
    load->addItem(name.toString(), name.toString());
  }
  load->setCurrentIndex(-1);
  // What the empty choice does, said in it (mitcad#5347).
  load->setPlaceholderText(tr("Choose a line type"));
  load->setEnabled(load->count() > 0);
  addFittedRow(tr("Load Line Type"), load);
  connect(load, &QComboBox::activated, this, [this, drawing, load](int index) {
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_load_linetype")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("names"), QJsonArray{load->itemData(index).toString()}}};
    runDraftCommand(command);
  });
  const double ltscale = answer.value(QStringLiteral("ltscale")).toDouble(1.0);
  auto* scale = new QLineEdit(QString::number(ltscale, 'g', 6));
  scale->setObjectName(QStringLiteral("draftLinetypeScale"));
  scale->setToolTip(tr("Scales the dashes of every line type of the drawing"));
  addFittedRow(tr("Line Type Scale"), scale);
  connect(scale, &QLineEdit::editingFinished, this, [this, drawing, scale, ltscale] {
    const std::optional<double> typed = typedNumber(scale->text());
    if (!typed || !(*typed > 0.0)) {
      // About the line display command it was for (mitcad#5381).
      setRefusalStatus(tr("Type the line type scale as a number more than 0."),
                       QJsonObject{{QStringLiteral("cmd"), QStringLiteral("drafting_line_display")},
                                   {QStringLiteral("drawing"), drawing}});
      return;
    }
    if (*typed == ltscale) {
      return;
    }
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_line_display")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("ltscale"), *typed}};
    runDraftCommand(command);
  });
  auto* weights = new QCheckBox(tr("Show Line Weights"));
  weights->setObjectName(QStringLiteral("draftShowLineweights"));
  weights->setToolTip(tr("Draws the lines in their weights on the screen; they are printed in them either way"));
  weights->setChecked(answer.value(QStringLiteral("lineweights_shown")).toBool());
  m_form->addRow(weights);
  connect(weights, &QCheckBox::toggled, this, [this, drawing](bool shown) {
    const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_line_display")},
                              {QStringLiteral("drawing"), drawing},
                              {QStringLiteral("lineweights_shown"), shown}};
    runDraftCommand(command);
  });
  foldRows(layersHeading, layersFrom, &m_draftLayersOpen);
}

void DrawingWorkspace::addDraftPropertiesSection(const QList<int>& items) {
  if (items.isEmpty() || !isOpen()) {
    return;
  }
  QJsonArray asked;
  for (const int id : items) {
    asked.append(handleText(id));
  }
  // None of them a paper space entity: no section.
  addDraftProperties(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_properties")},
                                 {QStringLiteral("drawing"), m_drawing},
                                 {QStringLiteral("sheet"), m_sheet},
                                 {QStringLiteral("handles"), asked}},
                     m_sheet);
}

bool DrawingWorkspace::addModelPropertiesSection() {
  if (!isOpen()) {
    return false;
  }
  return addDraftProperties(QJsonObject{{QStringLiteral("query"), QStringLiteral("drafting_properties")},
                                        {QStringLiteral("drawing"), m_drawing},
                                        {QStringLiteral("selected"), true}},
                            std::nullopt);
}

bool DrawingWorkspace::addDraftProperties(const QJsonObject& query, std::optional<int> sheet) {
  const QString drawing = m_drawing;
  QJsonObject answer;
  QJsonObject table;
  try {
    answer = readModel().queryObject(query);
    if (answer.value(QStringLiteral("count")).toInt() == 0) {
      return false;
    }
    const QJsonObject layersQuery{{QStringLiteral("query"), QStringLiteral("drafting_layers")},
                                  {QStringLiteral("drawing"), drawing}};
    table = readModel().queryObject(layersQuery);
  } catch (const std::exception& error) {
    qDebug().noquote() << QStringLiteral("Drafting properties not read: %1")
                              .arg(logname::text(QString::fromUtf8(error.what())));
    return false;
  }
  const QString logged = compactJson(answer);
  if (logged != m_loggedDraftProperties) {
    m_loggedDraftProperties = logged;
    qDebug().noquote() << QStringLiteral("Drafting properties: %1").arg(logged);
  }
  const QJsonArray handles = answer.value(QStringLiteral("handles")).toArray();
  const int count = answer.value(QStringLiteral("count")).toInt();
  // The space's own selection (the Model tab's, or a sheet's with no item
  // of the sheet selected, mitcad#7453): it has the panel to itself.
  const bool selection = query.value(QStringLiteral("selected")).toBool();
  // Every entity listed: a larger selection of a space is changed through
  // the selection and offers no Match Properties.
  const bool listed = handles.size() == count;
  if (selection) {
    m_panelTitle->setText(count == 1 ? tr("1 Entity Selected") : tr("%1 Entities Selected").arg(count));
  }
  // A command on the entities: a sheet's items by their handles, a space's
  // selection as such.
  const auto named = [drawing, sheet, selection, handles](const QString& cmd) {
    QJsonObject command{{QStringLiteral("cmd"), cmd}, {QStringLiteral("drawing"), drawing}};
    if (sheet) {
      command.insert(QStringLiteral("sheet"), *sheet);
    }
    if (selection) {
      command.insert(QStringLiteral("selected"), true);
    } else {
      command.insert(QStringLiteral("handles"), handles);
    }
    return command;
  };
  const auto set = [this, named](const QString& key, const QJsonValue& value) {
    QJsonObject command = named(QStringLiteral("drafting_set_properties"));
    command.insert(key, value);
    runDraftCommand(command);
  };
  // Its heading folds the section, as Drawing settings' does (mitcad#5347).
  QToolButton* propertiesHeading = foldingHeading(QStringLiteral("draftPropertiesToggle"), tr("Properties"),
                                                  tr("Shows or hides the selected entities' properties"));
  m_form->addRow(propertiesHeading);
  const int propertiesFrom = m_form->rowCount();
  // The Model tab's selection: its type filter, Quick Select and Select
  // Objects first (mitcad#5543).
  if (!sheet) {
    addDraftSelectionHeader(answer, sheet);
  }
  const bool locked = answer.value(QStringLiteral("locked")).toBool();
  if (locked) {
    auto* why = new QLabel(tr("On a locked layer: unlock the layer to change it."));
    why->setWordWrap(true);
    setWarningStyleSheet(why);
    m_form->addRow(why);
  }

  // Layer, Color, Line Type, Line Weight and Line Type Scale; none shown
  // chosen where the entities differ.
  auto* layer = new QComboBox;
  layer->setObjectName(QStringLiteral("draftPropertiesLayer"));
  for (const QJsonValue& value : table.value(QStringLiteral("layers")).toArray()) {
    const QString name = value.toObject().value(QStringLiteral("name")).toString();
    layer->addItem(name, name);
  }
  const QJsonValue layerName = answer.value(QStringLiteral("layer"));
  layer->setCurrentIndex(layerName.isString() ? layer->findData(layerName.toString()) : -1);
  addFittedRow(tr("Layer"), layer);
  connect(layer, &QComboBox::activated, this,
          [layer, set](int index) { set(QStringLiteral("layer"), layer->itemData(index).toString()); });
  const QJsonValue before = answer.value(QStringLiteral("color"));
  const QString rgb = answer.value(QStringLiteral("drawn")).toObject().value(QStringLiteral("rgb")).toString();
  QComboBox* color = colorChoice(before, rgb, true);
  color->setObjectName(QStringLiteral("draftPropertiesColor"));
  addFittedRow(tr("Color"), color);
  connect(color, &QComboBox::activated, this, [this, color, before, set](int index) {
    const QString key = color->itemData(index).toString();
    afterEvent([this, key, before, set] {
      const QJsonValue value = chosenColor(key, this, before);
      if (value.isUndefined()) {
        fillPanel();
        return;
      }
      set(QStringLiteral("color"), value);
    });
  });
  QComboBox* linetype = linetypeChoice(table.value(QStringLiteral("linetypes")).toArray(),
                                       answer.value(QStringLiteral("linetype")).toString(), true);
  linetype->setObjectName(QStringLiteral("draftPropertiesLinetype"));
  addFittedRow(tr("Line Type"), linetype);
  connect(linetype, &QComboBox::activated, this,
          [linetype, set](int index) { set(QStringLiteral("linetype"), linetype->itemData(index).toString()); });
  QComboBox* lineweight = lineweightChoice(table.value(QStringLiteral("lineweights")).toArray(),
                                           answer.value(QStringLiteral("lineweight")), true);
  lineweight->setObjectName(QStringLiteral("draftPropertiesLineweight"));
  addFittedRow(tr("Line Weight"), lineweight);
  connect(lineweight, &QComboBox::activated, this,
          [lineweight, set](int index) { set(QStringLiteral("lineweight"), lineweight->itemData(index).toInt()); });
  const QJsonValue scaleValue = answer.value(QStringLiteral("linetype_scale"));
  auto* scale = new QLineEdit(scaleValue.isDouble() ? QString::number(scaleValue.toDouble(), 'g', 6) : QString());
  scale->setObjectName(QStringLiteral("draftPropertiesLinetypeScale"));
  addFittedRow(tr("Line Type Scale"), scale);
  connect(scale, &QLineEdit::editingFinished, this, [this, scale, scaleValue, set, named] {
    if (scale->text().trimmed().isEmpty()) {
      return;
    }
    const std::optional<double> typed = typedNumber(scale->text());
    if (!typed || !(*typed > 0.0)) {
      // About the properties command it was for (mitcad#5381).
      setRefusalStatus(tr("Type the line type scale as a number more than 0."),
                       named(QStringLiteral("drafting_set_properties")));
      return;
    }
    if (scaleValue.isDouble() && *typed == scaleValue.toDouble()) {
      return;
    }
    set(QStringLiteral("linetype_scale"), *typed);
  });
  // Transparency (mitcad#5217): ByLayer, ByBlock or a percent typed.
  auto* transparency = new QComboBox;
  transparency->setObjectName(QStringLiteral("draftPropertiesTransparency"));
  transparency->setEditable(true);
  transparency->setInsertPolicy(QComboBox::NoInsert);
  transparency->setToolTip(tr("ByLayer, ByBlock or a percent from 0 for opaque to 90"));
  transparency->addItem(draftLinetypeName(QStringLiteral("ByLayer")), QStringLiteral("ByLayer"));
  transparency->addItem(draftLinetypeName(QStringLiteral("ByBlock")), QStringLiteral("ByBlock"));
  const QString transparencyShown = answer.value(QStringLiteral("transparency_name")).toString();
  {
    const int index = transparency->findData(transparencyShown);
    transparency->setCurrentIndex(index);
    if (index < 0) {
      transparency->setEditText(transparencyShown);
    }
  }
  addFittedRow(tr("Transparency"), transparency);
  connect(transparency, &QComboBox::activated, this, [transparency, transparencyShown, set](int index) {
    const QString chosen = transparency->itemData(index).toString();
    if (chosen != transparencyShown) {
      set(QStringLiteral("transparency"), chosen);
    }
  });
  // A percent typed: the listed ones go by activated above.
  connect(transparency->lineEdit(), &QLineEdit::editingFinished, this, [transparency, transparencyShown, set] {
    const QString text = transparency->currentText().trimmed();
    if (text.isEmpty() || text == transparencyShown || transparency->findText(text) >= 0) {
      return;
    }
    set(QStringLiteral("transparency"), text);
  });
  QList<QWidget*> fields{layer, color, linetype, lineweight, scale, transparency};
  // Plot Style, in a drawing of named plot styles only.
  if (answer.value(QStringLiteral("named_plot_styles")).toBool()) {
    auto* plotStyle = new QComboBox;
    plotStyle->setObjectName(QStringLiteral("draftPropertiesPlotStyle"));
    for (const QJsonValue& value : answer.value(QStringLiteral("plot_styles")).toArray()) {
      plotStyle->addItem(draftLinetypeName(value.toString()), value.toString());
    }
    const QString styleShown = answer.value(QStringLiteral("plot_style")).toString();
    plotStyle->setCurrentIndex(styleShown.isEmpty() ? -1 : plotStyle->findData(styleShown));
    addFittedRow(tr("Plot Style"), plotStyle);
    connect(plotStyle, &QComboBox::activated, this, [plotStyle, styleShown, set](int index) {
      const QString chosen = plotStyle->itemData(index).toString();
      if (chosen != styleShown) {
        set(QStringLiteral("plot_style"), chosen);
      }
    });
    fields << plotStyle;
  }
  for (QWidget* field : fields) {
    field->setEnabled(!locked);
  }

  // The entities' own rows (mitcad#5217): of a selection of one kind, its
  // geometry and its kind's values (a hatch's pattern, a dimension's
  // overrides, a block reference's attributes and dynamic properties),
  // none chosen where they differ; a value kept typed again or chosen
  // from its list, one worked out shown.
  for (const DraftPropertyRow& row : draftPropertyRows(answer, locked)) {
    if (row.field == DraftPropertyRow::Field::Shown) {
      auto* text = new QLabel(draftChoiceText(row.shown));
      text->setObjectName(row.fieldName);
      text->setTextInteractionFlags(Qt::TextSelectableByMouse);
      addFittedRow(row.label, text);
      continue;
    }
    if (row.field == DraftPropertyRow::Field::Choice) {
      auto* combo = new QComboBox;
      combo->setObjectName(row.fieldName);
      for (qsizetype i = 0; i < row.choices.size(); ++i) {
        combo->addItem(row.choiceTexts.value(i), row.choices.at(i));
      }
      combo->setCurrentIndex(row.shown.isEmpty() ? -1
                                                 : combo->findData(row.shown, Qt::UserRole, Qt::MatchFixedString));
      addFittedRow(row.label, combo);
      connect(combo, &QComboBox::activated, this, [combo, row, set](int chosen) {
        const QJsonObject change = draftRowChange(row, combo->itemData(chosen).toString());
        if (!change.isEmpty()) {
          set(QStringLiteral("geometry"), change);
        }
      });
      continue;
    }
    auto* field = new QLineEdit(row.shown);
    field->setObjectName(row.fieldName);
    addFittedRow(row.label, field);
    connect(field, &QLineEdit::editingFinished, this, [field, row, set] {
      const QJsonObject change = draftRowChange(row, field->text());
      if (!change.isEmpty()) {
        set(QStringLiteral("geometry"), change);
      }
    });
  }

  // Image Adjust… and PDF Adjust… for the selection's images and PDF
  // underlays (mitcad#5453, DrawingWorkspaceSelectDialogs.cpp).
  if (selection) {
    addDraftAdjustButtons(answer);
  }

  // Its layer's tools: the layer of the selection made current, the
  // selection's layers isolated.
  if (layerName.isString()) {
    auto* currentLayer = new QPushButton(tr("Make Its Layer Current"));
    currentLayer->setObjectName(QStringLiteral("draftPropertiesLayerCurrent"));
    currentLayer->setToolTip(tr("Makes the layer of the selection the one new entities are drawn on"));
    m_form->addRow(currentLayer);
    const QString name = layerName.toString();
    connect(currentLayer, &QPushButton::clicked, this, [this, drawing, name] {
      const QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("drafting_current_layer")},
                                {QStringLiteral("drawing"), drawing},
                                {QStringLiteral("layer"), name}};
      runDraftCommand(command);
    });
  }
  // The entities named by their handles: with every one listed.
  const auto withHandles = [drawing, sheet](const QString& cmd, const QJsonArray& which) {
    QJsonObject command{{QStringLiteral("cmd"), cmd},
                        {QStringLiteral("drawing"), drawing},
                        {QStringLiteral("handles"), which}};
    if (sheet) {
      command.insert(QStringLiteral("sheet"), *sheet);
    }
    return command;
  };
  if (listed) {
    auto* isolate = new QPushButton(tr("Isolate Its Layers"));
    isolate->setObjectName(QStringLiteral("draftPropertiesIsolate"));
    isolate->setToolTip(tr("Turns every layer but those of the selection off and locks it"));
    m_form->addRow(isolate);
    connect(isolate, &QPushButton::clicked, this, [this, withHandles, handles] {
      runDraftCommand(withHandles(QStringLiteral("drafting_isolate_layers"), handles));
    });
  }

  // Match Properties and Match Layer: one of the selected entities'
  // properties, or its layer, copied onto the others; a model space
  // selection of a few only, each named by its handle.
  if (count > 1 && listed && (!selection || count <= kMatchSources)) {
    const auto sources = [this, &handles, locked, selection]() {
      auto* combo = new QComboBox;
      // What a choice says: an entity of a space's selection by its place
      // in it, never its handle (UI conventions, no ids in text a person
      // reads; mitcad#5347).
      int place = 0;
      for (const QJsonValue& value : handles) {
        const QString handle = value.toString();
        ++place;
        if (selection) {
          combo->addItem(tr("Selected Entity %1").arg(place), handle);
          continue;
        }
        bool ok = false;
        const int id = handle.toInt(&ok, 16);
        const SheetAnnotation* item = ok ? m_sheetView->annotation(id) : nullptr;
        const QString label = item != nullptr ? item->json.value(QStringLiteral("label")).toString() : QString();
        combo->addItem(label.isEmpty() ? tr("Item %1").arg(id) : tr("%1 %2").arg(label).arg(id), handle);
      }
      combo->setCurrentIndex(-1);
      // What the empty choice does, said in it (mitcad#5347).
      combo->setPlaceholderText(tr("Choose the entity"));
      combo->setEnabled(!locked);
      return combo;
    };
    const auto others = [handles](const QString& source) {
      QJsonArray rest;
      for (const QJsonValue& value : handles) {
        if (value.toString() != source) {
          rest.append(value);
        }
      }
      return rest;
    };
    QComboBox* matchAll = sources();
    matchAll->setObjectName(QStringLiteral("draftMatchProperties"));
    matchAll->setToolTip(
        tr("Gives the other selected entities this one's layer, color, line type and other properties"));
    addFittedRow(tr("Match Properties From"), matchAll);
    connect(matchAll, &QComboBox::activated, this, [this, withHandles, matchAll, others](int index) {
      const QString source = matchAll->itemData(index).toString();
      QJsonObject command = withHandles(QStringLiteral("drafting_match_properties"), others(source));
      command.insert(QStringLiteral("source"), source);
      runDraftCommand(command);
    });
    QComboBox* matchLayer = sources();
    matchLayer->setObjectName(QStringLiteral("draftMatchLayer"));
    matchLayer->setToolTip(tr("Moves the other selected entities to this one's layer"));
    addFittedRow(tr("Match Layer From"), matchLayer);
    connect(matchLayer, &QComboBox::activated, this, [this, withHandles, matchLayer, others](int index) {
      const QString source = matchLayer->itemData(index).toString();
      QJsonObject command = withHandles(QStringLiteral("drafting_match_layer"), others(source));
      command.insert(QStringLiteral("entity"), source);
      runDraftCommand(command);
    });
  }
  foldRows(propertiesHeading, propertiesFrom, &m_draftPropertiesOpen);
  return true;
}

} // namespace mitcad::drawings
