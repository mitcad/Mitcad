// SPDX-License-Identifier: MIT
#include "PartFilters.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractButton>
#include <QApplication>
#include <QCheckBox>
#include <QComboBox>
#include <QEvent>
#include <QFontMetrics>
#include <QFrame>
#include <QGridLayout>
#include <QGuiApplication>
#include <QHBoxLayout>
#include <QIcon>
#include <QKeySequence>
#include <QLabel>
#include <QPainter>
#include <QPen>
#include <QPointF>
#include <QPushButton>
#include <QScreen>
#include <QShortcut>
#include <QShowEvent>
#include <QStringList>
#include <QStyle>
#include <QStyleOptionButton>
#include <QStyleOptionFocusRect>
#include <QStylePainter>
#include <QVBoxLayout>

#include "../framework/FlowLayout.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"

namespace mitcad {
namespace {

// The base unit of the spaces (docs/ui-reference/spacing.md).
constexpr int kSpace = 4;
// Between the chips, and between them and what follows.
constexpr int kChipGap = kSpace;
// A chip's longest value, in characters; the whole one is in its tooltip.
constexpr int kChipCharacters = 24;
constexpr int kPanelMargin = 12;

int chipHeight(const QFontMetrics& metrics) { return metrics.height() + 2 * kSpace; }

// The mnemonic's underline as the style shows it.
int mnemonicFlag(const QWidget* widget) {
  QStyleOption option;
  option.initFrom(widget);
  return widget->style()->styleHint(QStyle::SH_UnderlineShortcut, &option, widget) != 0 ? Qt::TextShowMnemonic
                                                                                      : Qt::TextHideMnemonic;
}

// The number in a disc of the accent, as wide as a two-figure one.
QSize badgeSize(const QFontMetrics& metrics) {
  const int height = metrics.height();
  return {std::max(height, metrics.horizontalAdvance(QStringLiteral("88")) + 2 * kSpace), height};
}

// Filters: its icon, its name and the number of filters in use. The number's
// room is kept while there is none, so that the search field keeps its width.
class FiltersButton : public QPushButton {
public:
  using QPushButton::QPushButton;

  void setNumber(int number) {
    if (number != m_number) {
      m_number = number;
      update();
    }
  }

  QSize sizeHint() const override {
    return QPushButton::sizeHint() + QSize(badgeSize(fontMetrics()).width() + kSpace, 0);
  }
  QSize minimumSizeHint() const override { return sizeHint(); }

protected:
  void paintEvent(QPaintEvent*) override {
    QStylePainter painter(this);
    QStyleOptionButton option;
    initStyleOption(&option);
    painter.drawControl(QStyle::CE_PushButtonBevel, option);
    const QSize badge = badgeSize(fontMetrics());
    QStyleOptionButton label = option;
    label.rect = style()->subElementRect(QStyle::SE_PushButtonContents, &option, this);
    const bool mirrored = layoutDirection() == Qt::RightToLeft;
    if (m_number > 0) {
      // The name and the number together in the middle.
      const int room = badge.width() + kSpace;
      label.rect.adjust(mirrored ? room : 0, 0, mirrored ? 0 : -room, 0);
    }
    painter.drawControl(QStyle::CE_PushButtonLabel, label);
    if (option.state.testFlag(QStyle::State_HasFocus)) {
      QStyleOptionFocusRect focus;
      focus.QStyleOption::operator=(option);
      focus.rect = style()->subElementRect(QStyle::SE_PushButtonFocusRect, &option, this);
      painter.drawPrimitive(QStyle::PE_FrameFocusRect, focus);
    }
    if (m_number <= 0) {
      return;
    }
    // The style draws the icon, its 4 px and the name in the middle of their
    // room (QStyle::CE_PushButtonLabel).
    const int name = fontMetrics().size(Qt::TextShowMnemonic, text()).width() +
                     (icon().isNull() ? 0 : iconSize().width() + 4);
    const int start = label.rect.left() + (label.rect.width() - name) / 2;
    const int left = mirrored ? start - kSpace - badge.width() : start + name + kSpace;
    const QRect disc(QPoint(left, (height() - badge.height()) / 2), badge);
    painter.setRenderHint(QPainter::Antialiasing);
    painter.setPen(Qt::NoPen);
    painter.setBrush(accentColor(palette()));
    painter.drawRoundedRect(QRectF(disc), disc.height() / 2.0, disc.height() / 2.0);
    painter.setPen(accentTextColor(palette()));
    painter.drawText(disc, Qt::AlignCenter, QString::number(m_number));
  }

private:
  int m_number = 0;
};

// A button drawn as its text or icon alone: a chip's value, its ×, and Show
// All, in the accent as a link.
class PlainButton : public QAbstractButton {
public:
  enum class Look { Value, Remove, Link };

