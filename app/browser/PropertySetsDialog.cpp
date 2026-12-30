// SPDX-License-Identifier: MIT
#include "PropertySetsDialog.hpp"
#include "PropertyFormsDialog.hpp"
#include "PropertyTable.hpp"
#include "PropertyTexts.hpp"
#include "framework/ModelMessages.hpp"

#include <algorithm>
#include <exception>
#include <functional>
#include <memory>
#include <utility>

#include <QAction>
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QCursor>
#include <QCompleter>
#include <QDialogButtonBox>
#include <QFont>
#include <QColor>
#include <QFontMetrics>
#include <QIcon>
#include <QFormLayout>
#include <QHBoxLayout>
#include <QHash>
#include <QHeaderView>
#include <QJsonArray>
#include <QJsonValue>
#include <QKeyEvent>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QListWidget>
#include <QLocale>
#include <QMenu>
#include <QMouseEvent>
#include <QPair>
#include <QPainter>
#include <QPixmap>
#include <QRect>
#include <QPalette>
#include <QPushButton>
#include <QScrollBar>
#include <QStyledItemDelegate>
#include <QSet>
#include <QSignalBlocker>
#include <QSize>
#include <QStyle>
#include <QTimer>
#include <QTreeWidget>
#include <QTreeWidgetItemIterator>
#include <QToolButton>
#include <QVBoxLayout>
#include <QVariantMap>
#include <QtLogging>

#include "../build/ProjectBom.hpp"
#include "../framework/Appearances.hpp"
#include "../framework/CommandMessage.hpp"
#include "../framework/Diagnostics.hpp"
#include "../framework/Dialogs.hpp"
#include "../framework/Icons.hpp"
#include "../framework/IdleCall.hpp"
#include "../framework/PanelTree.hpp"
#include "../framework/Theme.hpp"
#include "../mcp/LogNames.hpp"
#include "../platform/MacDialogs.hpp"
#include "../platform/NativeDialogs.hpp"
#include "../print/ComboHeading.hpp"
#include "../print/PrintLibrary.hpp"
#include "../print/ProfilePickerRows.hpp"
#include "DocumentHost.hpp"
#include "../framework/UiSizes.hpp"
#include "../framework/InputTurn.hpp"

namespace mitcad {
namespace {

constexpr int kLevelRole = Qt::UserRole;        // body, occurrence or component
constexpr int kOwnerRole = Qt::UserRole + 1;    // the level's owner (F2.b0, O3, C1)
constexpr int kSetRole = Qt::UserRole + 2;      // the property's set
constexpr int kNameRole = Qt::UserRole + 3;     // the property's key
constexpr int kPropertyRole = Qt::UserRole + 4; // the property as the query gave it
constexpr int kGlyphsRole = Qt::UserRole + 5;   // a print row's Edit and ↺ (mitcad#655)
constexpr int kProfileRole = Qt::UserRole + 6;  // a profile row's kind (printer, process)

QString text(const QJsonObject& object, const char* field) {
  return object.value(QLatin1String(field)).toString();
}

// Whether values of a base type take decimals of their own (mitcad#4791):
// numbers and quantities, and texts, whose decimals are their parameter
// references' (mitcad#5675), as the model's `has_own_decimals`.
bool takesDecimals(const QString& base) {
  static const QStringList bases{QStringLiteral("number"), QStringLiteral("length"), QStringLiteral("area"),
                                 QStringLiteral("volume"), QStringLiteral("mass"),   QStringLiteral("angle"),
                                 QStringLiteral("text")};
  return bases.contains(base);
}

// What a row takes (mitcad#7004). A property's row: a level's, a set's and
// a Print settings row is none.
QVariantMap propertyOf(const QTreeWidgetItem* item) { return item->data(0, kPropertyRole).toMap(); }

bool isProperty(const QTreeWidgetItem* item) {
  return !item->data(0, kNameRole).toString().isEmpty() &&
         item->data(0, kLevelRole).toString() != QStringLiteral("print");
}

// Its value can be set: not one worked out from the design.
bool isSettable(const QTreeWidgetItem* item) {
  return isProperty(item) && !propertyOf(item).value(QStringLiteral("read_only")).toBool();
}

// Stored on its level, so it can be removed or given another type: not a
// standing row (mitcad#2138), an inherited, a computed or a library's value.
bool isStored(const QTreeWidgetItem* item) {
  const QVariantMap property = propertyOf(item);
  return isSettable(item) && !property.value(QStringLiteral("standing")).toBool() &&
         !property.value(QStringLiteral("inherited")).toBool() &&
         property.value(QStringLiteral("source")).toString() != QStringLiteral("library");
}

// Stored, of a type that has decimals of its own.
bool hasOwnDecimals(const QTreeWidgetItem* item) {
  return isStored(item) && takesDecimals(propertyOf(item).value(QStringLiteral("base")).toString());
}

// The largest number of decimals a property or the design takes (the
// model's MAX_PHYSICAL_DECIMALS).
constexpr int kMaxDecimals = 6;

// A Decimals choice (mitcad#4791): Automatic (-1) or 0 to 6, `current`
// chosen. A property's Automatic says what it gives (mitcad#5675): the
// design's Decimals `design` when it has them (0 to 6), `Automatic (3)`.
QComboBox* decimalsChoice(int current, int design = -1) {
  auto* choice = new QComboBox;
  choice->addItem(design >= 0 ? QObject::tr("Automatic (%1)").arg(design) : QObject::tr("Automatic"), -1);
  for (int d = 0; d <= kMaxDecimals; ++d) {
    choice->addItem(QString::number(d), d);
  }
  choice->setCurrentIndex(std::max(0, choice->findData(current)));
  choice->setAccessibleName(QObject::tr("Decimals"));
  return choice;
}

// The small buttons after a print row's value (mitcad#655): Edit and ↺, by
// their names in the row's kGlyphsRole. Their room is kept first
// (mitcad#827): the value is elided to the cell less the glyphs, and they
// follow the text as shown, so they always lie inside the Value column.
constexpr int kGlyphSize = 16; // a glyph's square
constexpr int kGlyphStep = 22; // from one glyph to the next
constexpr int kGlyphGap = 10;  // between the text and the first glyph

using GlyphPlaces = QVector<QPair<QString, QRect>>;

// A print profile's editor is a drop-down of the choosable items (the
// factory's); else the standard text editor. The drop-down commits itself;
// the cell's text is the model's after the refresh. Painting, the clicks
// and the logged places share one layout of the glyphs (layoutGlyphs).
class PrintValueDelegate : public QStyledItemDelegate {
public:
  using Factory = std::function<QWidget*(QWidget*, const QModelIndex&)>;
  // A left click on the value cell: the glyph's name, or empty for the
  // value itself.
  using Clicked = std::function<void(const QModelIndex&, const QString&)>;
  // Return pressed in a value's text editor, with its text; true when that
  // is done with and the cell takes nothing.
  using Entered = std::function<bool(const QModelIndex&, const QString&)>;
  PrintValueDelegate(QObject* parent, Factory factory, Clicked clicked, Entered entered)
      : QStyledItemDelegate(parent), m_factory(std::move(factory)), m_clicked(std::move(clicked)),
        m_enteredAs(std::move(entered)) {}

  void activate(const QModelIndex& index, const QString& action) const { m_clicked(index, action); }

  // Initialises `cell` (the view's option of the cell) for the index, its
  // text the value as painted, and gives the glyphs' places in it.
  GlyphPlaces layoutGlyphs(QStyleOptionViewItem& cell, const QModelIndex& index) const {
    initStyleOption(&cell, index);
    GlyphPlaces places;
    const QStringList glyphs = index.sibling(index.row(), 0).data(kGlyphsRole).toStringList();
    if (glyphs.isEmpty()) {
      return places;
    }
    const QWidget* widget = cell.widget;
    const QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    // Where the style draws the text, and its margin inside that.
    const QRect textRect = style->subElementRect(QStyle::SE_ItemViewItemText, &cell, widget);
    const int margin = style->pixelMetric(QStyle::PM_FocusFrameHMargin, nullptr, widget) + 1;
    const int count = static_cast<int>(glyphs.size());
    const int room = kGlyphGap + kGlyphStep * (count - 1) + kGlyphSize + margin;
    const int width = std::max(0, textRect.width() - 2 * margin - room);
    cell.text = cell.fontMetrics.elidedText(cell.text, Qt::ElideRight, width);
    int x = textRect.left() + margin + cell.fontMetrics.horizontalAdvance(cell.text) + kGlyphGap;
    const int y = cell.rect.center().y() - kGlyphSize / 2;
    for (const QString& glyph : glyphs) {
      places.append({glyph, QRect(x, y, kGlyphSize, kGlyphSize)});
      x += kGlyphStep;
    }
    return places;
  }

  QWidget* createEditor(QWidget* parent, const QStyleOptionViewItem& option, const QModelIndex& index) const override {
    m_entered = false; // of the editor before
    if (QWidget* editor = m_factory(parent, index)) {
      return editor;
    }
    return QStyledItemDelegate::createEditor(parent, option, index);
  }
  void setEditorData(QWidget* editor, const QModelIndex& index) const override {
    if (!editor->property("printField").toBool()) {
      QStyledItemDelegate::setEditorData(editor, index);
      // A value that refers to other values is edited as written
      // (mitcad#4504), not as it is filled in.
      const QString written =
          index.sibling(index.row(), 0).data(kPropertyRole).toMap().value(QStringLiteral("written")).toString();
      // A number shown rounded or grouped (mitcad#4791) is edited as its
      // value, without thousands separators.
      const QVariantMap property = index.sibling(index.row(), 0).data(kPropertyRole).toMap();
      const QString plain = property.value(QStringLiteral("edit_text")).toString();
      // Its units as the cell shows them (mitcad#5575: "mm²", not "mm^2").
      const QString base = property.value(QStringLiteral("base")).toString();
      if (auto* line = qobject_cast<QLineEdit*>(editor); line != nullptr && !written.isEmpty()) {
        line->setText(written);
        qDebug().noquote() << QStringLiteral("Property sets editing as written: %1").arg(written);
      } else if (line != nullptr && !plain.isEmpty()) {
        line->setText(propertyShownUnits(plain, base));
        qDebug().noquote() << QStringLiteral("Property sets editing as its value: %1").arg(plain);
      }
    }
  }
  void setModelData(QWidget* editor, QAbstractItemModel* model, const QModelIndex& index) const override {
    if (!editor->property("printField").toBool()) {
      // Return, not a click elsewhere, which ends the editor too.
      const auto* line = qobject_cast<const QLineEdit*>(editor);
      if (std::exchange(m_entered, false) && line != nullptr && m_enteredAs(index, line->text())) {
        return;
      }
      QStyledItemDelegate::setModelData(editor, model, index);
    }
  }
  // Without the selected state, on the row's band (PropertyTable,
  // mitcad#5606), as the table's other columns are painted.
  void paint(QPainter* painter, const QStyleOptionViewItem& given, const QModelIndex& index) const override {
    const QStyleOptionViewItem option = tableCellOption(given);
    QStyleOptionViewItem cell = option;
    const GlyphPlaces places = layoutGlyphs(cell, index);
    if (places.isEmpty()) {
      QStyledItemDelegate::paint(painter, option, index);
      return;
    }
    // The value as elided for the glyphs, as the base class paints it.
    const QWidget* widget = cell.widget;
    const QStyle* style = widget != nullptr ? widget->style() : QApplication::style();
    style->drawControl(QStyle::CE_ItemViewItem, &cell, painter, widget);
    painter->save();
    painter->setClipRect(option.rect, Qt::IntersectClip); // never into the next column
    for (const auto& [glyph, rect] : places) {
      if (glyph == QStringLiteral("clear")) {
        painter->setPen(option.palette.color(QPalette::Text));
        painter->drawText(rect, Qt::AlignCenter, QStringLiteral("↺"));
      } else {
        themeIcon(QStringLiteral("edit")).paint(painter, rect);
      }
    }
    painter->restore();
  }
  bool editorEvent(QEvent* event, QAbstractItemModel* model, const QStyleOptionViewItem& option,
                   const QModelIndex& index) override {
    // The left button's only (mitcad#761): a right click on ↺ runs nothing.
    // A glyph's click is the glyph's alone; else the value's (mitcad#827).
    if (event->type() == QEvent::MouseButtonRelease &&
        static_cast<QMouseEvent*>(event)->button() == Qt::LeftButton &&
        static_cast<const PropertyTable*>(option.widget)->clickedOn(static_cast<QMouseEvent*>(event), index)) {
      const QPoint at = static_cast<QMouseEvent*>(event)->position().toPoint();
      QStyleOptionViewItem cell = option;
      QString hit;
      for (const auto& [glyph, rect] : layoutGlyphs(cell, index)) {
        if (rect.contains(at)) {
          hit = glyph;
        }
      }
      m_clicked(index, hit);
      if (!hit.isEmpty()) {
        return true;
      }
    }
    return QStyledItemDelegate::editorEvent(event, model, option, index);
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    // The base class commits Return's text a moment later.
    if (event->type() == QEvent::KeyPress) {
      const int key = static_cast<QKeyEvent*>(event)->key();
      m_entered = key == Qt::Key_Return || key == Qt::Key_Enter;
    }
    return QStyledItemDelegate::eventFilter(watched, event);
  }

private:
  Factory m_factory;
  Clicked m_clicked;
  Entered m_enteredAs;
  mutable bool m_entered = false; // Return was the editor's last key
};

// A profile's drop-down in the Value cell (mitcad#827): `closed` runs once
// its list has closed, with a choice or without one (Escape, a click
// elsewhere, the same item again), so the editor ends then.
class ProfileCombo : public QComboBox {
public:
  using QComboBox::QComboBox;
  std::function<void()> closed;

