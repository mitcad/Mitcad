// SPDX-License-Identifier: MIT
#include "PreferencesRowLayout.hpp"

#include <algorithm>
#include <cstddef>
#include <utility>
#include <vector>

#include <QAbstractButton>
#include <QAbstractItemView>
#include <QAbstractSpinBox>
#include <QBoxLayout>
#include <QCheckBox>
#include <QComboBox>
#include <QDialogButtonBox>
#include <QFontMetrics>
#include <QFormLayout>
#include <QLabel>
#include <QLayoutItem>
#include <QLineEdit>
#include <QList>
#include <QMargins>
#include <QPoint>
#include <QRadioButton>
#include <QScrollArea>
#include <QSizePolicy>
#include <QSlider>
#include <QStyle>
#include <QWidget>

namespace mitcad {
namespace {

// Between the lines of a row where the style gives no spacing of its own.
constexpr int kLineGap = 6;
// The least a line edit and a note under a field keep, in average characters,
// and a slider, in pixels.
constexpr int kLeastEditCharacters = 12;
constexpr int kLeastNoteCharacters = 30;
constexpr int kLeastSlider = 70;

// The settings of a row: their items, without the gaps between them.
using Setting = std::vector<QLayoutItem*>;

std::vector<Setting> settingsOf(const QHBoxLayout& row) {
  std::vector<Setting> settings;
  bool apart = true;
  for (int i = 0; i < row.count(); ++i) {
    QLayoutItem* item = row.itemAt(i);
    if (item->spacerItem() != nullptr) {
      apart = true;
      continue;
    }
    if (item->isEmpty()) {
      continue; // hidden
    }
    QWidget* widget = item->widget();
    const auto* label = qobject_cast<const QLabel*>(widget);
    const bool begins = apart || (label != nullptr && label->buddy() != nullptr) ||
                        qobject_cast<const QCheckBox*>(widget) != nullptr ||
                        qobject_cast<const QRadioButton*>(widget) != nullptr;
    if (begins) {
      settings.emplace_back();
    }
    settings.back().push_back(item);
    apart = false;
  }
  return settings;
}

int heightAt(const QLayoutItem& item, int width) {
  return item.hasHeightForWidth() ? item.heightForWidth(width) : item.sizeHint().height();
}

int lineGapOf(const QWidget* parent) {
  const int spacing =
      parent != nullptr ? parent->style()->pixelMetric(QStyle::PM_LayoutVerticalSpacing, nullptr, parent) : -1;
  return spacing >= 0 ? spacing : kLineGap;
}

Qt::LayoutDirection directionOf(const QWidget* parent) {
  return parent != nullptr ? parent->layoutDirection() : Qt::LeftToRight;
}

int widthOf(const Setting& setting, int within, QSize (QLayoutItem::*size)() const) {
  int width = within * (static_cast<int>(setting.size()) - 1);
  for (const QLayoutItem* item : setting) {
    width += (item->*size)().width();
  }
  return width;
}

// The widths of a setting's items in `room`: their size hints, less where
// they do not fit and can shrink, the widest first.
std::vector<int> itemWidths(const Setting& setting, int within, int room) {
  std::vector<int> widths;
  int over = -room + within * (static_cast<int>(setting.size()) - 1);
  for (const QLayoutItem* item : setting) {
    widths.push_back(item->sizeHint().width());
    over += widths.back();
  }
  std::vector<std::size_t> order(setting.size());
  for (std::size_t i = 0; i < order.size(); ++i) {
    order[i] = i;
  }
  std::stable_sort(order.begin(), order.end(), [&widths](std::size_t a, std::size_t b) { return widths[a] > widths[b]; });
  for (const std::size_t i : order) {
    const int give = std::clamp(widths[i] - setting[i]->minimumSize().width(), 0, std::max(0, over));
    widths[i] -= give;
    over -= give;
  }
  return widths;
}

// A row of a form without a label, whose control stands under the other
// rows' fields: indented so while there is room, and less where the control
// needs the width (QFormLayout would cut it).
class IndentedFieldLayout : public QHBoxLayout {
public:
  explicit IndentedFieldLayout(const QFormLayout* form) : m_form(form) { setContentsMargins(0, 0, 0, 0); }