  explicit PlainButton(Look look, QWidget* parent = nullptr) : QAbstractButton(parent), m_look(look) {
    setAttribute(Qt::WA_Hover);
    setFocusPolicy(Qt::StrongFocus);
    setSizePolicy(QSizePolicy::Fixed, QSizePolicy::Fixed);
    if (look != Look::Value) {
      setCursor(Qt::PointingHandCursor);
    }
  }

  QSize sizeHint() const override {
    const QFontMetrics metrics = fontMetrics();
    const int height = chipHeight(metrics);
    if (m_look == Look::Remove) {
      return {height, height};
    }
    const int text = metrics.size(Qt::TextShowMnemonic, this->text()).width();
    return {text + 2 * (m_look == Look::Link ? kSpace : 2 * kSpace), height};
  }
  QSize minimumSizeHint() const override { return sizeHint(); }

protected:
  bool event(QEvent* event) override {
    if (event->type() == QEvent::HoverEnter || event->type() == QEvent::HoverLeave) {
      update();
    }
    return QAbstractButton::event(event);
  }

  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    const bool hovered = underMouse() && isEnabled();
    if (m_look == Look::Remove) {
      if (hovered || isDown()) {
        QColor fill = palette().color(QPalette::WindowText);
        fill.setAlphaF(isDown() ? 0.24F : 0.14F);
        const qreal side = std::min(width(), height()) - 2.0 * kSpace;
        painter.setPen(Qt::NoPen);
        painter.setBrush(fill);
        painter.drawEllipse(QRectF((width() - side) / 2.0, (height() - side) / 2.0, side, side));
      }
      const qreal arm = uiIconSize(7) / 2.0;
      const QPointF middle(width() / 2.0, height() / 2.0);
      painter.setPen(QPen(palette().color(QPalette::WindowText), 1.4, Qt::SolidLine, Qt::RoundCap));
      painter.drawLine(middle + QPointF(-arm, -arm), middle + QPointF(arm, arm));
      painter.drawLine(middle + QPointF(-arm, arm), middle + QPointF(arm, -arm));
    } else {
      QFont font = this->font();
      font.setUnderline(m_look == Look::Link && hovered);
      painter.setFont(font);
      painter.setPen(m_look == Look::Link ? accentColor(palette()) : palette().color(QPalette::WindowText));
      painter.drawText(rect(), Qt::AlignCenter | mnemonicFlag(this), text());
    }
    if (hasFocus()) {
      painter.setPen(QPen(accentColor(palette()), 1.0));
      painter.setBrush(Qt::NoBrush);
      const QRectF frame = QRectF(rect()).adjusted(1.5, 1.5, -1.5, -1.5);
      painter.drawRoundedRect(frame, frame.height() / 2.0, frame.height() / 2.0);
    }
  }

private:
  Look m_look;
};

// A filter in use: its value and its × in one rounded shape.
class Chip : public QWidget {
public:
  using QWidget::QWidget;

protected:
  void paintEvent(QPaintEvent*) override {
    QPainter painter(this);
    painter.setRenderHint(QPainter::Antialiasing);
    QColor fill = palette().color(QPalette::WindowText);
    fill.setAlphaF(0.12F);
    painter.setPen(Qt::NoPen);
    painter.setBrush(fill);
    painter.drawRoundedRect(QRectF(rect()), height() / 2.0, height() / 2.0);
  }
};

QString withoutMnemonic(const QString& text) {
  QString plain = text;
  plain.remove(QLatin1Char('&'));
  if (plain.endsWith(QLatin1Char(':'))) {
    plain.chop(1);
  }
  return plain;
}

} // namespace