  void showPopup() override {
    QComboBox::showPopup();
    // However the list closes, its window is hidden.
    if (QWidget* popup = view()->window(); popup != nullptr && popup != window()) {
      popup->installEventFilter(this);
    }
  }
  void hidePopup() override {
    QComboBox::hidePopup();
    finish();
  }

protected:
  bool eventFilter(QObject* watched, QEvent* event) override {
    if (event->type() == QEvent::Hide && watched == view()->window()) {
      finish();
    }
    return QComboBox::eventFilter(watched, event);
  }

private:
  // After the list's own handling: an item chosen is taken first.
  void finish() {
    QTimer::singleShot(0, this, [this] {
      if (closed) {
        closed();
      }
    });
  }
};

// The table itself, a selected row as the accent's band (mitcad#5606), is
// PropertyTable (PropertyTable.hpp).

// The glyphs' places in a row's cell (the column's delegate is a
// PrintValueDelegate), in the viewport's coordinates, as painted.
GlyphPlaces glyphsOf(QTreeWidget* table, const QTreeWidgetItem* item, int column) {
  auto* view = static_cast<PropertyTable*>(table);
  const QModelIndex index = view->indexOf(item, column);
  if (!index.isValid()) {
    return {};
  }
  QStyleOptionViewItem cell = view->cellOption(index);
  return static_cast<PrintValueDelegate*>(table->itemDelegateForColumn(column))->layoutGlyphs(cell, index);
}

// The command that sets a working pattern beside `command`, a `set_property`
// that sets 100 % sparse infill on a level whose pattern in effect does not
// work at it or is not known (mitcad#7761), and the message that says so;
// empty for any other command. `occurrence`: the path of the one shown.
QJsonObject fullInfillPatternBeside(DocumentHost& host, const PrintKeyTable& keys, const QJsonObject& command,
                                    const QString& occurrence, QString* note) {
  const PrintKey* pattern = keys.fullInfillPattern();
  if (pattern == nullptr || text(command, "key") != pattern->fullInfill.density ||
      text(command, "set").compare(QStringLiteral("Print Process"), Qt::CaseInsensitive) != 0) {
    return QJsonObject();
  }
  const QString owner = text(command, "owner");
  try {
    const QJsonObject print = host.model().queryObject(printSettingsQuery(owner, occurrence));
    QJsonValue before;
    for (const QJsonValue& value :
         print.value(QStringLiteral("process")).toObject().value(QStringLiteral("values")).toArray()) {
      if (text(value.toObject(), "key") == pattern->key) {
        before = value.toObject().value(QStringLiteral("value"));
      }
    }
    const QJsonValue standIn = fullInfillStandIn(*pattern, pattern->fullInfill.density,
                                                 command.value(QStringLiteral("value")), before,
                                                 designDialectOf(host.model()));
    if (standIn.isUndefined()) {
      return QJsonObject();
    }
    *note = fullInfillNote(*pattern, before);
    return QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                       {QStringLiteral("owner"), owner},
                       {QStringLiteral("set"), text(command, "set")},
                       {QStringLiteral("key"), pattern->key},
                       {QStringLiteral("value"), standIn}};
  } catch (const std::exception&) {
    return QJsonObject(); // the command says what is wrong with the level
  }
}

// Add Property: the level, set, key, type and value; stays open with the
// model's reason when the model refuses them.
class AddPropertyDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::AddPropertyDialog)

public:
  // `types`: the design's own types by name with their base types;
  // `designDecimals`: the design's Decimals, -1 for Automatic, which a
  // property's Automatic gives (mitcad#5675); `keys`: the print settings';
  // `occurrence`: the path of the occurrence shown (empty: none).
  AddPropertyDialog(DocumentHost& host, const QJsonArray& levels, const QList<QPair<QString, QString>>& types,
                    int designDecimals, const PrintKeyTable& keys, const QString& occurrence, QWidget* parent)
      : QDialog(parent), m_host(host), m_keys(keys), m_occurrence(occurrence) {
    setWindowTitle(tr("Add Property"));
    auto* form = new QFormLayout(this);
    // The levels and types in the window's words (mitcad#5598); each
    // item's data the stored owner, type and base.
    m_level = new QComboBox;
    m_level->setObjectName(QStringLiteral("propertyAddLevel"));
    for (const PropertyChoice& level : propertyLevelChoices(levels)) {
      m_level->addItem(level.text, level.value);
    }
    m_set = new QLineEdit(QStringLiteral("Properties"));
    m_key = new QLineEdit;
    m_type = new QComboBox;
    m_type->setObjectName(QStringLiteral("propertyAddType"));
    for (const PropertyChoice& type : propertyTypeChoices(types)) {
      m_type->addItem(type.text, type.base);
      m_type->setItemData(m_type->count() - 1, type.value, kTypeRole);
    }
    m_value = new QLineEdit;
    // The property's own decimals (mitcad#4791), for numbers, quantities
    // and texts (mitcad#5675).
    m_decimals = decimalsChoice(-1, designDecimals);
    m_decimals->setObjectName(QStringLiteral("propertyAddDecimals"));
    m_decimals->setToolTip(tr("Automatic: the design's Decimals when it has them, else as many as the value has"));
    m_error = new QLabel;
    m_error->setWordWrap(true);
    setErrorStyleSheet(m_error);
    form->addRow(tr("Level"), m_level);
    form->addRow(tr("Set"), m_set);
    form->addRow(tr("Key"), m_key);
    form->addRow(tr("Type"), m_type);
    form->addRow(tr("Value"), m_value);
    form->addRow(tr("Decimals"), m_decimals);
    form->addRow(m_error);
    const auto typeChosen = [this] {
      m_decimals->setEnabled(takesDecimals(m_type->currentData().toString()));
    };
    connect(m_type, &QComboBox::currentIndexChanged, this, typeChosen);
    typeChosen();
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    form->addRow(buttons);
    mac::styleDialogButtons(buttons, nullptr, true);
    mac::styleDialog(this);
    connect(buttons, &QDialogButtonBox::accepted, this, &AddPropertyDialog::add);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    m_key->setFocus();
  }

  // What was set beside the property, for the window to say; empty: nothing.
  QString note() const { return m_note; }

private:
  // A type item's stored name; its Qt::UserRole holds its base type.
  static constexpr int kTypeRole = Qt::UserRole + 1;

  void add() {
    const QString key = m_key->text().trimmed();
    const QString type = m_type->currentData(kTypeRole).toString();
    const QString base = m_type->currentData().toString();
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                        {QStringLiteral("owner"), m_level->currentData().toString()},
                        {QStringLiteral("set"), m_set->text().trimmed()},
                        {QStringLiteral("key"), key},
                        {QStringLiteral("type"), type}};
    if (!m_value->text().trimmed().isEmpty()) {
      // Typed with ² and ³ as the window shows units (mitcad#5598).
      command.insert(QStringLiteral("value"), propertyTypedUnits(m_value->text().trimmed(), base));
    }
    const int decimals = m_decimals->currentData().toInt();
    if (m_decimals->isEnabled() && decimals >= 0) {
      command.insert(QStringLiteral("decimals"), decimals);
    }
    QString note;
    const QJsonObject beside = fullInfillPatternBeside(m_host, m_keys, command, m_occurrence, &note);
    if (beside.isEmpty() ? m_host.runModelCommand(command)
                         : m_host.runModelCommands({beside, command}, tr("Add Property"))) {
      m_note = note;
      qDebug().noquote() << QStringLiteral("Added property %1/%2 (%3)%4")
                                .arg(m_set->text().trimmed(), key, type,
                                     command.contains(QStringLiteral("decimals"))
                                         ? QStringLiteral(" with %1 decimals").arg(decimals)
                                         : QString());
      accept();
      return;
    }
    m_error->setText(mitcad::modelMessage(m_host.lastError()));
    qDebug().noquote() << QStringLiteral("Add property %1 refused: %2").arg(key, logname::text(m_host.lastError()));
  }

  DocumentHost& m_host;
  const PrintKeyTable& m_keys;
  QString m_occurrence;
  QString m_note;
  QComboBox* m_level;
  QLineEdit* m_set;
  QLineEdit* m_key;
  QComboBox* m_type;
  QLineEdit* m_value;
  QComboBox* m_decimals;
  QLabel* m_error;
};

// Decimals… of a property's row (mitcad#4791), or of `count` rows
// (mitcad#7004): its own decimals, or Automatic: the design's Decimals
// `design` when it has them (mitcad#5675, shown as `Automatic (3)`), else as
// many as the value has.
class PropertyDecimalsDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::PropertyDecimalsDialog)

public:
  PropertyDecimalsDialog(const QString& key, int count, int current, int design, QWidget* parent) : QDialog(parent) {
    setWindowTitle(count > 1 ? tr("Decimals of %n Properties", nullptr, count) : tr("Decimals of %1").arg(key));
    auto* form = new QFormLayout(this);
    m_choice = decimalsChoice(current, design);
    m_choice->setObjectName(QStringLiteral("propertyDecimalsChoice"));
    m_choice->setToolTip(tr("Automatic: the design's Decimals when it has them, else as many as the value has"));
    form->addRow(tr("Decimals"), m_choice);
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    buttons->button(QDialogButtonBox::Ok)->setObjectName(QStringLiteral("propertyDecimalsOk"));
    form->addRow(buttons);
    mac::styleDialogButtons(buttons, nullptr, true);
    mac::styleDialog(this);
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    m_choice->setFocus();
  }

  // The decimals chosen; -1 for Automatic.
  int decimals() const { return m_choice->currentData().toInt(); }

private:
  QComboBox* m_choice;
};

// Type… of a property's row, or of `count` rows (mitcad#7004): one of the
// standard types or of the design's own (`own`: name and base type).
class PropertyTypeDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::PropertyTypeDialog)

public:
  PropertyTypeDialog(const QString& key, int count, const QString& current, const QList<QPair<QString, QString>>& own,
                     QWidget* parent)
      : QDialog(parent) {
    setWindowTitle(count > 1 ? tr("Type of %n Properties", nullptr, count) : tr("Type of %1").arg(key));
    auto* form = new QFormLayout(this);
    m_choice = new QComboBox;
    m_choice->setObjectName(QStringLiteral("propertyTypeChoice"));
    m_choice->setAccessibleName(tr("Type"));
    m_choice->setToolTip(tr("The values are kept: a value has to fit the type"));
    for (const PropertyChoice& type : propertyTypeChoices(own)) {
      m_choice->addItem(type.text, type.value);
      m_choice->setItemData(m_choice->count() - 1, type.base, kBaseRole);
    }
    m_choice->setCurrentIndex(std::max(0, m_choice->findData(current)));
    form->addRow(tr("Type"), m_choice);
    auto* buttons = new QDialogButtonBox(QDialogButtonBox::Ok | QDialogButtonBox::Cancel);
    buttons->button(QDialogButtonBox::Ok)->setObjectName(QStringLiteral("propertyTypeOk"));
    form->addRow(buttons);
    mac::styleDialogButtons(buttons, nullptr, true);
    mac::styleDialog(this);
    connect(buttons, &QDialogButtonBox::accepted, this, &QDialog::accept);
    connect(buttons, &QDialogButtonBox::rejected, this, &QDialog::reject);
    m_choice->setFocus();
  }

  // The type chosen, by its stored name, and its base type.
  QString type() const { return m_choice->currentData().toString(); }
  QString base() const { return m_choice->currentData(kBaseRole).toString(); }

private:
  static constexpr int kBaseRole = Qt::UserRole + 1;

  QComboBox* m_choice;
};

// A property's value as `set_property` takes it for a type based on `base`
// (mitcad#7004): the stored value when the base type stays, a number
// without its label and unrounded for another kind of number, else as it is
// written or shown.
QJsonValue valueForType(const QVariantMap& property, const QString& base) {
  const QString from = property.value(QStringLiteral("base")).toString();
  const QVariant value = property.value(QStringLiteral("value"));
  if (from == base) {
    return QJsonValue::fromVariant(value);
  }
  const QString written = property.value(QStringLiteral("written")).toString();
  if (!written.isEmpty()) {
    return written;
  }
  if (from == QStringLiteral("number") && base != QStringLiteral("text")) {
    return QString::number(value.toDouble(), 'g', QLocale::FloatingPointShortest);
  }
  const QString plain = property.value(QStringLiteral("edit_text")).toString();
  return plain.isEmpty() ? property.value(QStringLiteral("text")).toString() : plain;
}

// Property Types: the design's own types, defined and removed here.
class PropertyTypesDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::PropertyTypesDialog)

