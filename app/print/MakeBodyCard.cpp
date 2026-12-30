// SPDX-License-Identifier: MIT
#include "MakeBodyCard.hpp"

#include <algorithm>
#include <cmath>
#include <utility>

#include <QApplication>
#include <QComboBox>
#include <QDebug>
#include <QGridLayout>
#include <QIcon>
#include <QLabel>
#include <QLayoutItem>
#include <QPixmap>
#include <QPushButton>
#include <QScrollArea>
#include <QSignalBlocker>
#include <QSize>
#include <QSizePolicy>
#include <QStandardItem>
#include <QStandardItemModel>
#include <QToolButton>
#include <QVector>
#include <QWidget>
#include <QtLogging>

#include "../framework/Command.hpp"
#include "../framework/GlassCard.hpp"
#include "../framework/Icons.hpp"
#include "../framework/PickerComboBox.hpp"
#include "../framework/Theme.hpp"
#include "PrintLibrary.hpp"
#include "SettingField.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad {
namespace {

// The value of a picker's last row, Printers… or Processes… (mitcad#1239).
QString managerRow() { return QStringLiteral("__manager"); }
// The Material picker's last row, Edit materials… (mitcad#1411).
QString editMaterialsRow() { return QStringLiteral("__edit_materials"); }

// A level and its owner in words, as the Properties window's Source
// column names them: "body Body1", "component Root".
QString levelWords(const QString& level, const QString& owner) {
  if (level.isEmpty()) {
    return MakeBodyCard::tr("default");
  }
  return owner.isEmpty() ? level : QStringLiteral("%1 %2").arg(level, owner);
}

QString at(const QWidget* widget) {
  const QPoint point = GlassCard::mapToHost(widget, widget->rect().center());
  return QStringLiteral("%1,%2").arg(point.x()).arg(point.y());
}

// A drop-down as narrow as the card is (mitcad#1178): its width is not its
// longest item's, which made the section wider than the selection card and
// cut its frame on the right; a long name is elided.
void fitToCard(QComboBox* box) {
  box->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  box->setMinimumContentsLength(6);
  box->setSizePolicy(QSizePolicy::Expanding, box->sizePolicy().verticalPolicy());
}

} // namespace

QString makeCardLevelIcon(const QString& level) {
  if (level == QLatin1String("body")) {
    return QStringLiteral("body");
  }
  if (level == QLatin1String("occurrence")) {
    return QStringLiteral("insert-component");
  }
  if (level == QLatin1String("component")) {
    return QStringLiteral("component");
  }
  return QStringLiteral("settings");
}

QString makeCardDownSide(const QVector<double>& down) {
  if (down.size() != 3) {
    return QString();
  }
  // Within a millionth of an axis: that axis' side.
  static const struct {
    const char* side;
    double x, y, z;
  } sides[] = {{"bottom", 0, 0, -1}, {"top", 0, 0, 1},  {"front", 0, -1, 0},
               {"back", 0, 1, 0},    {"left", -1, 0, 0}, {"right", 1, 0, 0}};
  for (const auto& s : sides) {
    if (std::abs(down.at(0) - s.x) < 1e-6 && std::abs(down.at(1) - s.y) < 1e-6 && std::abs(down.at(2) - s.z) < 1e-6) {
      return QString::fromLatin1(s.side);
    }
  }
  return QString();
}

QVector<double> makeCardSideDown(const QString& side) {
  if (side == QLatin1String("bottom")) {
    return {0.0, 0.0, -1.0};
  }
  if (side == QLatin1String("top")) {
    return {0.0, 0.0, 1.0};
  }
  if (side == QLatin1String("front")) {
    return {0.0, -1.0, 0.0};
  }
  if (side == QLatin1String("back")) {
    return {0.0, 1.0, 0.0};
  }
  if (side == QLatin1String("left")) {
    return {-1.0, 0.0, 0.0};
  }
  if (side == QLatin1String("right")) {
    return {1.0, 0.0, 0.0};
  }
  return {};
}