PartFilters::PartFilters(QWidget* parent) : QWidget(parent) {
  auto* button = new FiltersButton(tr("&Filters"));
  button->setObjectName(QStringLiteral("partPickerFilters"));
  button->setIcon(themeIcon(QStringLiteral("filter")));
  button->setToolTip(tr("Choose which components are listed: units, standards, supplier and more"));
  // Never a dialog's default button: Return is the window's main button's
  // (mitcad#7872).
  button->setAutoDefault(false);
  m_button = button;

  m_panel = new QFrame(this, Qt::Popup);
  m_panel->setObjectName(QStringLiteral("partPickerFilterPanel"));
  m_panel->setAccessibleName(tr("Filters"));
  m_panel->setFrameShape(QFrame::StyledPanel);
  // The press that closes it does nothing else: one on Filters would open it
  // again.
  m_panel->setAttribute(Qt::WA_NoMouseReplay);
  m_panel->installEventFilter(this);
  auto* page = new QVBoxLayout(m_panel);
  page->setContentsMargins(kPanelMargin, kPanelMargin, kPanelMargin, kPanelMargin);
  page->setSpacing(kPanelMargin);
  m_rows = new QGridLayout;
  m_rows->setContentsMargins(0, 0, 0, 0);
  m_rows->setHorizontalSpacing(kPanelMargin);
  m_rows->setVerticalSpacing(8);
  m_rows->setColumnStretch(1, 1);
  page->addLayout(m_rows);
  auto* line = new QFrame;
  line->setFrameShape(QFrame::HLine);
  line->setFrameShadow(QFrame::Sunken);
  page->addWidget(line);
  auto* everything = new QPushButton(showAllLabel());
  everything->setObjectName(QStringLiteral("partPickerFilterShowAll"));
  everything->setToolTip(showAllTip());
  everything->setAutoDefault(false);
  page->addWidget(everything, 0, Qt::AlignRight);

  m_line = new QHBoxLayout(this);
  m_line->setContentsMargins(0, 0, 0, 0);
  m_chips = new QWidget;
  new FlowLayout(m_chips, kChipGap);
  m_line->addWidget(m_chips, 1);
  m_hidden = new QLabel;
  m_hidden->setObjectName(QStringLiteral("partPickerHidden"));
  m_hidden->setForegroundRole(QPalette::PlaceholderText);
  m_hidden->setFixedHeight(chipHeight(fontMetrics()));
  m_hidden->hide();
  m_chips->layout()->addWidget(m_hidden);
  m_showAll = new PlainButton(PlainButton::Look::Link);
  m_showAll->setObjectName(QStringLiteral("partPickerShowAll"));
  m_showAll->setText(showAllLabel());
  m_showAll->setToolTip(showAllTip());
  m_showAll->hide();
  m_chips->layout()->addWidget(m_showAll);
  // Its height without a filter too: the tiles under it stay where they are.
  m_chips->setMinimumHeight(chipHeight(fontMetrics()));

  connect(m_button, &QPushButton::clicked, this, [this] { open(); });
  connect(everything, &QPushButton::clicked, this, [this] { clearAll(); });
  connect(m_showAll, &QAbstractButton::clicked, this, [this] {
    emit showAllPressed();
    clearAll();
  });
  follow();
}

PartFilters::~PartFilters() { m_panel->removeEventFilter(this); }

QString PartFilters::showAllLabel() { return tr("S&how All"); }

QString PartFilters::showAllTip() { return tr("Set every filter to All"); }