public:
  PropertyTypesDialog(DocumentHost& host, QWidget* parent) : QDialog(parent), m_host(host) {
    setWindowTitle(tr("Property Types"));
    resize(520, 360);
    auto* layout = new QVBoxLayout(this);
    m_list = new QListWidget;
    layout->addWidget(m_list, 1);
    auto* form = new QFormLayout;
    m_name = new QLineEdit;
    // The base types in words, each item's data the stored name
    // (mitcad#5598).
    m_base = new QComboBox;
    m_base->setObjectName(QStringLiteral("propertyTypesBase"));
    for (const PropertyChoice& type : propertyTypeChoices()) {
      m_base->addItem(type.text, type.value);
    }
    m_values = new QLineEdit;
    m_values->setPlaceholderText(tr("Allowed values, separated by commas (any when empty)"));
    m_unit = new QLineEdit;
    m_unit->setPlaceholderText(tr("A quantity's unit (m, deg, kg) or a number's label"));
    m_description = new QLineEdit;
    form->addRow(tr("Name"), m_name);
    form->addRow(tr("Base type"), m_base);
    form->addRow(tr("Values"), m_values);
    form->addRow(tr("Unit"), m_unit);
    form->addRow(tr("Description"), m_description);
    layout->addLayout(form);
    m_error = new QLabel;
    m_error->setWordWrap(true);
    setErrorStyleSheet(m_error);
    layout->addWidget(m_error);
    auto* buttons = new QDialogButtonBox;
    auto* define = new QPushButton(tr("Define"));
    auto* remove = new QPushButton(tr("Remove"));
    auto* close = new QPushButton(tr("Close"));
    for (QPushButton* button : {define, remove, close}) {
      button->setAutoDefault(false);
    }
#ifdef MITCAD_MAC_UI
    auto* controls = new QHBoxLayout;
    controls->setSpacing(0);
    controls->addWidget(define);
    controls->addWidget(remove);
    controls->addStretch(1);
    layout->insertLayout(1, controls);
#else
    buttons->addButton(define, QDialogButtonBox::ResetRole);
    buttons->addButton(remove, QDialogButtonBox::ResetRole);
#endif
    mac::styleListButtons(define, remove);
    mac::stylePreview(m_list);
    buttons->addButton(close, QDialogButtonBox::RejectRole);
    layout->addWidget(buttons);
    mac::styleDialogButtons(buttons, close);
    mac::styleDialog(this);
    connect(define, &QPushButton::clicked, this, &PropertyTypesDialog::define);
    connect(remove, &QPushButton::clicked, this, &PropertyTypesDialog::remove);
    connect(close, &QPushButton::clicked, this, &QDialog::accept);
    load();
  }

private:
  void load() {
    m_list->clear();
    try {
      const QJsonObject answer =
          m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("property_types")}});
      for (const QJsonValue& value : answer.value(QStringLiteral("types")).toArray()) {
        const QJsonObject type = value.toObject();
        auto* item = new QListWidgetItem(propertyTypeRow(type), m_list);
        item->setData(Qt::UserRole, text(type, "name"));
        item->setToolTip(text(type, "description"));
      }
    } catch (const std::exception& e) {
      m_error->setText(mitcad::modelMessage(e.what()));
    }
  }

  void define() {
    const QString name = m_name->text().trimmed();
    const QString base = m_base->currentData().toString();
    QJsonArray values;
    for (const QString& value : m_values->text().split(QLatin1Char(','), Qt::SkipEmptyParts)) {
      if (!value.trimmed().isEmpty()) {
        values.append(propertyTypedUnits(value.trimmed(), base));
      }
    }
    QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("define_property_type")},
                        {QStringLiteral("name"), name},
                        {QStringLiteral("base"), base},
                        {QStringLiteral("values"), values},
                        {QStringLiteral("description"), m_description->text().trimmed()}};
    if (!m_unit->text().trimmed().isEmpty()) {
      // A unit typed with ² and ³ as the list shows them (mitcad#5598).
      command.insert(QStringLiteral("unit"), propertyTypedUnits(m_unit->text().trimmed(), base));
    }
    if (m_host.runModelCommand(command)) {
      m_error->clear();
      qDebug().noquote() << QStringLiteral("Property type defined: %1 (%2)").arg(name, base);
      m_name->clear();
      m_values->clear();
      m_unit->clear();
      m_description->clear();
    } else {
      m_error->setText(mitcad::modelMessage(m_host.lastError()));
      qDebug().noquote() << QStringLiteral("Property type %1 refused: %2").arg(name, logname::text(m_host.lastError()));
    }
    load();
  }

  void remove() {
    QListWidgetItem* item = m_list->currentItem();
    if (item == nullptr) {
      return;
    }
    const QString name = item->data(Qt::UserRole).toString();
    if (m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("remove_property_type")},
                                {QStringLiteral("name"), name}})) {
      m_error->clear();
      qDebug().noquote() << QStringLiteral("Property type removed: %1").arg(name);
    } else {
      m_error->setText(mitcad::modelMessage(m_host.lastError()));
    }
    load();
  }

  DocumentHost& m_host;
  QListWidget* m_list;
  QLineEdit* m_name;
  QComboBox* m_base;
  QLineEdit* m_values;
  QLineEdit* m_unit;
  QLineEdit* m_description;
  QLabel* m_error;
};

} // namespace

PropertySetsDialog::PropertySetsDialog(DocumentHost& host, QWidget* parent) : QDialog(parent), m_host(host) {
  setWindowTitle(tr("Property Sets"));
  setWindowIcon(themeIcon(QStringLiteral("property-sets")));
  resize(720, 480);
  auto* layout = new QVBoxLayout(this);

  auto* top = new QHBoxLayout;
  m_title = new QLabel;
  m_title->setWordWrap(true); // long names go on under each other (mitcad#7662)
  m_computed = new QCheckBox(tr("Computed values"));
  m_computed->setToolTip(tr("Also the values worked out from the design: volume, area, mass, length, thickness"));
  m_computed->setChecked(true);
  // The design's number formats of property values (mitcad#4791): its
  // Decimals of masses, areas and volumes, the one Physical Properties
  // shows too, and its Thousands separator.
  auto* decimalsLabel = new QLabel(tr("Decimals"));
  m_decimals = decimalsChoice(-1);
  m_decimals->setObjectName(QStringLiteral("propertySetsDecimals"));
  m_decimals->setToolTip(tr("Decimals of masses, areas, volumes and of stored values on Automatic, saved with the design"));
  decimalsLabel->setBuddy(m_decimals);
  m_thousands = new QCheckBox(tr("Thousands separator"));
  m_thousands->setObjectName(QStringLiteral("propertySetsThousands"));
  m_thousands->setToolTip(
      tr("Group the digits of property values from 1000 up in title blocks and bills of materials"));
  top->addWidget(m_title, 1);
  top->addWidget(decimalsLabel);
  top->addWidget(m_decimals);
  top->addSpacing(12);
  top->addWidget(m_thousands);
  top->addSpacing(12);
  top->addWidget(m_computed);
  layout->addLayout(top);

  // After the key's event: the change builds the rows again.
  m_table = new PropertyTable([this](QTreeWidgetItem* item, int column) { edit(item, column); },
                              [this] { afterEventWhenIdle(m_host, this, [this] { removeProperties(); }); });
  m_table->setObjectName(QStringLiteral("propertySetsTable"));
  m_table->setColumnCount(4);
  m_table->setHeaderLabels({tr("Property"), tr("Value"), tr("Type"), tr("Source")});
  m_table->setEditTriggers(QAbstractItemView::NoEditTriggers);
  m_table->setAlternatingRowColors(true);
  m_table->setUniformRowHeights(true);
  m_table->header()->setStretchLastSection(false);
  // The names whole (mitcad#655): the column as wide as they are.
  m_table->header()->setSectionResizeMode(kKey, QHeaderView::ResizeToContents);
  m_table->header()->setSectionResizeMode(kValue, QHeaderView::Stretch);
  m_table->header()->resizeSection(kType, 110);
  m_table->header()->resizeSection(kSource, 130);
  layout->addWidget(m_table, 1);

  m_message = new QLabel;
  m_message->setWordWrap(true);
  setErrorStyleSheet(m_message);
  layout->addWidget(m_message);

  auto* buttons = new QDialogButtonBox;
  m_add = new QPushButton(themeIcon(QStringLiteral("add")), tr("Add…"));
  m_add->setToolTip(tr("Add a property to one of the levels"));
  m_remove = new QPushButton(themeIcon(QStringLiteral("delete")), tr("Remove"));
  m_types = new QPushButton(tr("Types…"));
  m_types->setToolTip(tr("The design's own property types: allowed values, unit, description"));
  m_forms = new QPushButton(tr("Property Forms…"));
  m_forms->setObjectName(QStringLiteral("propertySetsForms"));
  m_forms->setToolTip(tr("Fill in the properties of a saved form at once"));
  m_close = new QPushButton(tr("Close"));
  for (QPushButton* button : {m_add, m_remove, m_types, m_forms, m_close}) {
    button->setAutoDefault(false);
  }
#ifdef MITCAD_MAC_UI
  auto* controls = new QHBoxLayout;
  controls->setSpacing(0);
  controls->addWidget(m_add);
  controls->addWidget(m_remove);
  controls->addStretch(1);
  layout->insertLayout(2, controls);
#else
  buttons->addButton(m_add, QDialogButtonBox::ResetRole);
  buttons->addButton(m_remove, QDialogButtonBox::ResetRole);
#endif
  mac::styleListButtons(m_add, m_remove);
  mac::styleListTree(m_table);
  buttons->addButton(m_types, QDialogButtonBox::ActionRole);
  buttons->addButton(m_forms, QDialogButtonBox::ActionRole);
  buttons->addButton(m_close, QDialogButtonBox::RejectRole);
  layout->addWidget(buttons);
  mac::styleDialogButtons(buttons, m_close);
  mac::styleDialog(this);

  connect(m_close, &QPushButton::clicked, this, &QDialog::accept);
  connect(m_forms, &QPushButton::clicked, this, &PropertySetsDialog::openForms);
  connect(m_add, &QPushButton::clicked, this, &PropertySetsDialog::addProperty);
  connect(m_remove, &QPushButton::clicked, this, &PropertySetsDialog::removeProperties);
  connect(m_types, &QPushButton::clicked, this, &PropertySetsDialog::editTypes);
  connect(m_computed, &QCheckBox::toggled, this, &PropertySetsDialog::refresh);
  connect(m_decimals, &QComboBox::currentIndexChanged, this, &PropertySetsDialog::designDecimalsChosen);
  connect(m_thousands, &QCheckBox::toggled, this, &PropertySetsDialog::thousandsToggled);
  // Decimals… (mitcad#4791), Type… and Remove (mitcad#7004) of the rows.
  m_table->setContextMenuPolicy(Qt::CustomContextMenu);
  connect(m_table, &QWidget::customContextMenuRequested, this, &PropertySetsDialog::rowMenu);
  connect(m_table, &QTreeWidget::itemDoubleClicked, this, [this](QTreeWidgetItem* item, int column) {
    // A double click on Edit or ↺ is theirs alone: it never also opens the
    // value's editor (mitcad#827).
    if (item != nullptr && column == kValue) {
      const QPoint at = m_table->viewport()->mapFromGlobal(QCursor::pos());
      for (const auto& place : glyphsOf(m_table, item, kValue)) {
        if (place.second.contains(at)) {
          return;
        }
      }
    }
    edit(item, column);
  });
  connect(m_table, &QTreeWidget::itemChanged, this, &PropertySetsDialog::cellEdited);
  connect(m_table, &QTreeWidget::itemSelectionChanged, this, &PropertySetsDialog::updateButtons);
  // A print profile opens a drop-down of the choosable items (mitcad#655): a
  // click on it, or F2. Edit and ↺ after a value are the delegate's.
  m_table->setItemDelegateForColumn(
      kValue,
      new PrintValueDelegate(
          m_table,
          [this](QWidget* parent, const QModelIndex& index) -> QWidget* {
            const QModelIndex first = index.sibling(index.row(), kKey);
            const QString set = first.data(kSetRole).toString();
            const QString kind = first.data(kProfileRole).toString();
            if (!kind.isEmpty()) {
              const QString project = m_host.projectFolder();
              const QVector<LibraryItem> items = queryLibraryItems(m_host.model(), kind, project);
              const QString chosen = first.data(kPropertyRole).toMap().value(QStringLiteral("key")).toString();
              auto* combo = new ProfileCombo(parent);
              combo->setProperty("printField", true);
              // Opaque over the row's text and glyphs (mitcad#827).
              combo->setAutoFillBackground(true);
              if (chosen.isEmpty()) {
                combo->addItem(tr("Slicer default"), QString());
              }
              // By name, no places, as in 3D Print (mitcad#655); processes
              // under their printers, the level's printer's first, when one
              // names a printer (mitcad#1216).
              QStringList levelPrinter;
              if (kind == QStringLiteral("process")) {
                const QString printerId = first.data(kPropertyRole).toMap().value(QStringLiteral("printer")).toString();
                const QVector<LibraryItem> printers = queryLibraryItems(m_host.model(), QStringLiteral("printer"), project);
                if (const LibraryItem* printer = findDesignCopy(printers, printerId)) {
                  levelPrinter = printerNames(*printer);
                }
              }
              const QVector<ProfilePickerRow> rows = profilePickerRows(items, kind, levelPrinter);
              const bool grouped = kind == QStringLiteral("process") &&
                                   std::any_of(rows.cbegin(), rows.cend(),
                                               [](const ProfilePickerRow& row) { return !row.group.isEmpty(); });
              if (grouped) {
                QString heading;
                for (const ProfilePickerRow& row : rows) {
                  if (row.group != heading) {
                    addComboHeading(combo, row.group);
                    heading = row.group;
                  }
                  combo->addItem(row.name, row.key);
                }
              } else {
                for (const LibraryItem& item : items) {
                  combo->addItem(item.name, item.key());
                }
              }
              combo->setCurrentIndex(std::max(0, combo->findData(chosen)));
              QStringList names;
              for (int at = 0; at < combo->count(); ++at) {
                names << combo->itemText(at);
              }
              qDebug().noquote() << QStringLiteral("Property sets profile list: %1 (current %2)")
                                        .arg(names.join(QStringLiteral(" | ")))
                                        .arg(combo->currentIndex());
              connect(combo, &QComboBox::activated, this, [this, combo, items, set, project, chosen](int at) {
                const QString key = combo->itemData(at).toString();
                const LibraryItem* item = findItem(items, key);
                if (key == chosen || item == nullptr) {
                  return;
                }
                QJsonObject fields;
                nameItem(fields, *item, project, QStringLiteral("value"));
                setPrint(set, QStringLiteral("profile"), fields, item->name);
              });
              // The list closed, with a choice (set above, later) or
              // without one: the editor ends, none is left over the row
              // (mitcad#827).
              combo->closed = [this, combo] {
                if (combo->property("closing").toBool() || !combo->isVisible()) {
                  return;
                }
                combo->setProperty("closing", true);
                qDebug().noquote() << QStringLiteral("Property sets profile list closed");
                emit static_cast<PrintValueDelegate*>(m_table->itemDelegateForColumn(kValue))
                    ->closeEditor(combo, QAbstractItemDelegate::NoHint);
              };
              if (!nativeDialogsActive()) {
                QTimer::singleShot(0, combo, [combo] { combo->showPopup(); });
              }
              return combo;
            }
            return nullptr;
          },
          // A left click on a print row's value cell: a glyph's action, or
          // the value's own (mitcad#827). One action per click, decided by
          // where the click is, after the view has handled it.
          [this](const QModelIndex& index, const QString& glyph) {
            const QModelIndex first = index.sibling(index.row(), kKey);
            if (first.data(kLevelRole).toString() != QStringLiteral("print")) {
              return;
            }
            const QString set = first.data(kSetRole).toString();
            const QString name = first.data(kNameRole).toString();
            const QString owner = first.data(kOwnerRole).toString();
            const QString kind = first.data(kProfileRole).toString();
            const QString chosen = first.data(kPropertyRole).toMap().value(QStringLiteral("key")).toString();
            if (glyph.isEmpty()) {
              // The value: Material opens Materials, Own settings the
              // level's own values, any other its editor.
              const QPersistentModelIndex row(first);
              afterEventWhenIdle(m_host, this, [this, row, name, owner] {
                if (name == QStringLiteral("material")) {
                  openPrintMaterial();
                } else if (name == QStringLiteral("own_settings")) {
                  openLevelOwnSettings(owner);
                } else if (row.isValid()) {
                  editPrint(static_cast<PropertyTable*>(m_table)->itemOf(row));
                }
              });
              return;
            }
            qDebug().noquote() << QStringLiteral("Property sets print %1/%2 %3").arg(set, name, glyph);
            afterEventWhenIdle(m_host, this, [this, set, name, owner, kind, chosen, glyph] {
              if (glyph == QStringLiteral("clear")) {
                setPrint(set, name, QJsonObject(), QString());
              } else if (name == QStringLiteral("own_settings")) {
                // Own settings: this level's own process values in the
                // settings form (mitcad#655); Process's pencil opens the
                // process.
                openLevelOwnSettings(owner);
              } else if (!kind.isEmpty()) {
                // Printer and Process: the profile chosen.
                if (openProfile) {
                  openProfile(kind, chosen);
                }
              } else {
                openPrintMaterial();
              }
            });
          },
          [this](const QModelIndex& index, const QString& typed) { return enteredAsItWas(index, typed); }));
  // The cells' places again when the Value column changes its width (the
  // window resized, the names' column grown, mitcad#827).
  connect(m_table->header(), &QHeaderView::sectionResized, this,
          [this] { QTimer::singleShot(0, this, &PropertySetsDialog::logLayout); });
  // The cells' places again when the table scrolls (the print settings
  // below the levels, mitcad#640).
  connect(m_table->verticalScrollBar(), &QScrollBar::valueChanged, this,
          [this] { QTimer::singleShot(0, this, &PropertySetsDialog::logLayout); });
  // Typing a key's first letters goes to its row; F2 edits it.
  m_table->setFocus();
}