QString makeCardSummary(const MakeCardData& data) {
  QStringList own;
  QString full; // the pattern shown for 100 % infill alone (mitcad#7719)
  for (const MakeCardValue& value : data.values) {
    if (value.fullInfill) {
      full = QStringLiteral("; at 100 % infill: %1 = %2").arg(value.name, value.text);
      continue;
    }
    own << QStringLiteral("%1 = %2 (%3)").arg(value.name, value.text, levelWords(value.level, value.owner));
  }
  // How it lies on the bed (mitcad#2910).
  QString bed = QStringLiteral("automatic");
  if (data.orientation == QLatin1String("face")) {
    bed = QStringLiteral("a face");
  } else if (data.orientation == QLatin1String("down")) {
    const QString side = makeCardDownSide(data.down);
    bed = side.isEmpty() ? QStringLiteral("another direction") : side + QStringLiteral(" down");
  }
  if (!data.orientation.isEmpty() && !data.orientationError.isEmpty()) {
    bed += QStringLiteral(" (not used)");
  }
  // Its print appearance, said only when it has one (mitcad#6169).
  const QString relief =
      data.printDepth.isEmpty() ? QString() : QStringLiteral("; print appearance: %1").arg(data.printDepth);
  return QStringLiteral("%1: material %2 (%3); printer %4 (%5); process %6 (%7); own: %8; on the bed: %9")
      .arg(data.body, data.material,
           data.materialLevel == QLatin1String("component") || data.materialLevel == QLatin1String("body")
               ? data.materialLevel
               : QStringLiteral("default"),
           data.printer, levelWords(data.printerLevel, data.printerOwner), data.process,
           levelWords(data.processLevel, data.processOwner),
           own.isEmpty() ? QStringLiteral("none") : own.join(QStringLiteral("; ")), bed) +
         relief + full;
}

QString makeCardChoiceList(const QVector<ProfilePickerRow>& rows) {
  QStringList groups;
  QString group;
  QStringList names;
  const auto closeGroup = [&groups, &group, &names] {
    if (!names.isEmpty()) {
      groups << (group.isEmpty() ? names.join(QStringLiteral(", "))
                                 : QStringLiteral("%1: %2").arg(group, names.join(QStringLiteral(", "))));
    }
    names.clear();
  };
  for (int i = 0; i < rows.size(); ++i) {
    if (i == 0 || rows.at(i).group != group) {
      closeGroup();
      group = rows.at(i).group;
    }
    names << rows.at(i).name;
  }
  closeGroup();
  return groups.join(QStringLiteral(" | "));
}

MakeBodyCard::MakeBodyCard(QWidget* parent) : QGroupBox(tr("Make"), parent) {
  setObjectName(QStringLiteral("makeBodyCard"));
  m_grid = new QGridLayout(this);
  m_grid->setContentsMargins(6, 6, 6, 6);
  m_grid->setHorizontalSpacing(6);
  m_grid->setVerticalSpacing(4);
  m_grid->setColumnStretch(2, 1);
  setVisible(false);
}

bool MakeBodyCard::setData(const MakeCardData& card) {
  if (m_hasData && card == m_data) {
    return false;
  }
  // A pending setting stays with its body until it has a value.
  if (!m_pending.key.isEmpty()) {
    const bool set = std::any_of(card.values.cbegin(), card.values.cend(),
                                 [this](const MakeCardValue& value) { return value.key == m_pending.key; });
    if (set || card.body != m_data.body) {
      m_pending = MakeCardValue();
    }
  }
  m_data = card;
  m_hasData = true;
  rebuild();
  return true;
}

void MakeBodyCard::addPending(const MakeCardValue& value) {
  m_pending = value;
  m_pending.level = QStringLiteral("body");
  m_pending.owner = m_data.body;
  rebuild();
}