PartFilters::Filter* PartFilters::find(const QWidget* field) {
  const auto found =
      std::find_if(m_filters.begin(), m_filters.end(), [field](const Filter& one) { return one.field == field; });
  return found != m_filters.end() ? &*found : nullptr;
}

const PartFilters::Filter* PartFilters::find(const QWidget* field) const {
  const auto found =
      std::find_if(m_filters.cbegin(), m_filters.cend(), [field](const Filter& one) { return one.field == field; });
  return found != m_filters.cend() ? &*found : nullptr;
}

bool PartFilters::isSet(const Filter& filter) {
  switch (filter.kind) {
  case Kind::Choice: {
    const auto* list = static_cast<const QComboBox*>(filter.field);
    return list->currentIndex() >= 0 && list->currentData() != filter.everything;
  }
  case Kind::Switch:
    return static_cast<const QCheckBox*>(filter.field)->isChecked();
  case Kind::Option:
    break;
  }
  return false;
}

QString PartFilters::valueOf(const Filter& filter) {
  return filter.kind == Kind::Choice ? static_cast<const QComboBox*>(filter.field)->currentText()
                                     : withoutMnemonic(static_cast<const QCheckBox*>(filter.field)->text());
}

void PartFilters::setEverything(Filter& filter) {
  if (filter.kind == Kind::Choice) {
    auto* list = static_cast<QComboBox*>(filter.field);
    list->setCurrentIndex(std::max(0, list->findData(filter.everything)));
  } else if (filter.kind == Kind::Switch) {
    static_cast<QCheckBox*>(filter.field)->setChecked(false);
  }
}

void PartFilters::addChoice(const QString& label, QComboBox* field, const QVariant& everything, bool fromWindow) {
  Filter filter;
  filter.field = field;
  filter.everything = everything;
  filter.fromWindow = fromWindow;
  // Wide enough for the values that come later (the suppliers, the regions).
  field->setSizeAdjustPolicy(QComboBox::AdjustToContents);
  field->setMinimumContentsLength(std::max(18, field->minimumContentsLength()));
  field->setAccessibleName(withoutMnemonic(label));
  connect(field, &QComboBox::currentIndexChanged, this, [this, field] {
    if (!m_clearing) {
      follow();
      emit changed({field});
    }
  });
  add(std::move(filter), label);
}

void PartFilters::addSwitch(QCheckBox* field) {
  Filter filter;
  filter.field = field;
  filter.kind = Kind::Switch;
  connect(field, &QCheckBox::toggled, this, [this, field] {
    if (!m_clearing) {
      follow();
      emit changed({field});
    }
  });
  add(std::move(filter), field->text());
}

void PartFilters::addOption(QCheckBox* field) {
  Filter filter;
  filter.field = field;
  filter.kind = Kind::Option;
  add(std::move(filter), field->text());
}

void PartFilters::add(Filter filter, const QString& text) {
  const int row = static_cast<int>(m_filters.size());
  if (filter.kind == Kind::Choice) {
    filter.label = new QLabel(text);
    filter.label->setBuddy(filter.field);
    m_rows->addWidget(filter.label, row, 0);
    m_rows->addWidget(filter.field, row, 1);
  } else {
    m_rows->addWidget(filter.field, row, 0, 1, 2);
  }
  // Its access key from the window, whose controls show the keys they have:
  // none on a system without them.
  if (const QKeySequence key = QKeySequence::mnemonic(text); !key.isEmpty()) {
    filter.key = new QShortcut(key, this);
    const auto reach = [this, field = filter.field] { open(field); };
    connect(filter.key, &QShortcut::activated, this, reach);
    connect(filter.key, &QShortcut::activatedAmbiguously, this, reach);
  }
  if (filter.kind != Kind::Option) {
    const QString name = filter.field->objectName();
    auto* chip = new Chip;
    chip->setObjectName(name + QStringLiteral("Chip"));
    auto* line = new QHBoxLayout(chip);
    line->setContentsMargins(kSpace, 0, kSpace, 0);
    line->setSpacing(0);
    auto* value = new PlainButton(PlainButton::Look::Value);
    value->setObjectName(name + QStringLiteral("ChipValue"));
    auto* remove = new PlainButton(PlainButton::Look::Remove);
    remove->setObjectName(name + QStringLiteral("ChipRemove"));
    line->addWidget(value);
    line->addWidget(remove);
    chip->hide();
    // After the other chips, before what is hidden.
    QLayout* chips = m_chips->layout();
    QLayoutItem* hidden = chips->takeAt(chips->count() - 2);
    QLayoutItem* showAll = chips->takeAt(chips->count() - 1);
    chips->addWidget(chip);
    chips->addItem(hidden);
    chips->addItem(showAll);
    connect(value, &QAbstractButton::clicked, this, [this, field = filter.field] { open(field); });
    connect(remove, &QAbstractButton::clicked, this, [this, field = filter.field] { clearOne(field); });
    filter.chip = chip;
    filter.value = value;
    filter.remove = remove;
  }
  m_filters.append(filter);
  followKeys();
  follow();
}