void PropertySetsDialog::setTarget(const PropertyTarget& target) {
  m_newTarget = m_newTarget || target.body != m_target.body || target.occurrence != m_target.occurrence ||
                target.component != m_target.component;
  m_target = target;
  m_message->clear();
  refresh();
}

void PropertySetsDialog::say(const QString& message, bool error) {
  if (error) {
    setErrorStyleSheet(m_message);
  } else {
    m_message->setStyleSheet(QString());
  }
  m_message->setText(message);
}

QString PropertySetsDialog::rowName(const QTreeWidgetItem* item) {
  return QStringLiteral("%1 %2/%3")
      .arg(item->data(kKey, kLevelRole).toString(), item->data(kKey, kSetRole).toString(),
           item->data(kKey, kNameRole).toString());
}

void PropertySetsDialog::refresh() {
  if (m_target.isEmpty()) {
    return;
  }
  QJsonObject query{{QStringLiteral("query"), QStringLiteral("property_sets")},
                    {QStringLiteral("computed"), m_computed->isChecked()}};
  if (!m_target.body.isEmpty()) {
    query.insert(QStringLiteral("body"), m_target.body);
  }
  if (!m_target.occurrence.isEmpty()) {
    query.insert(QStringLiteral("occurrence"), m_target.occurrence);
  }
  if (!m_target.component.isEmpty()) {
    query.insert(QStringLiteral("component"), m_target.component);
  }
  try {
    m_answer = m_host.model().queryObject(query);
  } catch (const std::exception& e) {
    // The item is gone (deleted, rolled back): nothing to show.
    say(mitcad::modelMessage(e.what()));
    m_answer = QJsonObject();
  }
  // The design's number formats (mitcad#4791), as Physical Properties may
  // have changed them.
  try {
    const QJsonObject format =
        m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("physical_decimals")}});
    const QJsonValue decimals = format.value(QStringLiteral("decimals"));
    const QSignalBlocker quietDecimals(m_decimals);
    const QSignalBlocker quietThousands(m_thousands);
    m_decimals->setCurrentIndex(
        std::max(0, m_decimals->findData(decimals.isDouble() ? std::clamp(decimals.toInt(), 0, kMaxDecimals) : -1)));
    m_thousands->setChecked(format.value(QStringLiteral("thousands_separator")).toBool());
  } catch (const std::exception&) {
    // As they were.
  }
  const QString formatLog = QStringLiteral("Property sets format: decimals %1, thousands separator %2")
                                .arg(m_decimals->currentText(),
                                     m_thousands->isChecked() ? QStringLiteral("on") : QStringLiteral("off"));
  if (isVisible() && formatLog != m_loggedFormat) {
    m_loggedFormat = formatLog;
    qDebug().noquote() << formatLog;
  }
  // Folded sets stay folded.
  QSet<QString> folded;
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    if (!(*it)->isExpanded() && (*it)->childCount() > 0) {
      folded.insert((*it)->data(kKey, kLevelRole).toString() + QLatin1Char('|') +
                    (*it)->data(kKey, kSetRole).toString());
    }
  }
  // Another target's levels open at their top: the row current in the last
  // one is not sought out, so the new body's own rows stay in sight.
  const bool newTarget = std::exchange(m_newTarget, false);
  QString current;
  if (QTreeWidgetItem* item = m_table->currentItem(); item != nullptr && !newTarget) {
    current = rowName(item);
  }
  // So do the selected rows, when they are others than the current one
  // alone (mitcad#7004).
  QSet<QString> selected;
  if (!newTarget) {
    const QList<QTreeWidgetItem*> items = m_table->selectedItems();
    for (const QTreeWidgetItem* item : items) {
      if (!item->data(kKey, kNameRole).toString().isEmpty()) {
        selected.insert(rowName(item));
      }
    }
  }
  m_building = true;
  m_table->clear();
  QStringList rows;
  QStringList titles;
  const QJsonArray levels = m_answer.value(QStringLiteral("levels")).toArray();
  for (const QJsonValue& levelValue : levels) {
    const QJsonObject level = levelValue.toObject();
    const QString kind = text(level, "level");
    const QString owner = text(level, "owner");
    // A body by its name alone, not "Body Body1" (mitcad#655); the root as
    // the Browser names it (mitcad#5575).
    const QString title = propertyLevelTitle(level);
    titles << title;
    auto* top = new QTreeWidgetItem(m_table, {title});
    top->setData(kKey, kLevelRole, kind);
    top->setFirstColumnSpanned(true);
    QFont bold = top->font(kKey);
    bold.setBold(true);
    top->setFont(kKey, bold);
    const QJsonArray sets = level.value(QStringLiteral("sets")).toArray();
    if (sets.isEmpty()) {
      auto* none = new QTreeWidgetItem(top, {tr("No properties")});
      none->setFirstColumnSpanned(true);
      none->setDisabled(true);
    }
    for (const QJsonValue& setValue : sets) {
      const QJsonObject set = setValue.toObject();
      const QString setName = text(set, "name");
      // The `Print` sets are what Print settings edits: not
      // listed twice (mitcad#655).
      if (setName == QStringLiteral("Print Printer") || setName == QStringLiteral("Print Process") ||
          setName == QStringLiteral("Print Filament") || setName.startsWith(QStringLiteral("Print Slicer"))) {
        continue;
      }
      auto* group = new QTreeWidgetItem(top, {setName});
      group->setData(kKey, kLevelRole, kind);
      group->setData(kKey, kSetRole, setName);
      group->setFirstColumnSpanned(true);
      for (const QJsonValue& propertyValue : set.value(QStringLiteral("properties")).toArray()) {
        const QJsonObject property = propertyValue.toObject();
        // The material is shown once, in Print settings (mitcad#655): not
        // again among the computed values.
        if (property.value(QStringLiteral("read_only")).toBool() && text(property, "key") == QStringLiteral("Material")) {
          continue;
        }
        auto* row = new QTreeWidgetItem(group);
        // A print setting shows its plain name, its key in the tooltip
        // (mitcad#640).
        const QString plain = text(property, "name");
        row->setText(kKey, plain.isEmpty() ? text(property, "key") : plain);
        if (!plain.isEmpty()) {
          row->setToolTip(kKey, text(property, "key"));
        }
        // In the interface's words (mitcad#5575): units with ² and ³, the
        // type and the source named as the user knows them.
        const QString base = text(property, "base");
        row->setText(kValue, propertyShownValue(property));
        row->setText(kType, propertyTypeLabel(text(property, "type")));
        row->setText(kSource, propertySourceText(property));
        row->setData(kKey, kLevelRole, kind);
        row->setData(kKey, kOwnerRole, owner);
        row->setData(kKey, kSetRole, setName);
        row->setData(kKey, kNameRole, text(property, "key"));
        row->setData(kKey, kPropertyRole, property.toVariantMap());
        const bool readOnly = property.value(QStringLiteral("read_only")).toBool();
        if (!readOnly) {
          row->setFlags(row->flags() | Qt::ItemIsEditable);
        } else {
          // Read-only (a computed value): the secondary text, at the text
          // contrast on both themes (mitcad#5603; the disabled text's grey
          // read 3.4 to 4.0:1), not a disabled control's.
          row->setForeground(kValue, themeColor(ColorRole::TextSecondary, palette()));
        }
        if (property.contains(QStringLiteral("source_value"))) {
          row->setToolTip(kSource, tr("%1 gave %2").arg(propertySourceLabel(text(property, "source")),
                                                         propertyShownUnits(text(property, "source_value"), base)));
          row->setToolTip(kValue, row->toolTip(kSource));
        }
        // A value that refers to other values (mitcad#4504): shown filled
        // in, written so in its tooltip, with what it names that is not
        // there.
        const QString written = text(property, "written");
        if (!written.isEmpty()) {
          QStringList tip{tr("Written as %1").arg(written)};
          const QString warning = text(property, "warning");
          if (!warning.isEmpty()) {
            tip << mitcad::modelMessage(warning);
            row->setIcon(kValue, themeIcon(QStringLiteral("warning")));
          }
          if (!row->toolTip(kValue).isEmpty()) {
            tip << row->toolTip(kValue);
          }
          row->setToolTip(kValue, tip.join(QLatin1Char('\n')));
        }
        if (text(property, "type") != text(property, "base")) {
          row->setToolTip(kType, tr("Own type, based on %1").arg(propertyTypeLabel(base)));
        }
        if (rowName(row) == current) {
          m_table->setCurrentItem(row);
        }
        // The log keeps the model's words.
        QString logged =
            QStringLiteral("%1 = %2 (%3)").arg(rowName(row), text(property, "text"), propertySourceLog(property));
        // Its own decimals (mitcad#4791), said in the value's tooltip too.
        if (property.value(QStringLiteral("decimals")).isDouble()) {
          const int own = property.value(QStringLiteral("decimals")).toInt();
          logged += QStringLiteral(" decimals %1").arg(own);
          const QString tip = tr("Its own decimals: %1").arg(own);
          row->setToolTip(kValue, row->toolTip(kValue).isEmpty() ? tip : row->toolTip(kValue) + QLatin1Char('\n') + tip);
        }
        if (!written.isEmpty()) {
          logged += QStringLiteral(" written %1").arg(written);
          if (property.contains(QStringLiteral("missing"))) {
            logged += QStringLiteral(", missing");
          }
        }
        rows << logged;
      }
      group->setExpanded(!folded.contains(kind + QLatin1Char('|') + setName));
    }
    top->setExpanded(true);
  }
  addPrintSettings(levels, folded, current, rows);
  if (selected != QSet<QString>{current}) {
    auto* table = static_cast<PropertyTable*>(m_table);
    QList<QPersistentModelIndex> again;
    for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
      if (!(*it)->data(kKey, kNameRole).toString().isEmpty() && selected.contains(rowName(*it))) {
        again.append(QPersistentModelIndex(table->indexOf(*it, kKey)));
      }
    }
    table->selectRows(again);
  }
  createNativePrintCells();
  m_title->setText(breakableText(titles.join(QStringLiteral(" · "))));
  // The window names what it was opened for (mitcad#7662): a new target and
  // a rename both come here. An item that is gone keeps its name there.
  if (!levels.isEmpty() || newTarget) {
    setWindowTitle(propertySetsTitle(levels));
  }
  m_building = false;
  updateButtons();
  if (isVisible()) {
    const QString logged = rows.join(QLatin1Char('\n'));
    if (logged != m_loggedRows) {
      m_loggedRows = logged;
      qDebug().noquote() << QStringLiteral("Property sets of %1: %2 properties")
                                .arg(titles.join(QStringLiteral(", ")))
                                .arg(rows.size());
      for (const QString& row : std::as_const(rows)) {
        qDebug().noquote() << QStringLiteral("Property sets row: %1").arg(row);
      }
    }
  }
  if (newTarget) {
    m_table->scrollToTop();
  }
  QTimer::singleShot(0, this, &PropertySetsDialog::logLayout);
}