bool MakeBodyCard::focusValue(const QString& key) {
  SettingField* field = m_fields.value(key);
  if (field == nullptr) {
    return false;
  }
  // Below the card's fold its list would stand away from it.
  for (QWidget* parent = parentWidget(); parent != nullptr; parent = parent->parentWidget()) {
    if (auto* scroll = qobject_cast<QScrollArea*>(parent)) {
      scroll->ensureWidgetVisible(field);
    }
  }
  field->startEditing();
  return true;
}

SettingField* MakeBodyCard::valueField(const MakeCardValue& value, bool pending) {
  const PrintKey* known = m_keys.find(value.key);
  PrintKey key;
  if (known != nullptr) {
    key = *known;
  } else {
    key.key = value.key; // a key the table lacks: as text
    key.name = value.name;
  }
  auto* field = new SettingField(
      key, this, key.kind != PrintKey::Kind::NumberOrPercent || key.takesPercent(m_data.dialect));
  field->setDialect(m_data.dialect);
  field->setClearable(false); // Remove clears it
  field->setCompact();
  field->setValue(value.value);
  QWidget* editor = field->placeWidget();
  editor->setObjectName(QStringLiteral("makeCardValue_") + value.key);
  if (key.kind != PrintKey::Kind::Color) { // the color button names itself with its color
    editor->setAccessibleName(value.name);
  }
  if (pending) {
    field->setToolTip(tr("Not set yet: a value typed or chosen here is set on the body"));
  } else if (value.level.isEmpty()) {
    field->setToolTip(value.profile.isEmpty()
                          ? tr("The slicer's default; a value chosen here is set on the body")
                          : tr("Set by the process %1; a value chosen here is set on the body").arg(value.profile));
  } else {
    field->setToolTip(tr("Set on %1; a value typed or chosen here is set on the body")
                          .arg(levelWords(value.level, value.owner)));
  }
  // At 100 % infill not every pattern works (mitcad#7719).
  const bool full = isFullInfill(m_data.density);
  if (key.fullInfillLimits(m_data.dialect) && (full || m_data.fullZone)) {
    field->setGrayed(fullInfillGrayed(key), fullInfillReason());
    field->setWarning(fullInfillWarning(key, m_data.pattern, !full));
  }
  const bool own = value.level == QLatin1String("body") && !pending;
  connect(field, &SettingField::committed, this,
          [this, set = value.set, name = value.name, own](const QString& changed, const QJsonValue& now) {
            SettingField* shown = m_fields.value(changed);
            if (!now.isNull() && !now.isUndefined()) {
              if (shown == nullptr || now != shown->value()) { // not the choice it has
                emit valueEdited(set, changed, now);
              }
            } else if (own) {
              emit valueRemoved(set, changed, name); // emptied
            } else if (shown != nullptr) {
              shown->setValue(shown->value()); // not the body's: as it was
            }
          });
  return field;
}

QLabel* MakeBodyCard::levelIcon(const QString& level, const QString& owner) {
  auto* icon = new QLabel(this);
  const int side = fontMetrics().height();
  icon->setPixmap(themeIcon(makeCardLevelIcon(level)).pixmap(side, side));
  icon->setToolTip(level.isEmpty() ? tr("Set by default") : tr("Set on %1").arg(levelWords(level, owner)));
  return icon;
}