  QSize sizeHint() const override {
    const QSize size = QHBoxLayout::sizeHint();
    return {size.width() + labelColumn(QWIDGETSIZE_MAX), size.height()};
  }
  int heightForWidth(int width) const override {
    const int height = QHBoxLayout::heightForWidth(width - indentAt(width));
    return height >= 0 ? height : QHBoxLayout::sizeHint().height();
  }
  int minimumHeightForWidth(int width) const override {
    const int height = QHBoxLayout::minimumHeightForWidth(width - indentAt(width));
    return height >= 0 ? height : QHBoxLayout::minimumSize().height();
  }
  void setGeometry(const QRect& rect) override {
    const int indent = indentAt(rect.width());
    const bool mirrored = directionOf(parentWidget()) == Qt::RightToLeft;
    QHBoxLayout::setGeometry(rect.adjusted(mirrored ? 0 : indent, 0, mirrored ? -indent : 0, 0));
  }

private:
  // The form's label column at `width` with the space after it: of the labels
  // that stand beside their fields there.
  int labelColumn(int width) const {
    int column = 0;
    for (int row = 0; row < m_form->rowCount(); ++row) {
      const QLayoutItem* label = m_form->itemAt(row, QFormLayout::LabelRole);
      const QLayoutItem* field = m_form->itemAt(row, QFormLayout::FieldRole);
      if (label == nullptr || label->isEmpty() || field == nullptr) {
        continue;
      }
      if (label->sizeHint().width() + field->minimumSize().width() <= width) {
        column = std::max(column, label->sizeHint().width());
      }
    }
    return column > 0 ? column + std::max(0, m_form->horizontalSpacing()) : 0;
  }
  int indentAt(int width) const {
    int needed = QHBoxLayout::minimumSize().width();
    if (const QWidget* parent = parentWidget()) {
      // A wrapped note keeps a readable width.
      needed = std::max(needed, std::min(QHBoxLayout::sizeHint().width(),
                                         kLeastNoteCharacters * parent->fontMetrics().averageCharWidth()));
    }
    return std::clamp(width - needed, 0, labelColumn(width));
  }