void PropertySetsDialog::createNativePrintCells() {
  if (!nativeDialogsActive()) {
    return;
  }
  auto* delegate = static_cast<PrintValueDelegate*>(m_table->itemDelegateForColumn(kValue));
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    QTreeWidgetItem* row = *it;
    if (row->data(kKey, kLevelRole).toString() != QStringLiteral("print") ||
        row->data(kKey, kNameRole).toString().isEmpty()) {
      continue;
    }
    const QPersistentModelIndex index(static_cast<PropertyTable*>(m_table)->indexOf(row, kValue));
    const QString id = QStringLiteral("native.properties.%1.%2.%3")
        .arg(row->data(kKey, kOwnerRole).toString(), row->data(kKey, kSetRole).toString(),
             row->data(kKey, kNameRole).toString());
    row->setData(kKey, NativeControlIdentifierRole, id);
    auto* cell = new QWidget;
    auto* layout = new QHBoxLayout(cell);
    layout->setContentsMargins(2, 0, 2, 0);
    layout->setSpacing(4);
    QWidget* editor = nullptr;
    if (row->flags().testFlag(Qt::ItemIsEditable) && !row->data(kKey, kProfileRole).toString().isEmpty()) {
      editor = delegate->createEditor(cell, QStyleOptionViewItem(), index);
      delegate->setEditorData(editor, index);
      editor->setObjectName(id + QStringLiteral(".value"));
    } else if (!row->data(kKey, kGlyphsRole).toStringList().isEmpty()) {
      auto* value = new QPushButton(row->text(kValue), cell);
      value->setFlat(true);
      value->setObjectName(id + QStringLiteral(".value"));
      connect(value, &QPushButton::clicked, this, [delegate, index] {
        if (index.isValid()) { delegate->activate(index, QString()); }
      });
      editor = value;
    } else {
      // A colour's swatch beside its name, as the tree's icon (mitcad#1080);
      // set by hand, it has no name and would leave the cell empty.
      const QIcon icon = row->icon(kValue);
      if (!icon.isNull()) {
        auto* swatch = new QLabel(cell);
        swatch->setObjectName(id + QStringLiteral(".swatch"));
        swatch->setPixmap(icon.pixmap(uiIconSize(18, 12)));
        layout->addWidget(swatch);
      }
      auto* caption = new QLabel(row->text(kValue), cell);
      caption->setObjectName(id + QStringLiteral(".value"));
      caption->setFont(row->font(kValue));
      if (row->foreground(kValue).style() != Qt::NoBrush) {
        QPalette palette = caption->palette();
        palette.setColor(QPalette::WindowText, row->foreground(kValue).color());
        caption->setPalette(palette);
      }
      editor = caption;
    }
    layout->addWidget(editor, 1);
    const QStringList actions = row->data(kKey, kGlyphsRole).toStringList();
    for (const QString& action : actions) {
      auto* button = new QToolButton(cell);
      button->setObjectName(id + QLatin1Char('.') + action);
      button->setAutoRaise(true);
      const bool clear = action == QStringLiteral("clear");
      button->setText(clear ? QStringLiteral("↺") : tr("Edit"));
      button->setToolTip(clear ? tr("Restore the inherited value") : tr("Edit the selected settings"));
      if (!clear) { button->setIcon(themeIcon(QStringLiteral("edit"))); }
      connect(button, &QToolButton::clicked, this, [delegate, index, action] {
        if (index.isValid()) { delegate->activate(index, action); }
      });
      layout->addWidget(button);
    }
    m_table->setItemWidget(row, kValue, cell);
  }
}

void PropertySetsDialog::addPrintSettings(const QJsonArray& levels, const QSet<QString>& folded,
                                          const QString& current, QStringList& rows) {
  m_printWidgets.clear();
  if (levels.isEmpty()) {
    return;
  }
  // Edits set the most specific level's own values.
  const QString owner = text(levels.first().toObject(), "owner");
  const QString project = m_host.projectFolder();
  QJsonObject print;
  try {
    print = m_host.model().queryObject(printSettingsQuery(owner, m_target.occurrence));
    if (m_keys.isEmpty()) {
      m_keys = PrintKeyTable(m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("print_keys")}}));
    }
  } catch (const std::exception&) {
    // Shown without what could not be asked.
  }
  if (print.isEmpty()) {
    return;
  }
  // A plate has one printer (mitcad#655): it is chosen and set at the root
  // only; below it the printer is shown read only, the process can still
  // be overridden.
  const bool rootLevel = owner == QStringLiteral("C0");
  auto* top = new QTreeWidgetItem(m_table, {tr("Print settings")});
  top->setData(kKey, kLevelRole, QStringLiteral("print"));
  top->setFirstColumnSpanned(true);
  QFont bold = top->font(kKey);
  bold.setBold(true);
  top->setFont(kKey, bold);
  // Where a value comes from (mitcad#655): the profile's, the material's or
  // the owner's name in words, the icon of its kind beside it.
  const auto sourceOf = [](const QJsonObject& value) {
    const QString from = text(value, "from");
    if (from == QStringLiteral("profile")) {
      return std::make_pair(QStringLiteral("settings"), text(value, "profile_name"));
    }
    if (from == QStringLiteral("material")) {
      // A built-in material's name as the language shows it (mitcad#1689).
      return std::make_pair(QStringLiteral("material"),
                            shownMaterialName(text(value, "material"), text(value, "material_name")));
    }
    // The print plate the body prints on (mitcad#1050).
    if (from == QStringLiteral("plate")) {
      return std::make_pair(QStringLiteral("print-plates"), text(value, "owner_name"));
    }
    const QString level = text(value, "level");
    return std::make_pair(level == QStringLiteral("body")         ? QStringLiteral("body")
                          : level == QStringLiteral("occurrence") ? QStringLiteral("insert-component")
                                                                  : QStringLiteral("component"),
                          text(value, "owner_name"));
  };
  // The log's source text, as before.
  const auto fromText = [](const QJsonObject& value) {
    const QString from = text(value, "from");
    if (from == QStringLiteral("profile")) {
      return tr("profile %1 (%2)").arg(text(value, "profile_name"), text(value, "owner_name"));
    }
    if (from == QStringLiteral("material")) {
      return tr("material %1").arg(text(value, "material_name"));
    }
    return tr("%1 %2").arg(text(value, "level"), text(value, "owner_name"));
  };
  // A value of the level shown: bold on a tinted row (mitcad#655: more
  // than the weight of the font tells it), with ↺ after it.
  QColor ownTint = palette().color(QPalette::Highlight);
  ownTint.setAlpha(40);
  const auto own = [this, ownTint](QTreeWidgetItem* row) {
    QFont font = row->font(kKey);
    font.setBold(true);
    row->setFont(kKey, font);
    row->setFont(kValue, font);
    for (int column = 0; column < m_table->columnCount(); ++column) {
      row->setBackground(column, ownTint);
    }
  };
  const std::pair<const char*, QString> sets[] = {{"printer", QStringLiteral("Print Printer")},
                                                  {"process", QStringLiteral("Print Process")},
                                                  {"filament", QStringLiteral("Print Filament")}};
  // A material's appearance: what its unset filament colour shows.
  QString lookName;
  QColor lookColor;
  for (const auto& entry : sets) {
    const QString kind = QString::fromLatin1(entry.first);
    const QString& setName = entry.second;
    const QJsonObject block = print.value(kind).toObject();
    const bool filament = kind == QStringLiteral("filament");
    const bool readOnly = filament || (kind == QStringLiteral("printer") && !rootLevel);
    // One word for the material everywhere (mitcad#655).
    auto* group = new QTreeWidgetItem(top, {kind == QStringLiteral("printer")   ? tr("Printer")
                                            : kind == QStringLiteral("process") ? tr("Process")
                                                                                : tr("Material")});
    group->setData(kKey, kLevelRole, QStringLiteral("print"));
    group->setData(kKey, kSetRole, setName);
    group->setData(kKey, kOwnerRole, owner);
    group->setData(kKey, kPropertyRole, QVariantMap{{QStringLiteral("inherited"), true},
                                                    {QStringLiteral("read_only"), true}});
    if (filament) {
      // The material, plain; a click on it or Edit opens Materials.
      const QJsonObject material = block.value(QStringLiteral("material")).toObject();
      // A built-in material's name as the language shows it (mitcad#1689).
      group->setText(kValue, shownMaterialName(text(material, "id"), text(material, "name")));
      group->setToolTip(kValue, group->text(kValue)); // whole where elided (mitcad#827)
      // Its name once, in the value (mitcad#655): the Source column does
      // not repeat it. Its appearance names an unset filament colour.
      try {
        for (const QJsonValue& value : m_host.model().queryArray(QStringLiteral("materials"))) {
          if (text(value.toObject(), "id") == text(material, "id")) {
            const QVector<Appearance> looks = appearancesOf(m_host.model().queryArray(QStringLiteral("appearances")));
            if (const Appearance* look = findAppearance(looks, text(value.toObject(), "appearance"))) {
              lookName = look->name;
              lookColor = look->displayColor;
            }
          }
        }
      } catch (const std::exception&) {
        // Without the appearance's name.
      }
      group->setData(kKey, kNameRole, QStringLiteral("material"));
      group->setData(kKey, kGlyphsRole, QStringList{QStringLiteral("edit")});
      rows << QStringLiteral("print %1/material = %2").arg(setName, text(material, "name"));
    } else {
      // The profile chosen, plain; a click opens the drop-down of the
      // choosable ones, Edit opens Printers and Processes, ↺ takes away a
      // choice of this level.
      const QJsonObject profile = block.value(QStringLiteral("profile")).toObject();
      const QVector<LibraryItem> items = queryLibraryItems(m_host.model(), kind, project);
      const LibraryItem* chosen = findDesignCopy(items, text(profile, "id"));
      group->setText(kValue, chosen != nullptr ? chosen->name : tr("Slicer default"));
      group->setToolTip(kValue, group->text(kValue)); // whole where elided (mitcad#827)
      group->setData(kKey, kNameRole, QStringLiteral("profile"));
      group->setData(kKey, kProfileRole, kind);
      // The level's printer (its design id): its processes first in the
      // drop-down (mitcad#1216).
      const QString levelPrinter = text(
          print.value(QStringLiteral("printer")).toObject().value(QStringLiteral("profile")).toObject(), "id");
      group->setData(kKey, kPropertyRole,
                     QVariantMap{{QStringLiteral("inherited"), true},
                                 {QStringLiteral("read_only"), true},
                                 {QStringLiteral("key"), chosen != nullptr ? chosen->key() : QString()},
                                 {QStringLiteral("printer"), levelPrinter}});
      QStringList glyphs;
      if (!readOnly) {
        group->setFlags(group->flags() | Qt::ItemIsEditable);
        glyphs << QStringLiteral("edit");
      }
      if (!readOnly && text(profile, "owner") == owner && !profile.isEmpty()) {
        own(group);
        glyphs << QStringLiteral("clear");
      }
      group->setData(kKey, kGlyphsRole, glyphs);
      rows << QStringLiteral("print %1/profile = %2 (%3)")
                  .arg(setName, text(profile, "name"),
                       profile.isEmpty() ? tr("none chosen") : tr("chosen on %1").arg(text(profile, "owner_name")));
      if (readOnly) {
        // Below the root the design's printer in one line, no values
        // (mitcad#655).
        group->setExpanded(false);
        continue;
      }
    }
    // The values under category › sub-group headings, in the key table's
    // order: a summary of what the level prints with (mitcad#655).
    QHash<QString, QJsonObject> byKey;
    for (const QJsonValue& value : block.value(QStringLiteral("values")).toArray()) {
      byKey.insert(text(value.toObject(), "key"), value.toObject());
    }
    // While the level prints 100 % infill, or has an Infill Zone of it, in a
    // pattern that does not work at it: what to do (mitcad#7761). The
    // pattern's row says it, and is there also when nothing sets a pattern.
    const PrintKey* pattern = m_keys.fullInfillPattern();
    QString patternWarning;
    if (pattern != nullptr && pattern->set == kind && pattern->fullInfillLimits(designDialectOf(m_host.model()))) {
      const bool full = isFullInfill(byKey.value(pattern->fullInfill.density).value(QStringLiteral("value")));
      if (full || hasFullInfillZone(print)) {
        patternWarning =
            fullInfillWarning(*pattern, byKey.value(pattern->key).value(QStringLiteral("value")), !full);
      }
    }
    const QVector<const PrintKey*> keys = m_keys.keys(kind);
    QString shownGroup;
    QStringList ownNames; // the own process values below the root, by plain name
    // Below the root (mitcad#655): the process lists its own values only;
    // what a body or a component sets of its own goes under a row Own
    // settings of its own, the owner as Source. The root has none: its
    // values are the process.
    QTreeWidgetItem* ownRow =
        kind == QStringLiteral("process") && !rootLevel ? new QTreeWidgetItem(top, {tr("Own settings")}) : nullptr;
    for (const PrintCategory& category : m_keys.layout(kind)) {
      for (const PrintGroup& sub : category.groups) {
        for (const PrintKey* key : keys) {
          // A value per slicer (a preset's name) is not shown, as in the
          // form, nor the filament's density: the material's (mitcad#655).
          const bool hidden = key->perDialect || key->key == QStringLiteral("filament_density");
          const bool warns = !patternWarning.isEmpty() && key->key == pattern->key;
          if (hidden || m_keys.categoryOf(*key) != category.id || m_keys.groupOf(*key) != sub.id ||
              (!byKey.contains(key->key) && !warns)) {
            continue;
          }
          const QJsonObject value = byKey.value(key->key);
          const bool ownValue = ownRow != nullptr && text(value, "from") == QStringLiteral("property") &&
                                text(value, "owner") != QStringLiteral("C0");
          if (!ownValue && shownGroup != category.id + QLatin1Char('/') + sub.id) {
            // One heading line per category › group (mitcad#655), not a
            // branch: the values follow it.
            shownGroup = category.id + QLatin1Char('/') + sub.id;
            const QString title = category.title == sub.title ? category.title
                                                              : QStringLiteral("%1 › %2").arg(category.title, sub.title);
            auto* heading = new QTreeWidgetItem(group, {title});
            heading->setFirstColumnSpanned(true);
            heading->setFlags(Qt::ItemIsEnabled);
            // A heading, not a value (mitcad#655): small and bold on a band
            // of the row's whole width.
            QFont headingFont = heading->font(kKey);
            headingFont.setBold(true);
            if (headingFont.pointSizeF() > 0.0) {
              headingFont.setPointSizeF(headingFont.pointSizeF() * 0.9);
            }
            heading->setFont(kKey, headingFont);
            for (int column = 0; column < m_table->columnCount(); ++column) {
              heading->setBackground(column, palette().color(QPalette::AlternateBase));
            }
          }
          const QJsonValue raw = value.value(QStringLiteral("value"));
          const QString shown = raw.isUndefined() ? tr("Slicer default") : printValueText(*key, raw);
          auto* row = new QTreeWidgetItem(ownValue ? ownRow : group);
          row->setText(kKey, key->name);
          if (key->kind == PrintKey::Kind::Color) {
            // A colour as a swatch with a border and its name, never its
            // code (mitcad#655): unset, the appearance's, which is exported.
            const QColor color = raw.isUndefined() ? lookColor : QColor(raw.toString());
            QPixmap swatch(18, 12);
            swatch.fill(Qt::transparent);
            {
              QPainter painter(&swatch);
              painter.setBrush(color.isValid() ? QBrush(color) : QBrush(Qt::NoBrush));
              painter.setPen(QColor(140, 140, 140));
              painter.drawRect(0, 0, 17, 11);
            }
            row->setIcon(kValue, QIcon(swatch));
            const bool look = !lookName.isEmpty() && (raw.isUndefined() || color == lookColor);
            row->setText(kValue, look ? lookName : (raw.isUndefined() ? shown : QString()));
          } else {
            row->setText(kValue, shown);
          }
          // A source only where it differs from the group's (mitcad#655): an
          // owner that sets it, this level too ("Body1", on the tinted row);
          // the profile's and the material's are the group's.
          const QString from = text(value, "from");
          if (!value.isEmpty() && from == QStringLiteral("property")) {
            const auto [icon, name] = sourceOf(value);
            row->setText(kSource, name);
            row->setIcon(kSource, themeIcon(icon));
            if (ownValue && !ownNames.contains(key->name)) {
              ownNames << key->name;
            }
          }
          if (value.isEmpty()) {
            // Unset: the placeholder's grey and italic, as the editors' Slicer
            // default; a computed value elsewhere is grey upright.
            row->setForeground(kValue, palette().color(QPalette::PlaceholderText));
            QFont unset = row->font(kValue);
            unset.setItalic(true);
            row->setFont(kValue, unset);
          }
          row->setData(kKey, kLevelRole, QStringLiteral("print"));
          row->setData(kKey, kOwnerRole, owner);
          row->setData(kKey, kSetRole, setName);
          row->setData(kKey, kNameRole, key->key);
          QVariantMap cellProperty{{QStringLiteral("read_only"), true},
                                   {QStringLiteral("inherited"), true},
                                   {QStringLiteral("text"), shown},
                                   {QStringLiteral("value"), raw.toVariant()}};
          row->setData(kKey, kPropertyRole, cellProperty);
          // A summary (mitcad#655): the values are edited in the settings
          // form, Edit… on Process (the level's own) or Materials; this
          // level's own values stand out.
          if (!filament && text(value, "from") == QStringLiteral("property") && text(value, "owner") == owner) {
            own(row);
          }
          if (rowName(row) == current) {
            m_table->setCurrentItem(row);
          }
          if (!value.isEmpty()) {
            rows << QStringLiteral("%1 = %2 (%3)").arg(rowName(row), shown, fromText(value));
          }
          if (warns) {
            // The sign beside the value and the words on the line under it,
            // whole in the tooltip where they are longer than the table.
            row->setIcon(kValue, themeIcon(QStringLiteral("warning")));
            row->setToolTip(kValue, patternWarning);
            row->setData(kValue, Qt::AccessibleDescriptionRole, patternWarning);
            auto* words = new QTreeWidgetItem(row->parent(), {patternWarning});
            words->setFirstColumnSpanned(true);
            words->setFlags(Qt::ItemIsEnabled);
            words->setForeground(kKey, themeColor(ColorRole::WarningText, palette()));
            words->setToolTip(kKey, patternWarning);
            rows << QStringLiteral("%1 warns: %2").arg(rowName(row), patternWarning);
          }
        }
      }
    }
    group->setExpanded(!folded.contains(QStringLiteral("print|") + setName));
    if (ownRow != nullptr) {
      // "Own settings: Walls", whose pencil opens the level's own values
      // in the settings form (mitcad#655); the values under it.
      ownRow->setText(kValue, ownNames.isEmpty()     ? tr("None")
                              : ownNames.size() > 2 ? tr("%1 settings").arg(ownNames.size())
                                                    : ownNames.join(QStringLiteral(", ")));
      if (ownNames.isEmpty()) {
        ownRow->setForeground(kValue, palette().color(QPalette::PlaceholderText));
      }
      ownRow->setData(kKey, kLevelRole, QStringLiteral("print"));
      ownRow->setData(kKey, kSetRole, setName);
      ownRow->setData(kKey, kOwnerRole, owner);
      ownRow->setData(kKey, kNameRole, QStringLiteral("own_settings"));
      ownRow->setData(kKey, kPropertyRole, QVariantMap{{QStringLiteral("inherited"), true},
                                                       {QStringLiteral("read_only"), true}});
      ownRow->setData(kKey, kGlyphsRole, QStringList{QStringLiteral("edit")});
      rows << QStringLiteral("print %1/own_settings = %2").arg(setName, ownRow->text(kValue));
      ownRow->setExpanded(true);
    }
  }
  top->setExpanded(true);
}