void PartFilters::setOffered(const QWidget* field, bool offered) {
  Filter* filter = find(field);
  if (filter == nullptr) {
    return;
  }
  filter->offered = offered;
  filter->field->setVisible(offered);
  if (filter->label != nullptr) {
    filter->label->setVisible(offered);
  }
  followKeys();
  follow();
  if (m_panel->isVisible()) {
    placePanel();
  }
}

bool PartFilters::offered(const QWidget* field) const {
  const Filter* filter = find(field);
  return filter != nullptr && filter->offered;
}

void PartFilters::dropWindowKey(const QWidget* field) {
  if (Filter* filter = find(field)) {
    filter->fromWindow = false;
    followKeys();
  }
}

void PartFilters::followKeys() {
  // The panel's own labels have the keys while it is open.
  for (const Filter& one : std::as_const(m_filters)) {
    if (one.key != nullptr) {
      one.key->setEnabled(!m_open && one.offered && one.fromWindow);
    }
  }
}

bool PartFilters::inUse(const QWidget* field) const {
  const Filter* filter = find(field);
  return filter != nullptr && filter->offered && isSet(*filter);
}

int PartFilters::countInUse() const {
  return static_cast<int>(std::count_if(m_filters.cbegin(), m_filters.cend(),
                                        [](const Filter& one) { return one.offered && isSet(one); }));
}

QStringList PartFilters::valuesInUse() const {
  QStringList values;
  for (const Filter& one : m_filters) {
    if (one.offered && isSet(one)) {
      values << valueOf(one);
    }
  }
  return values;
}

void PartFilters::follow() {
  const QFontMetrics metrics = fontMetrics();
  const int widest = metrics.horizontalAdvance(QString(kChipCharacters, QLatin1Char('x')));
  for (const Filter& one : std::as_const(m_filters)) {
    if (one.chip == nullptr) {
      continue;
    }
    const bool on = one.offered && isSet(one);
    if (on) {
      const QString value = valueOf(one);
      // A name's own & is no access key.
      const QString shown = metrics.elidedText(value, Qt::ElideRight, widest);
      one.value->setText(QString(shown).replace(QLatin1Char('&'), QStringLiteral("&&")));
      one.value->setAccessibleName(one.label != nullptr
                                       ? QStringLiteral("%1: %2").arg(withoutMnemonic(one.label->text()), value)
                                       : value);
      one.value->setToolTip(shown == value ? tr("Change this filter") : value);
      one.remove->setAccessibleName(tr("Remove the filter %1").arg(value));
      one.remove->setToolTip(tr("Remove this filter"));
      one.value->updateGeometry();
    }
    one.chip->setVisible(on);
  }
  const int number = countInUse();
  static_cast<FiltersButton*>(m_button)->setNumber(number);
  m_button->setAccessibleName(number > 0 ? tr("Filters, %n in use", nullptr, number) : tr("Filters"));
}