PickerComboBox* MakeBodyCard::profilePicker(const QString& kind, const QVector<ProfilePickerRow>& rows,
                                            const QString& current, const QString& currentName) {
  const bool printer = kind == QLatin1String("printer");
  auto* box = new PickerComboBox(printer ? tr("Printer") : tr("Process"), this);
  box->setObjectName(printer ? QStringLiteral("makeCardPrinter") : QStringLiteral("makeCardProcess"));
  fitToCard(box);
  {
    const QSignalBlocker blocker(box);
    // Slicer default while none is chosen; then the rows in the pickers'
    // order under their headings (the picker carries them), as Send to
    // Slicer's.
    if (current.isEmpty()) {
      box->addItem(currentName, QString());
    }
    QVector<ChoicePickerRow> picks;
    for (const ProfilePickerRow& row : rows) {
      box->addItem(row.name, row.key);
      picks.append(ChoicePickerRow{row.key, row.group, row.shortName, row.source, QString()});
    }
    if (!current.isEmpty() && box->findData(current) < 0) {
      box->addItem(currentName, current); // a profile no list has (none of the kind's)
    }
    // Last, below a line: the kind's manager on the one chosen. Not
    // enabled in its list (the picker lists them all the same); the wheel
    // and the arrow keys on the closed field choose nothing at all
    // (PickerComboBox, mitcad#2924).
    box->addItem(QString(), choiceSeparatorPrefix() + managerRow());
    box->addItem(printer ? tr("Printers…") : tr("Processes…"), managerRow());
    if (auto* model = qobject_cast<QStandardItemModel*>(box->model())) {
      for (int i = box->count() - 2; i < box->count(); ++i) {
        QStandardItem* item = model->item(i);
        item->setFlags(item->flags() & ~Qt::ItemIsEnabled);
      }
    }
    box->setRows(picks);
    box->setCurrentIndex(std::max(0, box->findData(current)));
  }
  connect(box, &QComboBox::activated, this, [this, box, kind, printer, current](int index) {
    const QString key = box->itemData(index).toString();
    if (key == managerRow() || isChoiceSeparator(key) || key.startsWith(choiceHeadingPrefix())) {
      // Not a profile: the choice stays.
      const QSignalBlocker blocker(box);
      box->setCurrentIndex(std::max(0, box->findData(current)));
      if (key == managerRow()) {
        emit managerRequested(kind, current);
      }
      return;
    }
    if (!key.isEmpty() && key != current) {
      if (printer) {
        emit printerChosen(key);
      } else {
        emit processChosen(key);
      }
    }
  });
  return box;
}

PickerComboBox* MakeBodyCard::materialPicker() {
  auto* box = new PickerComboBox(tr("Material"), this);
  box->setObjectName(QStringLiteral("makeCardMaterial"));
  fitToCard(box);
  box->setToolTip(tr("The body's material; another one is set on the body"));
  // The swatches as small as Send to Slicer's material rows'.
  box->setIconSize(uiIconSize(16, 16));
  // Its own or its component's: that one is the body's, tagged Current.
  const bool own =
      m_data.materialLevel == QLatin1String("body") || m_data.materialLevel == QLatin1String("component");
  const QString current = own ? m_data.materialKey : QString();
  const auto swatch = [this](const QString& key) {
    for (const MaterialPickerRow& material : std::as_const(m_data.materials)) {
      if (material.key == key) {
        return QIcon(QPixmap::fromImage(materialSwatch(material.color)));
      }
    }
    return QIcon();
  };
  {
    const QSignalBlocker blocker(box);
    // The design's default while the body has none of its own, first and
    // without a heading (as the Printer's Slicer default), named as the
    // Material tool names it; then the materials under their headings, the
    // FDM plastics first (the picker carries the headings), as Send to
    // Slicer's material rows list them.
    if (!own) {
      box->addItem(swatch(m_data.materialKey), tr("Default (%1)").arg(m_data.material), QString());
    }
    QVector<ChoicePickerRow> picks;
    for (const MaterialPickerRow& material : std::as_const(m_data.materials)) {
      box->addItem(QIcon(QPixmap::fromImage(materialSwatch(material.color))), material.name, material.key);
      const QString tag = own && material.key == current ? tr("Current") : QString();
      picks.append(ChoicePickerRow{material.key, material.heading, QString(), tag, material.heading});
    }
    if (own && box->findData(current) < 0) {
      box->addItem(m_data.material, current); // a material no list has
    }
    // Last, below a line: Edit materials…, the Materials window on the
    // body's material. The wheel and the arrow keys on the closed field
    // pass over both (not enabled in its list; the picker lists them all
    // the same).
    box->addItem(QString(), choiceSeparatorPrefix() + editMaterialsRow());
    box->addItem(tr("Edit materials…"), editMaterialsRow());
    if (auto* model = qobject_cast<QStandardItemModel*>(box->model())) {
      for (int i = box->count() - 2; i < box->count(); ++i) {
        QStandardItem* item = model->item(i);
        item->setFlags(item->flags() & ~Qt::ItemIsEnabled);
      }
    }
    box->setRows(picks);
    box->setCurrentIndex(std::max(0, box->findData(current)));
  }
  connect(box, &QComboBox::activated, this, [this, box, current](int index) {
    const QString key = box->itemData(index).toString();
    // The field shows the body's material until the data has the one
    // chosen (a refusal, or Cancel to the appearance question, leaves it).
    {
      const QSignalBlocker blocker(box);
      box->setCurrentIndex(std::max(0, box->findData(current)));
    }
    if (key == editMaterialsRow()) {
      emit materialsRequested();
      return;
    }
    if (key.isEmpty() || key == current || isChoiceSeparator(key) || key.startsWith(choiceHeadingPrefix())) {
      return; // not a material, or the body's already
    }
    emit materialChosen(key);
  });
  return box;
}