void PropertySetsDialog::openLevelOwnSettings(const QString& owner) {
  if (!openOwnSettings) {
    return;
  }
  const QJsonObject level = m_answer.value(QStringLiteral("levels")).toArray().first().toObject();
  openOwnSettings(owner, text(level, "name"), m_target.occurrence);
}

void PropertySetsDialog::openPrintMaterial() {
  if (!openMaterial) {
    return;
  }
  if (!m_target.body.isEmpty()) {
    openMaterial({m_target.body}, QString());
    return;
  }
  // A component, or the component of the occurrence shown.
  for (const QJsonValue& value : m_answer.value(QStringLiteral("levels")).toArray()) {
    if (text(value.toObject(), "level") == QStringLiteral("component")) {
      openMaterial({}, text(value.toObject(), "owner"));
      return;
    }
  }
}

void PropertySetsDialog::editPrint(QTreeWidgetItem* item) {
  if (item == nullptr || item->data(kKey, kProfileRole).toString().isEmpty() ||
      !(item->flags() & Qt::ItemIsEditable)) {
    return;
  }
  m_table->editItem(item, kValue);
  qDebug().noquote() << QStringLiteral("Editing property %1").arg(rowName(item));
}

void PropertySetsDialog::setPrint(const QString& set, const QString& key, const QJsonObject& fields,
                                  const QString& shown) {
  const QString owner =
      text(m_answer.value(QStringLiteral("levels")).toArray().first().toObject(), "owner");
  const QString name = QStringLiteral("print %1/%2").arg(set, key);
  // The model command rebuilds the table and its editors: later.
  afterEventWhenIdle(m_host, this, [this, set, key, fields, shown, owner, name] {
    QJsonObject command{{QStringLiteral("owner"), owner},
                        {QStringLiteral("set"), set},
                        {QStringLiteral("key"), key}};
    const QJsonValue given = fields.value(QStringLiteral("value"));
    const bool clear = given.isUndefined() || given.isNull();
    command.insert(QStringLiteral("cmd"), clear ? QStringLiteral("remove_property") : QStringLiteral("set_property"));
    for (auto it = fields.begin(); it != fields.end() && !clear; ++it) {
      command.insert(it.key(), it.value());
    }
    if (m_host.runModelCommand(command)) {
      m_message->clear();
      qDebug().noquote() << (clear ? QStringLiteral("Property %1 cleared").arg(name)
                                   : QStringLiteral("Property %1 set: %2").arg(name, shown));
    } else {
      // By the plain name, never the raw key (mitcad#655).
      const QString plain = m_keys.plainName(key);
      say(QStringLiteral("%1: %2").arg(plain.isEmpty() ? tr("Profile") : plain,
                                       m_keys.plainText(mitcad::modelMessage(m_host.lastError()))));
      qDebug().noquote() << QStringLiteral("Property %1: %2 refused: %3")
                                .arg(name, shown, logname::text(m_host.lastError()));
    }
    refresh();
  });
}

void PropertySetsDialog::edit(QTreeWidgetItem* item, int /*column*/) {
  if (item != nullptr && item->data(kKey, kLevelRole).toString() == QStringLiteral("print")) {
    editPrint(item);
    return;
  }
  if (item == nullptr || item->data(kKey, kNameRole).toString().isEmpty()) {
    return;
  }
  m_editing.clear();
  const QVariantMap property = item->data(kKey, kPropertyRole).toMap();
  if (property.value(QStringLiteral("read_only")).toBool()) {
    say(tr("%1 is worked out from the design; it cannot be set.").arg(item->text(kKey)));
    return;
  }
  // One of several selected rows: the value is set on all of them
  // (mitcad#7004).
  if (const QList<PropertyRow> rows = rowsWith(item, isSettable); rows.size() > 1) {
    m_editing = rows;
    qDebug().noquote() << QStringLiteral("Editing %1 properties together").arg(rows.size());
  }
  QStringList choices = property.value(QStringLiteral("choices")).toStringList();
  if (choices.isEmpty() && property.value(QStringLiteral("base")).toString() == QStringLiteral("boolean")) {
    choices = {QStringLiteral("yes"), QStringLiteral("no")};
  }
  if (!choices.isEmpty()) {
    editChoice(item, choices);
    return;
  }
  m_table->editItem(item, kValue);
  qDebug().noquote() << QStringLiteral("Editing property %1").arg(rowName(item));
}