void PartFilters::setHiddenCount(int hidden) {
  m_hidden->setText(hidden > 0 ? tr("%n hidden", "components", hidden) : QString());
  m_hidden->setVisible(hidden > 0);
  m_showAll->setVisible(hidden > 0 && !m_listShowsAll);
}

void PartFilters::setListShowsAll(bool shows) {
  m_listShowsAll = shows;
  m_showAll->setVisible(!m_hidden->isHidden() && !shows);
}

void PartFilters::setTrailing(QWidget* widget) {
  widget->setFixedHeight(chipHeight(fontMetrics()));
  m_line->addWidget(widget, 0, Qt::AlignTop | Qt::AlignRight);
  m_trailing = widget;
}

void PartFilters::showEvent(QShowEvent* event) {
  QWidget::showEvent(event);
  if (std::exchange(m_ordered, true)) {
    return;
  }
  // Tab goes through the row as it stands, once all of it is in the window:
  // the chips, Show All, the size.
  QWidget* before = m_button->window() == window() ? static_cast<QWidget*>(m_button) : nullptr;
  const auto next = [&before](QWidget* widget) {
    if (before != nullptr) {
      setTabOrder(before, widget);
    }
    before = widget;
  };
  for (const Filter& one : std::as_const(m_filters)) {
    if (one.chip != nullptr) {
      next(one.value);
      next(one.remove);
    }
  }
  next(m_showAll);
  if (m_trailing != nullptr) {
    next(m_trailing);
  }
}

void PartFilters::open(QWidget* field) {
  placePanel();
  m_panel->show();
  QWidget* first = field;
  for (const Filter& one : std::as_const(m_filters)) {
    if (first == nullptr && one.offered) {
      first = one.field;
    }
  }
  if (first != nullptr) {
    first->setFocus(Qt::PopupFocusReason);
  }
}

void PartFilters::placePanel() {
  if (m_panel->layout() != nullptr) {
    m_panel->layout()->activate();
  }
  m_panel->adjustSize();
  // Under the button, their right ends together; over it where the screen
  // ends, and never past the screen's sides.
  const QPoint under = m_button->mapToGlobal(QPoint(m_button->width() - m_panel->width(), m_button->height() + 4));
  QPoint at = under;
  const QScreen* screen = QGuiApplication::screenAt(m_button->mapToGlobal(m_button->rect().center()));
  if (screen != nullptr) {
    const QRect room = screen->availableGeometry();
    if (at.y() + m_panel->height() > room.bottom()) {
      const int over = m_button->mapToGlobal(QPoint(0, 0)).y() - m_panel->height() - 4;
      at.setY(over >= room.top() ? over : std::max(room.top(), room.bottom() - m_panel->height()));
    }
    at.setX(std::max(room.left(), std::min(at.x(), room.right() - m_panel->width())));
  }
  m_panel->move(at);
}

void PartFilters::clearOne(QWidget* field) {
  Filter* filter = find(field);
  if (filter == nullptr) {
    return;
  }
  // The chip goes: the keyboard on to Filters, not to whatever comes next.
  if (filter->chip != nullptr && filter->chip->isAncestorOf(QApplication::focusWidget())) {
    m_button->setFocus();
  }
  setEverything(*filter); // tells it (changed)
}

void PartFilters::clearAll() {
  QList<QWidget*> cleared;
  m_clearing = true;
  for (Filter& one : m_filters) {
    if (one.offered && one.kind != Kind::Option) {
      setEverything(one);
      cleared << one.field;
    }
  }
  m_clearing = false;
  follow();
  emit changed(cleared);
}

bool PartFilters::eventFilter(QObject* watched, QEvent* event) {
  if (watched == m_panel && (event->type() == QEvent::Show || event->type() == QEvent::Hide)) {
    m_open = event->type() == QEvent::Show;
    m_button->setDown(m_open);
    followKeys();
  }
  return QWidget::eventFilter(watched, event);
}

} // namespace mitcad