QComboBox* MakeBodyCard::orientationPicker() {
  auto* box = new QComboBox(this);
  box->setObjectName(QStringLiteral("makeCardOnBed"));
  box->setAccessibleName(tr("On the bed"));
  fitToCard(box);
  const QString side = makeCardDownSide(m_data.down);
  QString current = QStringLiteral("automatic");
  {
    const QSignalBlocker blocker(box);
    box->addItem(tr("Automatic"), QStringLiteral("automatic"));
    // The face Lay Flat set, or a direction that is no side: shown while
    // the body has it, not chosen here.
    if (m_data.orientation == QLatin1String("face")) {
      box->addItem(tr("Face picked with Lay Flat"), QStringLiteral("face"));
      current = QStringLiteral("face");
    } else if (m_data.orientation == QLatin1String("down") && side.isEmpty()) {
      box->addItem(tr("Another direction"), QStringLiteral("other"));
      current = QStringLiteral("other");
    } else if (m_data.orientation == QLatin1String("down")) {
      current = side;
    }
    box->addItem(tr("Bottom down"), QStringLiteral("bottom"));
    box->addItem(tr("Top down"), QStringLiteral("top"));
    box->addItem(tr("Front down"), QStringLiteral("front"));
    box->addItem(tr("Back down"), QStringLiteral("back"));
    box->addItem(tr("Left side down"), QStringLiteral("left"));
    box->addItem(tr("Right side down"), QStringLiteral("right"));
    box->setCurrentIndex(std::max(0, box->findData(current)));
  }
  if (!m_data.orientation.isEmpty() && !m_data.orientationError.isEmpty()) {
    box->setToolTip(tr("Not used: %1. The export lays the body on a flat face of its own choice.")
                        .arg(m_data.orientationError));
  } else {
    box->setToolTip(tr("How the body lies on the print bed; a side stays down when options change the body"));
  }
  connect(box, &QComboBox::activated, this, [this, box, current](int index) {
    const QString key = box->itemData(index).toString();
    // The field shows the body's orientation until the data has the one
    // chosen.
    {
      const QSignalBlocker blocker(box);
      box->setCurrentIndex(std::max(0, box->findData(current)));
    }
    if (key == current || key == QLatin1String("face") || key == QLatin1String("other")) {
      return;
    }
    emit orientationChosen(key);
  });
  return box;
}