void PropertySetsDialog::editChoice(QTreeWidgetItem* item, const QStringList& choices) {
  auto* combo = new QComboBox;
  // Shown with their units as the cell shows them (mitcad#5575), each the
  // value as the model reads it in its data.
  const QVariantMap property = item->data(kKey, kPropertyRole).toMap();
  const QString base = property.value(QStringLiteral("base")).toString();
  for (const QString& choice : choices) {
    combo->addItem(propertyShownUnits(choice, base), choice);
  }
  // The choices are the values as written (mitcad#4791: not rounded).
  const QString plain = property.value(QStringLiteral("edit_text")).toString();
  const QString value = property.value(QStringLiteral("text")).toString();
  combo->setCurrentIndex(std::max(0, combo->findData(plain.isEmpty() ? value : plain)));
  m_table->setItemWidget(item, kValue, combo);
  const QString name = rowName(item);
  const QString owner = item->data(kKey, kOwnerRole).toString();
  const QString set = item->data(kKey, kSetRole).toString();
  const QString key = item->data(kKey, kNameRole).toString();
  // The model command rebuilds the table, this combo box too: not while
  // it is still handling its change.
  // For several rows also the value this row has already, chosen for the
  // others (mitcad#7004).
  const QList<PropertyRow> together = std::exchange(m_editing, {});
  const auto chose = together.isEmpty() ? &QComboBox::currentIndexChanged : &QComboBox::activated;
  connect(combo, chose, this, [this, combo, name, owner, set, key, together](int) {
    const QString chosen = combo->currentData().toString();
    // The rebuild deletes the combo box: the keyboard that chose in it goes
    // on in the table, not in the next widget of the window (typing a row's
    // name and F2 after a choice reached nothing, mitcad#2248).
    const bool keyboard = combo->hasFocus();
    if (!together.isEmpty()) {
      setValues(together, chosen);
      if (keyboard) {
        afterEventWhenIdle(m_host, this, [this] { m_table->setFocus(Qt::OtherFocusReason); });
      }
      return;
    }
    afterEventWhenIdle(m_host, this, [this, name, owner, set, key, chosen, keyboard] {
      QJsonObject command{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                          {QStringLiteral("owner"), owner},
                          {QStringLiteral("set"), set},
                          {QStringLiteral("key"), key},
                          {QStringLiteral("value"), chosen}};
      if (m_host.runModelCommand(command)) {
        m_message->clear();
        qDebug().noquote() << QStringLiteral("Property %1 chosen: %2").arg(name, chosen);
      } else {
        say(QStringLiteral("%1: %2").arg(key, mitcad::modelMessage(m_host.lastError())));
        qDebug().noquote() << QStringLiteral("Property %1: %2 refused: %3")
                                  .arg(name, chosen, logname::text(m_host.lastError()));
      }
      refresh();
      if (keyboard) {
        m_table->setFocus(Qt::OtherFocusReason);
      }
    });
  });
  qDebug().noquote() << QStringLiteral("Editing property %1 as a choice: %2")
                            .arg(name, choices.join(QStringLiteral(" | ")));
  // After the view has placed it.
  QTimer::singleShot(100, combo, [this, combo] {
    if (parentWidget() == nullptr || !combo->isVisible()) {
      return;
    }
    const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
    const QPoint at = combo->mapToGlobal(combo->rect().center()) - origin;
    qDebug().noquote() << QStringLiteral("Property sets choice at %1,%2").arg(at.x()).arg(at.y());
  });
  combo->setFocus();
}

bool PropertySetsDialog::leftAsItWas(const QTreeWidgetItem* item, const QString& given) {
  const QVariantMap property = propertyOf(item);
  const QString typed = given.trimmed();
  // A value that refers to others left as written (mitcad#4504).
  const QString written = property.value(QStringLiteral("written")).toString();
  if (!written.isEmpty() && typed == written.trimmed()) {
    return true;
  }
  // Units are shown with ² and ³ (mitcad#5575): what is typed is compared
  // as shown.
  const QString base = property.value(QStringLiteral("base")).toString();
  const QString shownTyped = propertyShownUnits(propertyTypedUnits(typed, base), base);
  // A number shown rounded or grouped left as its value (mitcad#4791).
  const QString plain = property.value(QStringLiteral("edit_text")).toString();
  return (!plain.isEmpty() && shownTyped == propertyShownUnits(plain.trimmed(), base)) ||
         shownTyped == propertyShownValue(QJsonObject::fromVariantMap(property));
}

void PropertySetsDialog::cellEdited(QTreeWidgetItem* item, int column) {
  if (m_building || column != kValue || item->data(kKey, kNameRole).toString().isEmpty() ||
      item->data(kKey, kLevelRole).toString() == QStringLiteral("print")) {
    return;
  }
  const QList<PropertyRow> editing = std::exchange(m_editing, {});
  const QString typed = item->text(kValue).trimmed();
  if (leftAsItWas(item, typed)) {
    // Shown as before again, nothing set.
    m_building = true;
    item->setText(kValue, propertyShownValue(QJsonObject::fromVariantMap(propertyOf(item))));
    m_building = false;
    return;
  }
  const PropertyRow row = rowOf(item);
  const bool together = std::any_of(editing.cbegin(), editing.cend(),
                                    [&row](const PropertyRow& one) { return one.name == row.name; });
  setValues(together ? editing : QList<PropertyRow>{row}, typed);
}

bool PropertySetsDialog::enteredAsItWas(const QModelIndex& index, const QString& typed) {
  const QTreeWidgetItem* item = static_cast<PropertyTable*>(m_table)->itemOf(index);
  // An empty value left empty never empties the others.
  if (item == nullptr || typed.trimmed().isEmpty() || !leftAsItWas(item, typed)) {
    return false;
  }
  const QString name = rowName(item);
  QList<PropertyRow> others = std::exchange(m_editing, {});
  const qsizetype count = others.size();
  others.removeIf([&name](const PropertyRow& one) { return one.name == name; });
  if (others.isEmpty() || others.size() == count) {
    return false;
  }
  setValues(others, typed.trimmed());
  return true;
}

PropertySetsDialog::PropertyRow PropertySetsDialog::rowOf(const QTreeWidgetItem* item) {
  const QVariantMap property = propertyOf(item);
  const QString key = item->data(kKey, kNameRole).toString();
  return PropertyRow{rowName(item),
                     key,
                     item->data(kKey, kOwnerRole).toString(),
                     item->data(kKey, kSetRole).toString(),
                     key,
                     property.value(QStringLiteral("base")).toString(),
                     property};
}

QList<PropertySetsDialog::PropertyRow> PropertySetsDialog::rowsWith(const QTreeWidgetItem* item, RowTest takes) const {
  if (!item->isSelected()) {
    return takes(item) ? QList<PropertyRow>{rowOf(item)} : QList<PropertyRow>();
  }
  QList<PropertyRow> rows;
  QHash<QString, int> keys;
  // In the table's order, whatever the order they were selected in.
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    if (!(*it)->isSelected() || !takes(*it)) {
      continue;
    }
    PropertyRow row = rowOf(*it);
    ++keys[row.key];
    const QTreeWidgetItem* set = (*it)->parent();
    const QTreeWidgetItem* level = set != nullptr ? set->parent() : nullptr;
    if (level != nullptr) {
      row.label = QStringLiteral("%1 › %2 › %3").arg(level->text(kKey), row.set, row.key);
    }
    rows.append(row);
  }
  // By its key where no other row has it.
  for (PropertyRow& row : rows) {
    if (keys.value(row.key) == 1) {
      row.label = row.key;
    }
  }
  return rows;
}

bool PropertySetsDialog::runTogether(const QList<PropertyRow>& rows, const QJsonArray& commands, const QString& step,
                                     const QString& what) {
  if (m_host.runModelCommands(commands, step)) {
    m_message->clear();
    QStringList names;
    for (const PropertyRow& row : rows) {
      names << row.name;
    }
    qDebug().noquote() << QStringLiteral("Properties %1 (%2): %3")
                              .arg(what, QString::number(rows.size()), names.join(QStringLiteral(", ")));
    return true;
  }
  if (m_host.lastCancelled()) {
    say(tr("The change was canceled."));
    qDebug().noquote() << QStringLiteral("Properties %1 cancelled").arg(what);
    return false;
  }
  const QString reason = mitcad::modelMessage(m_host.lastError());
  const int at = m_host.refusedCommand();
  const bool known = at >= 0 && at < rows.size();
  say(known ? QStringLiteral("%1: %2").arg(rows.at(at).label, reason) : reason);
  qDebug().noquote() << QStringLiteral("Properties %1 refused, none changed: %2: %3")
                            .arg(what, known ? rows.at(at).name : QString(),
                                 logname::text(m_host.lastError()));
  return false;
}

int PropertySetsDialog::takenNumber(const QList<PropertyRow>& rows, const QString& typed) const {
  const auto isNumber = [](const PropertyRow& row) {
    return row.key.compare(QStringLiteral("Part number"), Qt::CaseInsensitive) == 0;
  };
  if (typed.trimmed().isEmpty() || std::none_of(rows.cbegin(), rows.cend(), isNumber)) {
    return -1;
  }
  const std::shared_ptr<build::ProjectBomHost> project = m_host.projectBom();
  if (!project || project->root.isEmpty() || !project->partNumbers) {
    return -1;
  }
  const QJsonObject numbering = project->partNumbers();
  if (!numbering.value(QStringLiteral("numbering")).isObject()) {
    return -1;
  }
  QVector<QJsonObject> listed;
  try {
    for (const QJsonValue& value : m_host.model()
                                       .queryObject({{QStringLiteral("query"), QStringLiteral("parts_list")},
                                                     {QStringLiteral("equal_parts"), true}})
                                       .value(QStringLiteral("rows"))
                                       .toArray()) {
      listed.append(value.toObject());
    }
  } catch (const std::exception&) {
    // The saved designs' numbers only.
  }
  QVector<build::NumberUse> uses =
      build::numberUses(numbering.value(QStringLiteral("numbers")).toArray(), listed, project->currentPath);
  for (int i = 0; i < static_cast<int>(rows.size()); ++i) {
    if (!isNumber(rows.at(i))) {
      continue;
    }
    if (build::otherUse(uses, typed, project->currentPath, rows.at(i).owner) != nullptr) {
      return i;
    }
    // The next row's part would be the second with it, unless it is an equal
    // library part.
    const auto own = std::find_if(uses.cbegin(), uses.cend(), [&](const build::NumberUse& use) {
      return use.design == project->currentPath && use.owner == rows.at(i).owner;
    });
    const QString equal = own == uses.cend() ? QString() : own->equal;
    uses.append(build::NumberUse{project->currentPath, rows.at(i).owner, typed, QString(), equal});
  }
  return -1;
}

void PropertySetsDialog::setValues(const QList<PropertyRow>& rows, const QString& given) {
  // A part number another part of the project has, refused while the
  // project numbers its parts (mitcad#3538).
  if (const int taken = takenNumber(rows, given); taken >= 0) {
    const QString reason =
        tr("Another part of the project has the number %1: give this part another one.").arg(given.trimmed());
    say(rows.size() > 1 ? QStringLiteral("%1: %2").arg(rows.at(taken).label, reason) : reason);
    qDebug().noquote()
        << QStringLiteral("Property %1: %2 refused: the number is taken").arg(rows.at(taken).name, given);
    afterEventWhenIdle(m_host, this, [this] { refresh(); });
    return;
  }
  // The model command refreshes the window, this table too: not while the
  // table is still handling its edit.
  afterEventWhenIdle(m_host, this, [this, rows, given] {
    QJsonArray commands;
    for (const PropertyRow& row : rows) {
      // With each row's own type: units typed with ² and ³ as the model
      // reads them ("mm^2").
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                                  {QStringLiteral("owner"), row.owner},
                                  {QStringLiteral("set"), row.set},
                                  {QStringLiteral("key"), row.key},
                                  {QStringLiteral("value"), propertyTypedUnits(given, row.base)}});
    }
    if (rows.size() > 1) {
      runTogether(rows, commands, tr("Set Properties"), QStringLiteral("set: %1").arg(given));
    } else {
      const PropertyRow& row = rows.first();
      const QString typed = propertyTypedUnits(given, row.base);
      if (m_host.runModelCommand(commands.first().toObject())) {
        m_message->clear();
        qDebug().noquote() << QStringLiteral("Property %1 set: %2").arg(row.name, typed);
      } else {
        say(QStringLiteral("%1: %2").arg(row.key, mitcad::modelMessage(m_host.lastError())));
        qDebug().noquote() << QStringLiteral("Property %1: %2 refused: %3")
                                  .arg(row.name, typed, logname::text(m_host.lastError()));
      }
    }
    refresh();
  });
}

void PropertySetsDialog::designDecimalsChosen() {
  const int chosen = m_decimals->currentData().toInt();
  qDebug().noquote() << QStringLiteral("Property sets decimals: %1").arg(m_decimals->currentText());
  // The design's (mitcad#3189): Physical Properties and the title blocks
  // take them too; one undo step.
  if (!m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("set_physical_decimals")},
                               {QStringLiteral("decimals"),
                                chosen < 0 ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen)}})) {
    say(mitcad::modelMessage(m_host.lastError()));
  }
  refresh();
}

void PropertySetsDialog::thousandsToggled(bool on) {
  qDebug().noquote() << QStringLiteral("Property sets thousands separator: %1")
                            .arg(on ? QStringLiteral("on") : QStringLiteral("off"));
  if (!m_host.runModelCommand(
          {{QStringLiteral("cmd"), QStringLiteral("set_thousands_separator")}, {QStringLiteral("on"), on}})) {
    say(mitcad::modelMessage(m_host.lastError()));
  }
  refresh();
}

void PropertySetsDialog::rowMenu(const QPoint& at) {
  QTreeWidgetItem* item = m_table->itemAt(at);
  if (item == nullptr || !isProperty(item)) {
    return;
  }
  // The menu is the selected rows' when it opens on one of them, else its
  // own row's alone (mitcad#7004).
  if (!item->isSelected()) {
    m_table->setCurrentItem(item);
  }
  // Stored numbers, quantities or texts (mitcad#5675) of this level: a
  // computed, an inherited or a library's value has none of its own.
  QList<PropertyRow> decimalRows = rowsWith(item, hasOwnDecimals);
  QList<PropertyRow> typeRows = rowsWith(item, isStored);
  // The dialogs open with the clicked row's own choice.
  const QString clicked = rowName(item);
  const auto isOther = [&clicked](const PropertyRow& row) { return row.name != clicked; };
  std::stable_partition(decimalRows.begin(), decimalRows.end(), std::not_fn(isOther));
  std::stable_partition(typeRows.begin(), typeRows.end(), std::not_fn(isOther));
  QMenu menu(this);
  QStringList disabled;
  const auto add = [&menu, &disabled](const QString& label, bool enabled, const QString& why) {
    QAction* action = menu.addAction(label);
    action->setEnabled(enabled);
    if (!enabled) {
      action->setToolTip(why);
      disabled << label;
    }
    return action;
  };
  QAction* decimals = add(tr("Decimals…"), !decimalRows.isEmpty(),
                          tr("Only a number, quantity or text stored on this level has decimals of its own"));
  QAction* type =
      add(tr("Type…"), !typeRows.isEmpty(), tr("Only a property stored on this level can be given another type"));
  menu.addSeparator();
  QAction* remove =
      add(tr("Remove"), !typeRows.isEmpty(), tr("Only a property stored on this level can be removed"));
  remove->setIcon(themeIcon(QStringLiteral("delete")));
  menu.setToolTipsVisible(true);
  if (!disabled.isEmpty()) {
    qDebug().noquote() << QStringLiteral("Context menu disabled: %1").arg(disabled.join(QStringLiteral(" | ")));
  }
  qDebug().noquote() << QStringLiteral("Context menu: %1 | %2 | %3")
                            .arg(decimals->text(), type->text(), remove->text());
  const QAction* chosen = execMenu(&menu, m_table->viewport()->mapToGlobal(at));
  // After the menu has closed.
  if (chosen == decimals) {
    afterEventWhenReadable(this, [this, decimalRows] { editDecimals(decimalRows); });
  } else if (chosen == type) {
    afterEventWhenReadable(this, [this, typeRows] { editType(typeRows); });
  } else if (chosen == remove) {
    afterEventWhenIdle(m_host, this, [this] { removeProperties(); });
  }
}