  const QFormLayout* m_form;
};

// Puts `made` where `old`, a layout in `parent`, is; false when the parent is
// of a kind Preferences does not use for rows. `old` is out of it then, and
// the caller's.
bool putInPlaceOf(QLayout* parent, QLayout* old, QLayout* made) {
  const int index = parent->indexOf(old);
  if (index < 0) {
    return false;
  }
  if (auto* form = qobject_cast<QFormLayout*>(parent)) {
    int row = 0;
    QFormLayout::ItemRole role = QFormLayout::FieldRole;
    form->getItemPosition(index, &row, &role);
    form->takeAt(index);
    form->setLayout(row, role, made);
    return true;
  }
  if (auto* grid = qobject_cast<QGridLayout*>(parent)) {
    int row = 0;
    int column = 0;
    int rows = 1;
    int columns = 1;
    grid->getItemPosition(index, &row, &column, &rows, &columns);
    grid->takeAt(index);
    grid->addLayout(made, row, column, rows, columns);
    return true;
  }
  if (auto* box = qobject_cast<QBoxLayout*>(parent)) {
    const int stretch = box->stretch(index);
    box->takeAt(index);
    box->insertLayout(index, made, stretch);
    return true;
  }
  return false;
}

void wrapRow(QHBoxLayout* row) {
  auto* parent = qobject_cast<QLayout*>(row->parent());
  // Null in a layout: the row is a widget's own layout.
  auto* owner = parent == nullptr ? qobject_cast<QWidget*>(row->parent()) : nullptr;
  if ((parent == nullptr && owner == nullptr) || qobject_cast<QDialogButtonBox*>(owner) != nullptr ||
      dynamic_cast<SettingRowLayout*>(row) != nullptr || SettingRowLayout::settingCount(*row) < 2) {
    return;
  }
  auto* wrapping = new SettingRowLayout;
  wrapping->setContentsMargins(row->contentsMargins());
  if (row->spacing() >= 0) {
    wrapping->setSpacing(row->spacing());
  }
  if (parent != nullptr && !putInPlaceOf(parent, row, wrapping)) {
    delete wrapping;
    return;
  }
  while (row->count() > 0) {
    const int stretch = row->stretch(0);
    QLayoutItem* item = row->takeAt(0);
    if (QLayout* inner = item->layout()) {
      wrapping->addLayout(inner, stretch);
    } else {
      wrapping->addItem(item);
      wrapping->setStretch(wrapping->count() - 1, stretch);
    }
  }
  delete row;
  if (owner != nullptr) {
    owner->setLayout(wrapping); // it has none now
  }
}

// Puts the space between the labels and the fields of `form` into the labels.
// A form that wraps long rows tests a label and its field's least width
// against its own width without that space, and then takes the space from the
// field: in a band as wide as the space the field was cut beside its label
// (ReadableFieldBox counts it for the command panels). A second call finds no
// space to move.
void countLabelSpacing(QFormLayout* form) {
  const QWidget* parent = form->parentWidget();
  int spacing = form->horizontalSpacing();
  if (spacing < 0 && parent != nullptr) {
    spacing = parent->style()->layoutSpacing(QSizePolicy::Label, QSizePolicy::LineEdit, Qt::Horizontal, nullptr, parent);
  }
  if (spacing <= 0) {
    return;
  }
  std::vector<QLabel*> labels;
  for (int row = 0; row < form->rowCount(); ++row) {
    const QLayoutItem* item = form->itemAt(row, QFormLayout::LabelRole);
    if (item == nullptr) {
      continue;
    }
    auto* label = qobject_cast<QLabel*>(item->widget());
    if (label == nullptr) {
      return; // something else keeps the form's space
    }
    labels.push_back(label);
  }
  const bool mirrored = directionOf(parent) == Qt::RightToLeft;
  for (QLabel* label : labels) {
    const QMargins margins = label->contentsMargins();
    label->setContentsMargins(margins + (mirrored ? QMargins(spacing, 0, 0, 0) : QMargins(0, 0, spacing, 0)));
  }
  form->setHorizontalSpacing(0);
}

void indentFields(QFormLayout* form) {
  for (int row = 0; row < form->rowCount(); ++row) {
    QLayoutItem* field = form->itemAt(row, QFormLayout::FieldRole);
    // SpanningRole and FieldRole give the same item of a spanning row. A row
    // hidden now is shown by the form later (setRowVisible): it stays.
    if (field == nullptr || form->itemAt(row, QFormLayout::LabelRole) != nullptr || !form->isRowVisible(row)) {
      continue;
    }
    const int index = form->indexOf(field);
    int at = 0;
    QFormLayout::ItemRole role = QFormLayout::SpanningRole;
    form->getItemPosition(index, &at, &role);
    if (role != QFormLayout::FieldRole) {
      continue;
    }
    QLayoutItem* taken = form->takeAt(index);
    auto* indented = new IndentedFieldLayout(form);
    if (QLayout* inner = taken->layout()) {
      indented->addLayout(inner);
    } else {
      indented->addItem(taken);
    }
    form->setLayout(row, QFormLayout::SpanningRole, indented);
  }
}

// A part of a field of its own (a spin box's line edit, a list's editor),
// which the field sizes.
bool partOfControl(const QWidget* widget, const QWidget* page) {
  for (const QWidget* at = widget->parentWidget(); at != nullptr && at != page; at = at->parentWidget()) {
    if (qobject_cast<const QAbstractSpinBox*>(at) != nullptr || qobject_cast<const QComboBox*>(at) != nullptr ||
        qobject_cast<const QAbstractItemView*>(at) != nullptr) {
      return true;
    }
  }
  return false;
}

} // namespace

int SettingRowLayout::settingCount(const QHBoxLayout& row) { return static_cast<int>(settingsOf(row).size()); }

bool SettingRowLayout::onOneLine(int width) const {
  return width >= QHBoxLayout::minimumSize().width() || settingCount(*this) < 2;
}

QSize SettingRowLayout::minimumSize() const {
  const QSize line = QHBoxLayout::minimumSize();
  const std::vector<Setting> settings = settingsOf(*this);
  if (settings.size() < 2) {
    return line;
  }
  int width = 0;
  for (const Setting& setting : settings) {
    width = std::max(width, widthOf(setting, std::max(0, spacing()), &QLayoutItem::minimumSize));
  }
  const QMargins margins = contentsMargins();
  return {std::min(line.width(), width + margins.left() + margins.right()), line.height()};
}

bool SettingRowLayout::hasHeightForWidth() const {
  return settingCount(*this) >= 2 || QHBoxLayout::hasHeightForWidth();
}

int SettingRowLayout::heightForWidth(int width) const {
  if (!onOneLine(width)) {
    return arrange(QRect(0, 0, width, 0), false);
  }
  const int height = QHBoxLayout::heightForWidth(width);
  return height >= 0 ? height : QHBoxLayout::sizeHint().height();
}

int SettingRowLayout::minimumHeightForWidth(int width) const {
  if (!onOneLine(width)) {
    return arrange(QRect(0, 0, width, 0), false);
  }
  const int height = QHBoxLayout::minimumHeightForWidth(width);
  return height >= 0 ? height : QHBoxLayout::minimumSize().height();
}

void SettingRowLayout::setGeometry(const QRect& rect) {
  if (onOneLine(rect.width())) {
    QHBoxLayout::setGeometry(rect);
    return;
  }
  QLayout::setGeometry(rect);
  arrange(rect, true);
}

int SettingRowLayout::arrange(const QRect& rect, bool apply) const {
  const QMargins margins = contentsMargins();
  const QRect area = rect.marginsRemoved(margins);
  const int within = std::max(0, spacing());
  const int between = std::max(kPreferencesSettingGap, within);
  const int lineGap = lineGapOf(parentWidget());
  const Qt::LayoutDirection direction = directionOf(parentWidget());
  const std::vector<Setting> settings = settingsOf(*this);
  int y = area.y();
  std::size_t first = 0;
  while (first < settings.size()) {
    // As many settings as the line holds, one at least.
    int used = widthOf(settings[first], within, &QLayoutItem::sizeHint);
    std::size_t last = first + 1;
    while (last < settings.size()) {
      const int next = between + widthOf(settings[last], within, &QLayoutItem::sizeHint);
      if (used + next > area.width()) {
        break;
      }
      used += next;
      ++last;
    }
    int x = area.x();
    int height = 0;
    std::vector<std::pair<QLayoutItem*, QRect>> placed;
    for (std::size_t i = first; i < last; ++i) {
      const std::vector<int> widths = itemWidths(settings[i], within, area.width());
      for (std::size_t j = 0; j < widths.size(); ++j) {
        placed.emplace_back(settings[i][j], QRect(x, y, widths[j], 0));
        height = std::max(height, heightAt(*settings[i][j], widths[j]));
        x += widths[j] + (j + 1 < widths.size() ? within : between);
      }
    }
    if (apply) {
      for (auto& [item, box] : placed) {
        box.setHeight(height);
        item->setGeometry(QStyle::visualRect(direction, area, box));
      }
    }
    y += height + (last < settings.size() ? lineGap : 0);
    first = last;
  }
  return y - area.y() + margins.top() + margins.bottom();
}

void SettingGridLayout::setReflows(bool reflows) {
  m_reflows = reflows;
  invalidate();
}

bool SettingGridLayout::asMade(int width) const { return !m_reflows || width >= QGridLayout::minimumSize().width(); }

QSize SettingGridLayout::minimumSize() const {
  const QSize made = QGridLayout::minimumSize();
  if (!m_reflows) {
    return made;
  }
  int width = 0;
  for (int i = 0; i < count(); ++i) {
    if (!itemAt(i)->isEmpty()) {
      width = std::max(width, itemAt(i)->minimumSize().width());
    }
  }
  const QMargins margins = contentsMargins();
  return {std::min(made.width(), width + margins.left() + margins.right()), made.height()};
}

bool SettingGridLayout::hasHeightForWidth() const { return m_reflows || QGridLayout::hasHeightForWidth(); }

int SettingGridLayout::heightForWidth(int width) const {
  if (!asMade(width)) {
    return arrange(QRect(0, 0, width, 0), false);
  }
  const int height = QGridLayout::heightForWidth(width);
  return height >= 0 ? height : QGridLayout::sizeHint().height();
}

int SettingGridLayout::minimumHeightForWidth(int width) const {
  if (!asMade(width)) {
    return arrange(QRect(0, 0, width, 0), false);
  }
  const int height = QGridLayout::minimumHeightForWidth(width);
  return height >= 0 ? height : QGridLayout::minimumSize().height();
}

void SettingGridLayout::setGeometry(const QRect& rect) {
  if (asMade(rect.width())) {
    QGridLayout::setGeometry(rect);
    return;
  }
  QLayout::setGeometry(rect);
  arrange(rect, true);
}

int SettingGridLayout::arrange(const QRect& rect, bool apply) const {
  struct Cell {
    int row = 0;
    int column = 0;
    QLayoutItem* item = nullptr;
  };
  std::vector<Cell> cells;
  for (int i = 0; i < count(); ++i) {
    Cell cell;
    cell.item = itemAt(i);
    if (cell.item->isEmpty()) {
      continue;
    }
    int rows = 1;
    int columns = 1;
    getItemPosition(i, &cell.row, &cell.column, &rows, &columns);
    cells.push_back(cell);
  }
  std::sort(cells.begin(), cells.end(), [](const Cell& a, const Cell& b) {
    return std::pair(a.row, a.column) < std::pair(b.row, b.column);
  });
  const QMargins margins = contentsMargins();
  const QRect area = rect.marginsRemoved(margins);
  // The most columns that fit, as wide as their widest settings.
  std::vector<int> widths;
  for (int columns = std::max(1, columnCount() - 1); columns >= 1; --columns) {
    widths.assign(static_cast<std::size_t>(columns), 0);
    for (std::size_t i = 0; i < cells.size(); ++i) {
      int& width = widths[i % widths.size()];
      width = std::max(width, cells[i].item->sizeHint().width());
    }
    int total = kPreferencesSettingGap * (columns - 1);
    for (const int width : widths) {
      total += width;
    }
    if (total <= area.width()) {
      break;
    }
  }
  const int lineGap = lineGapOf(parentWidget());
  const Qt::LayoutDirection direction = directionOf(parentWidget());
  int y = area.y();
  for (std::size_t first = 0; first < cells.size(); first += widths.size()) {
    const std::size_t last = std::min(cells.size(), first + widths.size());
    int height = 0;
    for (std::size_t i = first; i < last; ++i) {
      height = std::max(height, heightAt(*cells[i].item, std::min(widths[i - first], area.width())));
    }
    int x = area.x();
    for (std::size_t i = first; i < last; ++i) {
      const int width = std::min(widths[i - first], area.width());
      if (apply) {
        cells[i].item->setGeometry(QStyle::visualRect(direction, area, QRect(x, y, width, height)));
      }
      x += width + kPreferencesSettingGap;
    }
    y += height + (last < cells.size() ? lineGap : 0);
  }
  return y - area.y() + margins.top() + margins.bottom();
}

void reflowPreferencesPage(QWidget* page) {
  for (QHBoxLayout* row : page->findChildren<QHBoxLayout*>()) {
    wrapRow(row);
  }
  for (QGridLayout* grid : page->findChildren<QGridLayout*>()) {
    if (auto* settings = dynamic_cast<SettingGridLayout*>(grid)) {
      settings->setReflows(true);
    }
  }
  for (QFormLayout* form : page->findChildren<QFormLayout*>()) {
    if (form->rowWrapPolicy() == QFormLayout::DontWrapRows) {
      form->setRowWrapPolicy(QFormLayout::WrapLongRows);
    }
    countLabelSpacing(form);
    indentFields(form);
  }
  // A line edit's own minimum is a character or two, a slider's its handle.
  for (QLineEdit* edit : page->findChildren<QLineEdit*>()) {
    if (edit->minimumWidth() == 0 && !partOfControl(edit, page)) {
      edit->ensurePolished(); // its font as shown
      const int least = kLeastEditCharacters * edit->fontMetrics().averageCharWidth();
      edit->setMinimumWidth(std::min(edit->sizeHint().width(), least + edit->minimumSizeHint().width()));
    }
  }
  for (QSlider* slider : page->findChildren<QSlider*>()) {
    if (slider->minimumWidth() == 0 && slider->orientation() == Qt::Horizontal) {
      slider->setMinimumWidth(kLeastSlider);
    }
  }
  // What the page's layouts worked out before (a tab widget lays out its first
  // page as it is added) is dropped: a page that is not shown would keep its
  // width from before the reflow, and with it the whole dialog.
  for (QLayout* layout : page->findChildren<QLayout*>()) {
    layout->invalidate();
  }
  for (QWidget* widget : page->findChildren<QWidget*>()) {
    widget->updateGeometry();
  }
  page->updateGeometry();
}

QStringList preferencesCutRows(const QScrollArea& area) {
  QStringList cut;
  const QWidget* page = area.widget();
  if (page == nullptr) {
    return cut;
  }
  if (page->width() > area.viewport()->width()) {
    cut << QStringLiteral("the page (%1 in %2)").arg(page->width()).arg(area.viewport()->width());
  }
  for (const QWidget* widget : page->findChildren<QWidget*>()) {
    const auto* label = qobject_cast<const QLabel*>(widget);
    const auto* button = qobject_cast<const QAbstractButton*>(widget);
    const bool control = label != nullptr || button != nullptr || qobject_cast<const QComboBox*>(widget) != nullptr ||
                         qobject_cast<const QAbstractSpinBox*>(widget) != nullptr ||
                         qobject_cast<const QLineEdit*>(widget) != nullptr ||
                         qobject_cast<const QSlider*>(widget) != nullptr ||
                         qobject_cast<const QAbstractItemView*>(widget) != nullptr;
    if (!control || !widget->isVisible() || partOfControl(widget, page)) {
      continue;
    }
    // A minimum width set by hand goes before the widget's own.
    const int least = widget->minimumWidth() > 0 ? widget->minimumWidth() : widget->minimumSizeHint().width();
    const QRect place(widget->mapTo(page, QPoint(0, 0)), widget->size());
    const bool beyond = !page->rect().contains(place);
    const bool narrow = widget->width() < least;
    const bool low = label != nullptr && label->wordWrap() && label->heightForWidth(label->width()) > label->height();
    if (!beyond && !narrow && !low) {
      continue;
    }
    QString name = widget->objectName();
    if (name.isEmpty()) {
      name = label != nullptr ? label->text() : button != nullptr ? button->text() : QString();
    }
    cut << QStringLiteral("'%1' %2 wide of %3 at %4,%5")
               .arg(name)
               .arg(widget->width())
               .arg(least)
               .arg(place.x())
               .arg(place.y());
  }
  return cut;
}

} // namespace mitcad