void MakeBodyCard::rebuild() {
  // A field that had the keyboard goes with the rows: the keyboard goes
  // back to the window, whose shortcuts (Undo) then work.
  if (QWidget* focused = QApplication::focusWidget(); focused != nullptr && isAncestorOf(focused)) {
    window()->setFocus(Qt::OtherFocusReason);
  }
  // The rows made again from the data.
  while (QLayoutItem* item = m_grid->takeAt(0)) {
    if (QWidget* widget = item->widget()) {
      widget->hide();
      widget->deleteLater();
    }
    delete item;
  }
  m_fields.clear();
  m_removes.clear();
  m_icons.clear();
  m_add = nullptr;
  m_send = nullptr;
  m_orientation = nullptr;
  m_layFlat = nullptr;
  m_printer = nullptr;
  m_process = nullptr;
  m_material = nullptr;
  setTitle(tr("Make: %1").arg(m_data.body));
  int row = 0;

  // From the widest choice to the body's own (mitcad#1239): the printer,
  // the process, the material, then the values.
  // The printer: chosen for the whole design (its root), its icon the
  // level's that chose it.
  m_grid->addWidget(levelIcon(m_data.printerLevel, m_data.printerOwner), row, 0);
  m_grid->addWidget(new QLabel(tr("Printer"), this), row, 1);
  m_printer = profilePicker(QStringLiteral("printer"), m_data.printers, m_data.printerId, m_data.printer);
  m_printer->setToolTip(tr("The printer of the whole design, for every body"));
  m_grid->addWidget(m_printer, row++, 2, 1, 2);

  // The process profile, chosen for the body.
  m_grid->addWidget(levelIcon(m_data.processLevel, m_data.processOwner), row, 0);
  m_grid->addWidget(new QLabel(tr("Process"), this), row, 1);
  m_process = profilePicker(QStringLiteral("process"), m_data.processes, m_data.processId, m_data.process);
  m_process->setToolTip(tr("The process profile the body prints with; another one is chosen for the body"));
  m_grid->addWidget(m_process, row++, 2, 1, 2);

  // The material, chosen from the design's and the libraries' materials
  // (mitcad#1411).
  m_grid->addWidget(levelIcon(m_data.materialLevel == QLatin1String("default") ? QString() : m_data.materialLevel,
                              QString()),
                    row, 0);
  m_grid->addWidget(new QLabel(tr("Material"), this), row, 1);
  m_material = materialPicker();
  m_grid->addWidget(m_material, row++, 2, 1, 2);

  // The values that differ from the profiles, each with its level's icon;
  // a value typed is set on the body. A value set on the body has a remove
  // button (mitcad#1178); a pending one (added without a value) follows.
  QVector<MakeCardValue> rows = m_data.values;
  if (!m_pending.key.isEmpty()) {
    rows.append(m_pending);
  }
  for (const MakeCardValue& value : std::as_const(rows)) {
    const bool pending = !m_pending.key.isEmpty() && &value == &rows.constLast();
    QLabel* icon = levelIcon(value.level, value.owner);
    if (!value.profile.isEmpty()) {
      icon->setToolTip(tr("Set by the process %1").arg(value.profile));
    }
    m_grid->addWidget(icon, row, 0);
    m_icons.insert(value.key, makeCardLevelIcon(value.level));
    auto* label = new QLabel(value.name, this);
    label->setToolTip(value.key);
    label->setWordWrap(true);
    m_grid->addWidget(label, row, 1);
    SettingField* field = valueField(value, pending);
    const QString set = value.set;
    const QString key = value.key;
    const QString name = value.name;
    m_fields.insert(key, field);
    const bool own = value.level == QLatin1String("body");
    m_grid->addWidget(field, row, 2, 1, own ? 1 : 2);
    if (own) {
      auto* remove = new QToolButton(this);
      remove->setObjectName(QStringLiteral("makeCardRemove_") + key);
      remove->setIcon(themeIcon(QStringLiteral("close")));
      remove->setAutoRaise(true);
      remove->setFocusPolicy(Qt::NoFocus);
      remove->setAccessibleName(tr("Remove %1").arg(name));
      remove->setToolTip(pending ? tr("Drop %1: nothing was set on the body").arg(name)
                                 : tr("Remove the body's own %1: the value it inherits applies again").arg(name));
      connect(remove, &QToolButton::clicked, this, [this, pending, set, key, name] {
        if (pending) {
          qDebug().noquote() << QStringLiteral("Make card %1 dropped").arg(name);
          m_pending = MakeCardValue();
          rebuild();
          return;
        }
        emit valueRemoved(set, key, name);
      });
      m_removes.insert(key, remove);
      m_grid->addWidget(remove, row, 3);
    }
    ++row;
  }
  const bool noneOwn = std::none_of(rows.cbegin(), rows.cend(),
                                     [](const MakeCardValue& value) { return !value.fullInfill; });
  if (noneOwn) {
    auto* none = new QLabel(tr("No print values of its own: Add Print Value… adds one."), this);
    none->setWordWrap(true);
    // Quiet, not greyed (mitcad#6415), in the layout's role (mitcad#6455).
    setRoleStyleSheet(none, quietTextRole());
    m_grid->addWidget(none, row++, 0, 1, 4);
  }
  // A setting of the body's profiles added as the body's own (mitcad#1178).
  auto* add = new QPushButton(themeIcon(QStringLiteral("add")), tr("Add Print Value…"), this);
  add->setObjectName(QStringLiteral("makeCardAddValue"));
  add->setToolTip(tr("Add a printer or process setting to %1, starting from the value it prints with now")
                      .arg(m_data.body));
  connect(add, &QPushButton::clicked, this, [this] { emit addValueRequested(); });
  m_add = add;
  m_grid->addWidget(add, row++, 0, 1, 4, Qt::AlignLeft);
  // How it lies on the print bed (mitcad#2910): its print orientation, set
  // on the body, and Lay Flat on the planar face of it that is selected.
  const bool oriented = !m_data.orientation.isEmpty();
  m_grid->addWidget(levelIcon(oriented ? QStringLiteral("body") : QString(), oriented ? m_data.body : QString()), row,
                    0);
  m_grid->addWidget(new QLabel(tr("On the bed"), this), row, 1);
  m_orientation = orientationPicker();
  m_grid->addWidget(m_orientation, row++, 2, 1, 2);
  auto* layFlat = new QPushButton(themeIcon(QStringLiteral("print-plates")), tr("Lay Flat"), this);
  layFlat->setObjectName(QStringLiteral("makeCardLayFlat"));
  const bool picked = !m_data.selectedFace.isEmpty();
  layFlat->setEnabled(picked);
  layFlat->setToolTip(picked ? tr("Print %1 lying on the selected face").arg(m_data.body)
                             : tr("Select a flat face of %1 to lay it on").arg(m_data.body));
  connect(layFlat, &QPushButton::clicked, this, [this] { emit layFlatRequested(); });
  m_layFlat = layFlat;
  m_grid->addWidget(layFlat, row++, 0, 1, 4, Qt::AlignLeft);
  // Its print appearance (mitcad#6169): the relief's depth, a button that
  // opens the tool. No row without one.
  m_printAppearance = nullptr;
  if (!m_data.printDepth.isEmpty()) {
    m_grid->addWidget(levelIcon(QStringLiteral("body"), m_data.body), row, 0);
    m_grid->addWidget(new QLabel(tr("Print Appearance"), this), row, 1);
    auto* relief =
        new QPushButton(themeIcon(QStringLiteral("print-appearance")), tr("%1 deep").arg(m_data.printDepth), this);
    relief->setObjectName(QStringLiteral("makeCardPrintAppearance"));
    relief->setToolTip(tr("The relief of %1's appearance in the print: opens Print Appearance").arg(m_data.body));
    connect(relief, &QPushButton::clicked, this, [this] { emit printAppearanceRequested(); });
    m_printAppearance = relief;
    m_grid->addWidget(relief, row++, 2, 1, 2, Qt::AlignLeft);
  }
  // Send to Slicer (mitcad#1377): the command's panel with this body alone
  // in Bodies, named and drawn as the command (MainWindow::print3dCommand).
  auto* send = new QPushButton(themeIcon(QStringLiteral("print-3d")), tr("Send to Slicer"), this);
  send->setObjectName(QStringLiteral("makeCardSend"));
  send->setToolTip(tr("Send %1 alone to a slicer: opens Send to Slicer with it in Bodies").arg(m_data.body));
  send->setEnabled(m_sendEnabled);
  connect(send, &QPushButton::clicked, this, [this] { emit sendRequested(); });
  m_send = send;
  m_grid->addWidget(send, row++, 0, 1, 4, Qt::AlignLeft);
}