void PropertySetsDialog::editDecimals(const QList<PropertyRow>& rows) {
  const PropertyRow first = rows.first();
  const int count = static_cast<int>(rows.size());
  const QVariant current = first.property.value(QStringLiteral("decimals"));
  PropertyDecimalsDialog dialog(first.key, count, current.isValid() ? current.toInt() : -1,
                                m_decimals->currentData().toInt(), this);
  qDebug().noquote() << (count > 1 ? QStringLiteral("Property decimals dialog opened for %1 properties").arg(count)
                                   : QStringLiteral("Property decimals dialog opened for %1").arg(first.name));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const int chosen = dialog.decimals();
  const QString shown = chosen < 0 ? QStringLiteral("automatic") : QString::number(chosen);
  QJsonArray commands;
  for (const PropertyRow& row : rows) {
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                                {QStringLiteral("owner"), row.owner},
                                {QStringLiteral("set"), row.set},
                                {QStringLiteral("key"), row.key},
                                {QStringLiteral("decimals"),
                                 chosen < 0 ? QJsonValue(QJsonValue::Null) : QJsonValue(chosen)}});
  }
  if (count > 1) {
    runTogether(rows, commands, tr("Set Decimals"), QStringLiteral("decimals: %1").arg(shown));
  } else if (m_host.runModelCommand(commands.first().toObject())) {
    m_message->clear();
    qDebug().noquote() << QStringLiteral("Property %1 decimals: %2").arg(first.name, shown);
  } else {
    say(QStringLiteral("%1: %2").arg(first.key, mitcad::modelMessage(m_host.lastError())));
    qDebug().noquote() << QStringLiteral("Property %1 decimals refused: %2")
                              .arg(first.name, logname::text(m_host.lastError()));
  }
  refresh();
}

void PropertySetsDialog::editType(const QList<PropertyRow>& rows) {
  const PropertyRow first = rows.first();
  const int count = static_cast<int>(rows.size());
  PropertyTypeDialog dialog(first.key, count, first.property.value(QStringLiteral("type")).toString(), ownTypes(),
                            this);
  qDebug().noquote() << (count > 1 ? QStringLiteral("Property type dialog opened for %1 properties").arg(count)
                                   : QStringLiteral("Property type dialog opened for %1").arg(first.name));
  prepareModal(&dialog);
  if (execDialog(&dialog) != QDialog::Accepted) {
    return;
  }
  const QString type = dialog.type();
  const QString base = dialog.base();
  QList<PropertyRow> changed;
  QJsonArray commands;
  for (const PropertyRow& row : rows) {
    if (row.property.value(QStringLiteral("type")).toString() == type) {
      continue; // of that type already
    }
    changed.append(row);
    commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("set_property")},
                                {QStringLiteral("owner"), row.owner},
                                {QStringLiteral("set"), row.set},
                                {QStringLiteral("key"), row.key},
                                {QStringLiteral("type"), type},
                                {QStringLiteral("value"), valueForType(row.property, base)}});
  }
  if (changed.isEmpty()) {
    m_message->clear();
    return;
  }
  runTogether(changed, commands, tr("Set Types"), QStringLiteral("type: %1").arg(type));
  refresh();
}

QList<QPair<QString, QString>> PropertySetsDialog::ownTypes() const {
  QList<QPair<QString, QString>> own;
  try {
    const QJsonObject answer =
        m_host.model().queryObject({{QStringLiteral("query"), QStringLiteral("property_types")}});
    for (const QJsonValue& value : answer.value(QStringLiteral("types")).toArray()) {
      own.append({text(value.toObject(), "name"), text(value.toObject(), "base")});
    }
  } catch (const std::exception&) {
    // Standard types only.
  }
  return own;
}

void PropertySetsDialog::addProperty() {
  AddPropertyDialog dialog(m_host, m_answer.value(QStringLiteral("levels")).toArray(), ownTypes(),
                           m_decimals->currentData().toInt(), m_keys, m_target.occurrence, this);
  qDebug().noquote() << "Add Property dialog opened";
  prepareModal(&dialog);
  execDialog(&dialog);
  refresh();
  if (!dialog.note().isEmpty()) {
    say(dialog.note(), false);
    qDebug().noquote() << QStringLiteral("Property sets note: %1").arg(dialog.note());
  }
}

void PropertySetsDialog::removeProperties() {
  QList<PropertyRow> rows;
  int computed = 0;
  int inherited = 0;
  int library = 0;
  int standing = 0;
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    if (!(*it)->isSelected() || !isProperty(*it)) {
      continue;
    }
    const QVariantMap property = propertyOf(*it);
    if (isStored(*it)) {
      rows.append(rowOf(*it));
    } else if (property.value(QStringLiteral("read_only")).toBool()) {
      ++computed;
    } else if (property.value(QStringLiteral("inherited")).toBool()) {
      ++inherited;
    } else if (property.value(QStringLiteral("standing")).toBool()) {
      ++standing;
    } else {
      ++library;
    }
  }
  // How many stay, and why (mitcad#7004).
  QStringList stay;
  if (computed > 0) {
    stay << tr("%n worked out from the design", nullptr, computed);
  }
  if (inherited > 0) {
    stay << tr("%n inherited from the component", nullptr, inherited);
  }
  if (library > 0) {
    stay << tr("%n from a library", nullptr, library);
  }
  if (standing > 0) {
    stay << tr("%n with no value stored", nullptr, standing);
  }
  if (rows.isEmpty() && stay.isEmpty()) {
    return;
  }
  bool removed = true;
  if (rows.size() == 1) {
    const PropertyRow& row = rows.first();
    removed = m_host.runModelCommand({{QStringLiteral("cmd"), QStringLiteral("remove_property")},
                                      {QStringLiteral("owner"), row.owner},
                                      {QStringLiteral("set"), row.set},
                                      {QStringLiteral("key"), row.key}});
    if (removed) {
      m_message->clear();
      qDebug().noquote() << QStringLiteral("Removed property %1").arg(row.name);
    } else {
      say(mitcad::modelMessage(m_host.lastError()));
      qDebug().noquote() << QStringLiteral("Remove property %1 refused: %2")
                                .arg(row.name, logname::text(m_host.lastError()));
    }
  } else if (!rows.isEmpty()) {
    QJsonArray commands;
    for (const PropertyRow& row : rows) {
      commands.append(QJsonObject{{QStringLiteral("cmd"), QStringLiteral("remove_property")},
                                  {QStringLiteral("owner"), row.owner},
                                  {QStringLiteral("set"), row.set},
                                  {QStringLiteral("key"), row.key}});
    }
    removed = runTogether(rows, commands, tr("Remove Properties"), QStringLiteral("removed"));
  }
  if (removed && !stay.isEmpty()) {
    say(tr("Not removed: %1.").arg(stay.join(QStringLiteral(", "))));
    const int kept = computed + inherited + library + standing;
    qDebug().noquote() << QStringLiteral("Properties not removed: %1").arg(kept);
    qDebug().noquote() << QStringLiteral("Property sets message: %1").arg(logname::text(m_message->text()));
  }
  if (!rows.isEmpty()) {
    refresh();
  }
}

void PropertySetsDialog::editTypes() {
  PropertyTypesDialog dialog(m_host, this);
  qDebug().noquote() << "Property Types dialog opened";
  prepareModal(&dialog);
  execDialog(&dialog);
  refresh();
}

void PropertySetsDialog::openForms() {
  PropertyFormsDialog dialog(m_host, m_answer.value(QStringLiteral("levels")).toArray(), this);
  qDebug().noquote() << "Property Forms dialog opened";
  prepareModal(&dialog);
  execDialog(&dialog);
  refresh();
}

void PropertySetsDialog::updateButtons() {
  const QList<QTreeWidgetItem*> items = m_table->selectedItems();
  // Whether Remove has one to remove: a standing row (mitcad#2138) has
  // nothing stored.
  m_remove->setEnabled(std::any_of(items.cbegin(), items.cend(), isStored));
  const qsizetype count = std::count_if(items.cbegin(), items.cend(), isProperty);
  if (!m_building && count != m_loggedSelection) {
    m_loggedSelection = count;
    if (count > 1) {
      qDebug().noquote() << QStringLiteral("Property sets selected: %1 properties").arg(count);
    }
  }
  m_add->setEnabled(!m_answer.value(QStringLiteral("levels")).toArray().isEmpty());
  m_forms->setEnabled(m_add->isEnabled());
}

void PropertySetsDialog::logLayout() {
  if (!uiPlacesLogged()) {
    return;
  }
  if (!isVisible() || parentWidget() == nullptr) {
    return;
  }
  // In the main window's coordinates, as the other logged places.
  const QPoint origin = parentWidget()->window()->mapToGlobal(QPoint(0, 0));
  const auto at = [&origin](QWidget* widget, const QPoint& point) {
    const QPoint global = widget->mapToGlobal(point) - origin;
    return QStringLiteral("%1,%2").arg(global.x()).arg(global.y());
  };
  QStringList lines;
  for (QTreeWidgetItemIterator it(m_table); *it != nullptr; ++it) {
    QTreeWidgetItem* item = *it;
    if (item->data(kKey, kNameRole).toString().isEmpty()) {
      continue;
    }
    const QRect rect = m_table->visualItemRect(item);
    if (!rect.isValid() || !m_table->viewport()->rect().contains(rect.center())) {
      continue;
    }
    const QRect cell(m_table->header()->sectionViewportPosition(kValue), rect.top(),
                     m_table->header()->sectionSize(kValue), rect.height());
    // Edit and ↺ after a print row's value (mitcad#655), where the delegate
    // paints them and takes their clicks (mitcad#827); the value's place is
    // then on its text, before them.
    const GlyphPlaces glyphs = glyphsOf(m_table, item, kValue);
    const QPoint value = glyphs.isEmpty()
                             ? cell.center()
                             : QPoint((cell.left() + glyphs.first().second.left()) / 2, cell.center().y());
    lines << QStringLiteral("Property sets %1 value at %2").arg(rowName(item), at(m_table->viewport(), value));
    for (const auto& [glyph, place] : glyphs) {
      lines << QStringLiteral("Property sets %1 %2 at %3")
                   .arg(rowName(item), glyph, at(m_table->viewport(), place.center()));
    }
  }
  // The Value column's part in sight (mitcad#827): the glyphs lie inside it.
  {
    const int left = m_table->header()->sectionViewportPosition(kValue);
    const int right = std::min(m_table->viewport()->width(), left + m_table->header()->sectionSize(kValue));
    const QPoint from = m_table->viewport()->mapToGlobal(QPoint(std::max(0, left), 0)) - origin;
    const QPoint to = m_table->viewport()->mapToGlobal(QPoint(right, 0)) - origin;
    lines << QStringLiteral("Property sets value column from %1 to %2").arg(from.x()).arg(to.x());
  }
  // The print block's boxes and buttons (mitcad#655).
  for (const auto& [name, widget] : std::as_const(m_printWidgets)) {
    if (widget && widget->isVisible() && m_table->viewport()->rect().contains(
                                             widget->mapTo(m_table->viewport(), widget->rect().center()))) {
      lines << QStringLiteral("Property sets %1 at %2").arg(name, at(widget, widget->rect().center()));
    }
  }
  lines << QStringLiteral("Property sets add at %1").arg(at(m_add, m_add->rect().center()));
  lines << QStringLiteral("Property sets remove at %1").arg(at(m_remove, m_remove->rect().center()));
  lines << QStringLiteral("Property sets types at %1").arg(at(m_types, m_types->rect().center()));
  lines << QStringLiteral("Property sets forms at %1").arg(at(m_forms, m_forms->rect().center()));
  lines << QStringLiteral("Property sets computed at %1").arg(at(m_computed, QPoint(10, m_computed->height() / 2)));
  lines << QStringLiteral("Property sets decimals at %1").arg(at(m_decimals, m_decimals->rect().center()));
  lines << QStringLiteral("Property sets thousands at %1").arg(at(m_thousands, QPoint(10, m_thousands->height() / 2)));
  lines << QStringLiteral("Property sets close at %1").arg(at(m_close, m_close->rect().center()));
  const QString logged = lines.join(QLatin1Char('\n'));
  if (logged != m_logged) {
    m_logged = logged;
    for (const QString& line : std::as_const(lines)) {
      qDebug().noquote() << line;
    }
  }
}

} // namespace mitcad