void MakeBodyCard::setSendEnabled(bool enabled) {
  m_sendEnabled = enabled;
  if (m_send != nullptr) {
    m_send->setEnabled(enabled);
  }
}

bool MakeBodyCard::rowsShown() const {
  if (!isVisible()) {
    return true; // nothing to wait for: places() logs nothing then
  }
  for (int i = 0; i < m_grid->count(); ++i) {
    const QWidget* widget = m_grid->itemAt(i)->widget();
    // Hidden without a hide() of its own: its show is still queued.
    if (widget != nullptr && widget->isHidden() && !widget->testAttribute(Qt::WA_WState_ExplicitShowHide)) {
      return false;
    }
  }
  return true;
}

QStringList MakeBodyCard::places() const {
  QStringList lines;
  if (!isVisible()) {
    return lines;
  }
  if (m_printer != nullptr) {
    lines << QStringLiteral("Make card printer at %1").arg(at(m_printer));
  }
  if (m_process != nullptr) {
    lines << QStringLiteral("Make card process at %1").arg(at(m_process));
  }
  if (m_material != nullptr) {
    lines << QStringLiteral("Make card material at %1").arg(at(m_material));
  }
  // The rows' names as laid out, from the top (mitcad#1239): the labels of
  // the name column, not a line across the card.
  QStringList names;
  for (int row = 0; row < m_grid->rowCount(); ++row) {
    QLayoutItem* item = m_grid->itemAtPosition(row, 1);
    const auto* label = item != nullptr ? qobject_cast<const QLabel*>(item->widget()) : nullptr;
    int top = 0;
    int column = 0;
    int rows = 0;
    int columns = 0;
    if (label != nullptr) {
      m_grid->getItemPosition(m_grid->indexOf(item->widget()), &top, &column, &rows, &columns);
    }
    if (label != nullptr && column == 1) {
      names << label->text();
    }
  }
  lines << QStringLiteral("Make card rows: %1").arg(names.join(QStringLiteral(", ")));
  for (auto it = m_fields.cbegin(); it != m_fields.cend(); ++it) {
    lines << QStringLiteral("Make card value %1 at %2").arg(it.key(), at(it.value()->placeWidget()));
    lines << QStringLiteral("Make card value %1 icon %2").arg(it.key(), m_icons.value(it.key()));
  }
  for (auto it = m_removes.cbegin(); it != m_removes.cend(); ++it) {
    lines << QStringLiteral("Make card remove %1 at %2").arg(it.key(), at(it.value()));
  }
  if (m_add != nullptr) {
    lines << QStringLiteral("Make card add value at %1").arg(at(m_add));
  }
  if (m_orientation != nullptr) {
    lines << QStringLiteral("Make card on the bed at %1").arg(at(m_orientation));
  }
  if (m_layFlat != nullptr) {
    lines << QStringLiteral("Make card lay flat at %1%2")
                 .arg(at(m_layFlat), m_layFlat->isEnabled() ? QString() : QStringLiteral(" (disabled)"));
  }
  if (m_printAppearance != nullptr) {
    lines << QStringLiteral("Make card print appearance at %1").arg(at(m_printAppearance));
  }
  if (m_send != nullptr) {
    lines << QStringLiteral("Make card send to slicer at %1%2")
                 .arg(at(m_send), m_send->isEnabled() ? QString() : QStringLiteral(" (disabled)"));
  }
  return lines;
}

} // namespace mitcad
