// SPDX-License-Identifier: MIT
#include "PanelTabRail.hpp"

#include <algorithm>
#include <utility>

#include <QAbstractButton>
#include <QAccessible>
#include <QAccessibleWidget>
#include <QAction>
#include <QDebug>
#include <QDockWidget>
#include <QEvent>
#include <QFocusEvent>
#include <QFontMetrics>
#include <QIcon>
#include <QKeyEvent>
#include <QLayout>
#include <QMenu>
#include <QPainter>
#include <QPainterPath>
#include <QPointF>
#include <QStyle>
#include <QStyleOptionToolButton>

#include "Command.hpp"
#include "CommandPanel.hpp"
#include "GlassCard.hpp"
#include "Icons.hpp"
#include "KeyboardStop.hpp"
#include "TabCaption.hpp"
#include "Theme.hpp"
#include "UiSizes.hpp"

namespace mitcad {
namespace {

constexpr int kGap = 4;      // between two tabs
constexpr int kPad = 6;      // round a tab's icon and name
constexpr int kFromTop = 10; // the first tab under the card's top: its corner stays round
constexpr int kNameRoom = 84; // the widest line of a tab's name, at Text size 100 %

QFont smaller(QFont font) {
  if (font.pointSizeF() > 0) {
    font.setPointSizeF(font.pointSizeF() * 0.82);
  } else {
    font.setPixelSize(std::max(1, qRound(font.pixelSize() * 0.82)));
  }
  return font;
}

// The keyboard's ring, as the title row's settings button draws it
// (PreferenceLinkButton).
void drawFocusRing(QWidget& widget) {
  constexpr double kRing = 1.5;
  constexpr double kInset = kRing / 2.0;
  QPainter painter(&widget);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(QPen(accentColor(surfacePalette(&widget)), kRing));
  painter.setBrush(Qt::NoBrush);
  painter.drawRoundedRect(QRectF(widget.rect()).adjusted(kInset, kInset, -kInset, -kInset), kControlRadius,
                          kControlRadius);
}

bool plainKey(const QKeyEvent& key) {
  return (key.modifiers() & ~Qt::KeyboardModifiers(Qt::KeypadModifier)) == Qt::NoModifier;
}

} // namespace

// A tab: its icon over its name, open towards the card. The one shown takes
// the keyboard (Tab); the arrow keys, Home and End go to the others. As the
// chooser it stands alone for all of them, where they do not fit under one
// another, and a click opens their list.
class RailTab : public QAbstractButton {
public:
  RailTab(const PanelTab& tab, PanelTabRail& rail) : QAbstractButton(&rail), id(tab.id), m_rail(rail), m_iconName(tab.icon) {
    setObjectName(QStringLiteral("panelTab_") + tab.id);
    setText(tab.label);
    setAccessibleName(tab.label);
    setCheckable(true);
    setFocusPolicy(Qt::NoFocus); // a click leaves the keyboard to the panel
    setAttribute(Qt::WA_Hover);
    setCursor(Qt::PointingHandCursor);
    setFont(smaller(font()));
    m_icon = themeIcon(m_iconName);
    keyboardstop::watch(this);
    sayState();
  }
  QSize sizeHint() const override {
    const QFontMetrics metrics(chosenFont()); // the width of the chosen one: none moves
    const QStringList lines = nameLines();
    int widest = 0;
    for (const QString& line : lines) {
      widest = std::max(widest, metrics.horizontalAdvance(line));
    }
    return {std::max(std::min(widest, panelRoomSize(kNameRoom)) + 2 * kPad, panelIconSize(46)),
            panelIconSize(20) + static_cast<int>(lines.size()) * metrics.height() + 2 * kPad + 2};
  }
  void setError(bool on) {
    if (on != m_error) {
      m_error = on;
      sayState();
      update();
    }
  }
  void setChooser(bool on) {
    if (on != m_chooser) {
      m_chooser = on;
      sayState();
      update();
    }
  }
  bool chooser() const { return m_chooser; }
  void setLeft(bool left) {
    if (left != m_left) {
      m_left = left;
      update();
    }
  }
  const QString id;

protected:
  bool event(QEvent* event) override {
    // Its own keys before the window's shortcuts (the view's arrow keys);
    // Enter and Esc stay the panel's OK and Cancel.
    if (event->type() == QEvent::ShortcutOverride) {
      const auto& key = *static_cast<QKeyEvent*>(event);
      if (plainKey(key) && (stepOf(key.key()) != 0 || key.key() == Qt::Key_Space)) {
        event->accept();
        return true;
      }
    }
    return QAbstractButton::event(event);
  }
  void keyPressEvent(QKeyEvent* event) override {
    if (const int step = plainKey(*event) ? stepOf(event->key()) : 0; step != 0) {
      event->accept();
      m_rail.step(step);
      return;
    }
    QAbstractButton::keyPressEvent(event);
  }
  void focusInEvent(QFocusEvent* event) override {
    QAbstractButton::focusInEvent(event);
    keyboardstop::focusIn(this, *event); // only from the user's Tab
    update();
  }
  void focusOutEvent(QFocusEvent* event) override {
    keyboardstop::focusOut(this);
    QAbstractButton::focusOutEvent(event);
    update();
  }
  void changeEvent(QEvent* event) override {
    QAbstractButton::changeEvent(event);
    if (event->type() == QEvent::PaletteChange) {
      m_icon = themeIcon(m_iconName); // drawn for the theme
      update();
    }
  }
  void paintEvent(QPaintEvent*) override {
    {
      QPainter painter(this);
      paintTab(painter);
    }
    if (hasFocus()) {
      drawFocusRing(*this);
    }
  }

private:
  // The keys that go to another tab: one back or on, the first, the last.
  static int stepOf(int key) {
    switch (key) {
    case Qt::Key_Up:
    case Qt::Key_Left:
      return -1;
    case Qt::Key_Down:
    case Qt::Key_Right:
      return 1;
    case Qt::Key_Home:
      return PanelTabRail::kFirst;
    case Qt::Key_End:
      return PanelTabRail::kLast;
    default:
      return 0;
    }
  }
  QFont chosenFont() const {
    QFont bold = font();
    bold.setWeight(QFont::DemiBold);
    return bold;
  }
  QStringList nameLines() const {
    const QFontMetrics metrics(chosenFont());
    return tabCaptionLines(
        text(), [&metrics](const QString& line) { return metrics.horizontalAdvance(line); }, panelRoomSize(kNameRoom));
  }
  // What the red dot and the arrow mean, in words; a name cut short whole.
  void sayState() {
    QStringList says;
    if (m_chooser) {
      says << PanelTabRail::tr("Shows the panel's other tabs");
    }
    if (m_error) {
      says << (m_chooser ? PanelTabRail::tr("A value on one of the tabs needs a look")
                         : PanelTabRail::tr("A value on this tab needs a look"));
    }
    setAccessibleDescription(says.join(QLatin1Char('\n')));
    const QFontMetrics metrics(chosenFont());
    const QStringList lines = nameLines();
    if (std::any_of(lines.begin(), lines.end(), [&metrics](const QString& line) {
          return metrics.horizontalAdvance(line) > panelRoomSize(kNameRoom);
        })) {
      says.prepend(text());
    }
    setToolTip(says.join(QLatin1Char('\n')));
  }
  void paintTab(QPainter& painter) {
    painter.setRenderHint(QPainter::Antialiasing);
    // Rounded away from the card, the side at the card past the edge.
    const QRectF box = QRectF(rect()).adjusted(m_left ? 0.5 : -kCardRadius, 0.5, m_left ? kCardRadius : -0.5, -0.5);
    QPainterPath path;
    path.addRoundedRect(box, kControlRadius + 2, kControlRadius + 2);
    QColor fill = cardFillColor(palette());
    if (!isChecked()) {
      // Behind the card: a little of the text's colour in it.
      const QColor ink = palette().color(QPalette::WindowText);
      const qreal share = underMouse() ? 0.03 : 0.09;
      fill = QColor::fromRgbF(static_cast<float>(fill.redF() * (1 - share) + ink.redF() * share),
                              static_cast<float>(fill.greenF() * (1 - share) + ink.greenF() * share),
                              static_cast<float>(fill.blueF() * (1 - share) + ink.blueF() * share), fill.alphaF());
    }
    painter.setPen(QPen(cardBorderColor(palette()), 1));
    painter.setBrush(fill);
    painter.drawPath(path);
    const QColor accent = accentColor(palette());
    if (isChecked()) {
      painter.setClipPath(path);
      painter.fillRect(m_left ? QRect(0, 0, 3, height()) : QRect(width() - 3, 0, 3, height()), accent);
      painter.setClipping(false);
    }
    const int side = panelIconSize(20);
    const QRect icon((width() - side) / 2, kPad, side, side);
    m_icon.paint(&painter, icon);
    QFont name = font();
    name.setWeight(isChecked() ? QFont::DemiBold : QFont::Normal);
    painter.setFont(name);
    painter.setPen(isChecked() ? accent : palette().color(QPalette::WindowText));
    const QFontMetrics metrics(name);
    QStringList lines = nameLines();
    for (QString& line : lines) {
      line = metrics.elidedText(line, Qt::ElideRight, width() - kPad);
    }
    painter.drawText(QRect(0, icon.bottom() + 2, width(), height() - icon.bottom() - 2 - kPad / 2),
                     Qt::AlignHCenter | Qt::AlignVCenter, lines.join(QLatin1Char('\n')));
    if (m_chooser) {
      // An arrow down beside the icon: a list opens.
      const QPointF at(icon.right() + 7, icon.center().y());
      painter.setPen(QPen(palette().color(QPalette::WindowText), 1.4, Qt::SolidLine, Qt::RoundCap, Qt::RoundJoin));
      painter.setBrush(Qt::NoBrush);
      const QPointF arrow[] = {at + QPointF(-3, -1.5), at + QPointF(0, 1.5), at + QPointF(3, -1.5)};
      painter.drawPolyline(arrow, 3);
    }
    if (m_error) {
      painter.setPen(Qt::NoPen);
      painter.setBrush(errorColor(palette()));
      painter.drawEllipse(QPointF(m_left ? width() - 9 : 9, 9), 3.5, 3.5);
    }
  }

  PanelTabRail& m_rail; // the parent
  QString m_iconName;
  QIcon m_icon;
  bool m_error = false;
  bool m_left = true;
  bool m_chooser = false;
};

namespace {

// A tab as a screen reader has it: a tab of a list of tabs, chosen or not,
// not a check box.
class RailTabInterface : public QAccessibleWidget {
public:
  explicit RailTabInterface(RailTab* tab) : QAccessibleWidget(tab, QAccessible::PageTab), m_tab(tab) {}

  QAccessible::Role role() const override {
    return m_tab->chooser() ? QAccessible::ButtonMenu : QAccessible::PageTab;
  }
  QAccessible::State state() const override {
    QAccessible::State now = QAccessibleWidget::state();
    now.focusable = true;
    now.selectable = !m_tab->chooser();
    now.selected = !m_tab->chooser() && m_tab->isChecked();
    now.hasPopup = m_tab->chooser();
    return now;
  }
  QStringList actionNames() const override {
    return QStringList{QAccessibleActionInterface::pressAction()} + QAccessibleWidget::actionNames();
  }
  void doAction(const QString& name) override {
    if (name == QAccessibleActionInterface::pressAction()) {
      m_tab->click();
    } else {
      QAccessibleWidget::doAction(name);
    }
  }

private:
  RailTab* m_tab;
};

// (Neither RailTab nor PanelTabStrip has a meta object of its own: Qt asks
// for them as the classes they are made from.)
QAccessibleInterface* railFactory(const QString& className, QObject* object) {
  if (className == QLatin1String("QAbstractButton")) {
    if (auto* tab = dynamic_cast<RailTab*>(object)) {
      return new RailTabInterface(tab);
    }
  } else if (className == QLatin1String("QWidget")) {
    if (auto* strip = dynamic_cast<PanelTabStrip*>(object)) {
      return new QAccessibleWidget(strip, QAccessible::StaticText);
    }
  } else if (auto* rail = qobject_cast<PanelTabRail*>(object);
             rail != nullptr && className == QLatin1String(PanelTabRail::staticMetaObject.className())) {
    return new QAccessibleWidget(rail, QAccessible::PageTabList);
  }
  return nullptr;
}

void installRailFactory() {
  static bool installed = false;
  if (!installed) {
    installed = true;
    QAccessible::installFactory(&railFactory);
  }
}

} // namespace

PanelTabRail::PanelTabRail(CommandPanel& panel, QWidget& page, std::function<void()> chosen)
    : QWidget(&page), m_panel(&panel), m_page(&page), m_chosen(std::move(chosen)) {
  setObjectName(QStringLiteral("panelTabRail"));
  setAccessibleName(tr("Tabs"));
  installRailFactory();
  for (const PanelTab& tab : panel.definition().tabs) {
    auto* button = new RailTab(tab, *this);
    connect(button, &QAbstractButton::clicked, this, [this, button] {
      if (button->chooser()) {
        openChooser(*button);
      } else {
        choose(button->id);
      }
    });
    button->installEventFilter(&panel); // Tab goes on in the panel's order (stepFocus)
    m_tabs.push_back(button);
  }
  page.installEventFilter(this);
  connect(&panel, &CommandPanel::tabsChanged, this, &PanelTabRail::refresh);
  connect(&page, &QObject::destroyed, this, [this] {
    cover(0);
    tellPlace({});
    deleteLater();
  });
  refresh();
}

RailTab* PanelTabRail::current() const {
  const auto found = std::find_if(m_tabs.begin(), m_tabs.end(), [this](const RailTab* tab) {
    return m_panel && tab->id == m_panel->currentTab() && m_shown.contains(tab->id);
  });
  return found != m_tabs.end() ? *found : nullptr;
}

void PanelTabRail::choose(const QString& id) {
  // With the keyboard on the tabs it stays there, on the one chosen.
  const bool keyboard = std::any_of(m_tabs.begin(), m_tabs.end(), [](const RailTab* tab) { return tab->hasFocus(); });
  if (!keyboard && m_chosen) {
    m_chosen();
  }
  if (m_panel) {
    m_panel->setTab(id, true);
  }
  refresh();
}

void PanelTabRail::step(int by) {
  const qsizetype at = m_panel ? m_shown.indexOf(m_panel->currentTab()) : -1;
  if (at < 0) {
    return;
  }
  const qsizetype last = m_shown.size() - 1;
  const qsizetype to = by == kFirst ? 0 : by == kLast ? last : std::clamp<qsizetype>(at + by, 0, last);
  if (to != at) {
    choose(m_shown.at(to));
  }
}

void PanelTabRail::openChooser(RailTab& from) {
  auto* menu = new QMenu(this);
  menu->setObjectName(QStringLiteral("panelTabMenu"));
  menu->setAttribute(Qt::WA_DeleteOnClose);
  for (const RailTab* tab : m_tabs) {
    if (!m_shown.contains(tab->id)) {
      continue;
    }
    const bool wrong = m_panel && m_panel->tabHasError(tab->id);
    QAction* action = menu->addAction(wrong ? tr("%1: check the values").arg(tab->text()) : tab->text());
    action->setCheckable(true);
    action->setChecked(tab == &from);
    connect(action, &QAction::triggered, this, [this, id = tab->id] { choose(id); });
  }
  from.setChecked(true); // the click on it turned it off
  menu->popup(from.mapToGlobal(QPoint(0, from.height())));
}

void PanelTabRail::refresh() {
  if (!m_panel) {
    return;
  }
  QStringList shown;
  bool wrong = false; // a value on any of them
  for (const PanelTab& tab : m_panel->shownTabs()) {
    shown << tab.id;
    wrong = wrong || m_panel->tabHasError(tab.id);
  }
  const bool changed = shown != m_shown;
  m_shown = shown;
  for (RailTab* tab : m_tabs) {
    const bool here = tab->id == m_panel->currentTab();
    tab->setChecked(here);
    tab->setFocusPolicy(here ? Qt::TabFocus : Qt::NoFocus);
    tab->setError(m_chooser ? wrong : m_panel->tabHasError(tab->id));
  }
  m_panel->setTabStop(current());
  if (changed || m_chooser) {
    place();
  } else {
    showTabs();
  }
}

// The tabs there is room for shown, the keyboard with the one chosen: moved
// before the tab that has it goes, which would hand it to a field.
void PanelTabRail::showTabs() {
  RailTab* here = current();
  const auto wanted = [this, here](const RailTab* tab) {
    return m_shown.contains(tab->id) && (!m_chooser || tab == here);
  };
  for (RailTab* tab : m_tabs) {
    tab->setChooser(m_chooser);
    if (wanted(tab)) {
      tab->show();
    }
  }
  if (here != nullptr && !here->hasFocus() &&
      std::any_of(m_tabs.begin(), m_tabs.end(), [](const RailTab* tab) { return tab->hasFocus(); })) {
    keyboardstop::give(here);
    here->setFocus(Qt::OtherFocusReason);
  }
  for (RailTab* tab : m_tabs) {
    if (!wanted(tab)) {
      tab->hide();
    }
  }
}

void PanelTabRail::place() {
  if (!m_page || !m_panel) {
    return;
  }
  // The card or the dock the page is in now.
  QWidget* card = m_page->parentWidget();
  while (card != nullptr && qobject_cast<GlassCard*>(card) == nullptr && qobject_cast<QDockWidget*>(card) == nullptr) {
    card = card->parentWidget();
  }
  if (card != m_card) {
    if (m_card) {
      m_card->removeEventFilter(this);
    }
    m_card = card;
    if (card != nullptr) {
      card->installEventFilter(this);
    }
  }
  // The page's left margin, the wider for the tabs in it.
  const auto giveMargin = [this](int margin) {
    if (margin != m_margin && m_page->layout() != nullptr) {
      QMargins margins = m_page->layout()->contentsMargins();
      margins.setLeft(margins.left() + margin - m_margin);
      m_margin = margin;
      m_page->layout()->setContentsMargins(margins);
    }
  };
  if (m_shown.isEmpty()) {
    giveMargin(0);
  }
  if (m_shown.isEmpty() || !m_page->isVisible()) {
    hide();
    cover(0);
    tellPlace({});
    return;
  }
  int width = 0;
  int height = 0;
  for (const RailTab* tab : m_tabs) {
    if (m_shown.contains(tab->id)) {
      width = std::max(width, tab->sizeHint().width());
      height += tab->sizeHint().height() + kGap;
    }
  }
  m_panel->setTabsHeight(height + 2 * kFromTop);
  // Beside the card, on its left or else its right; inside the page where
  // the card is a window of its own or has room on neither side.
  const QRect beside = card != nullptr ? card->geometry() : QRect();
  const bool left = card == nullptr || beside.left() >= width;
  const bool inside = card == nullptr || card->isWindow() || card->parentWidget() == nullptr ||
                      (!left && card->parentWidget()->width() - beside.right() < width);
  QWidget* host = inside ? m_page.data() : card->parentWidget();
  if (parentWidget() != host) {
    setParent(host);
  }
  giveMargin(inside ? width + kPad : 0);
  // As many under one another as the window has room for, else one that
  // opens the list of them.
  const int top = inside ? 0 : beside.top() + kFromTop;
  m_chooser = m_shown.size() > 1 && height - kGap > host->height() - top;
  if (m_chooser) {
    const RailTab* here = current();
    height = here != nullptr ? here->sizeHint().height() + kGap : height;
    const bool wrong =
        std::any_of(m_shown.begin(), m_shown.end(), [this](const QString& id) { return m_panel->tabHasError(id); });
    for (RailTab* tab : m_tabs) {
      tab->setError(wrong);
    }
  } else {
    for (RailTab* tab : m_tabs) {
      tab->setError(m_panel->tabHasError(tab->id));
    }
  }
  QRect box(0, 0, width, height);
  if (!inside) {
    // Over the card's hairline border: the chosen tab is one with the card.
    box.moveTopLeft({left ? beside.left() - width + 1 : beside.right(), top});
  }
  setGeometry(box);
  showTabs();
  int y = 0;
  QStringList places;
  for (RailTab* tab : m_tabs) {
    tab->setLeft(left || inside);
    if (!m_shown.contains(tab->id) || (m_chooser && tab != current())) {
      continue;
    }
    tab->setGeometry(0, y, width, tab->sizeHint().height());
    y += tab->height() + kGap;
    const QPoint at = GlassCard::mapToHost(tab, tab->rect().center());
    places << QStringLiteral("%1 at %2,%3").arg(tab->id).arg(at.x()).arg(at.y());
  }
  show();
  raise();
  cover(inside || !left ? 0 : width);
  tellPlace(QRect(mapToGlobal(QPoint(0, 0)), size()));
  const QString line = m_chooser ? QStringLiteral("list, ") + places.join(QString()) : places.join(QStringLiteral(", "));
  if (line != m_logged) {
    m_logged = line;
    qDebug().noquote() << QStringLiteral("Panel %1 tabs: %2").arg(m_panel->definition().name, line);
  }
}

void PanelTabRail::tellPlace(const QRect& global) {
  if (global != m_told) {
    m_told = global;
    if (moved) {
      moved(global);
    }
  }
}

void PanelTabRail::cover(int width) {
  if (width != m_covered) {
    m_covered = width;
    if (viewCovered) {
      viewCovered(width);
    }
  }
}

bool PanelTabRail::eventFilter(QObject* watched, QEvent* event) {
  switch (event->type()) {
  case QEvent::Show:
  case QEvent::Hide:
  case QEvent::Move:
  case QEvent::Resize:
  case QEvent::ParentChange:
  case QEvent::ZOrderChange:
    // After the event: the widget has its new place then.
    QMetaObject::invokeMethod(this, &PanelTabRail::place, Qt::QueuedConnection);
    break;
  default:
    break;
  }
  return QWidget::eventFilter(watched, event);
}

PanelTabsButton::PanelTabsButton(CommandPanel& panel) : QToolButton(&panel), m_panel(&panel) {
  setText(tr("Tabs"));
  setToolTip(tr("Shows the settings on tabs, or all of them in one list"));
  setIcon(themeIcon(QStringLiteral("panel-tabs")));
  setToolButtonStyle(Qt::ToolButtonIconOnly);
  setAutoRaise(true);
  setCheckable(true);
  setChecked(panel.tabbed());
  // Tab reaches it; a click leaves the keyboard where it was.
  setFocusPolicy(Qt::TabFocus);
  connect(this, &QToolButton::toggled, this, [this](bool on) {
    if (m_panel) {
      m_panel->setTabsOn(on);
    }
  });
  keyboardstop::watch(this);
}

bool PanelTabsButton::event(QEvent* event) {
  // Space is the button's, never a shortcut of the window; Enter stays the
  // panel's OK.
  if (event->type() == QEvent::ShortcutOverride) {
    const auto& key = *static_cast<QKeyEvent*>(event);
    if (plainKey(key) && key.key() == Qt::Key_Space) {
      event->accept();
      return true;
    }
  }
  return QToolButton::event(event);
}

void PanelTabsButton::focusInEvent(QFocusEvent* event) {
  QToolButton::focusInEvent(event);
  keyboardstop::focusIn(this, *event);
}

void PanelTabsButton::focusOutEvent(QFocusEvent* event) {
  keyboardstop::focusOut(this);
  QToolButton::focusOutEvent(event);
}

void PanelTabsButton::changeEvent(QEvent* event) {
  QToolButton::changeEvent(event);
  if (event->type() == QEvent::PaletteChange) {
    setIcon(themeIcon(QStringLiteral("panel-tabs")));
  }
}

void PanelTabsButton::initStyleOption(QStyleOptionToolButton* option) const {
  QToolButton::initStyleOption(option);
  option->state &= ~QStyle::State_HasFocus; // the ring is paintEvent's
}

void PanelTabsButton::paintEvent(QPaintEvent* event) {
  QToolButton::paintEvent(event);
  if (hasFocus()) {
    drawFocusRing(*this);
  }
}

PanelTabStrip::PanelTabStrip(CommandPanel& panel) : m_panel(&panel) {
  installRailFactory();
  setObjectName(QStringLiteral("panelTabStrip"));
  setFont(smaller(font()));
  setSizePolicy(QSizePolicy::Ignored, QSizePolicy::Fixed);
  connect(&panel, &CommandPanel::tabsChanged, this, [this] { refresh(); });
  refresh();
}

void PanelTabStrip::refresh() {
  const QStringList values = m_panel && m_panel->tabbed() ? m_panel->tabStrip() : QStringList();
  if (values != m_values) {
    m_values = values;
    setToolTip(values.join(QLatin1Char('\n')));
    setAccessibleName(values.join(QStringLiteral(", ")));
    m_height = 0;
    updateGeometry();
    update();
  }
  setVisible(!values.isEmpty());
}

std::vector<QRect> PanelTabStrip::boxes(int width) const {
  std::vector<QRect> all;
  const QFontMetrics metrics(font());
  const int high = metrics.height() + 6;
  int x = 0;
  int y = 6;
  for (const QString& value : m_values) {
    const int wide = std::min(metrics.horizontalAdvance(value) + 14, width);
    if (x > 0 && x + wide > width) {
      x = 0;
      y += high + 4;
    }
    if (y > 6 + high + 4) {
      break;
    }
    all.emplace_back(x, y, wide, high);
    x += wide + 5;
  }
  return all;
}

QSize PanelTabStrip::sizeHint() const {
  const std::vector<QRect> all = boxes(width());
  return {0, all.empty() ? 0 : all.back().bottom() + 1 + 6};
}

void PanelTabStrip::resizeEvent(QResizeEvent* event) {
  QWidget::resizeEvent(event);
  if (const int height = sizeHint().height(); height != m_height) {
    m_height = height; // more or fewer lines at this width
    updateGeometry();
  }
}

void PanelTabStrip::paintEvent(QPaintEvent*) {
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  const std::vector<QRect> all = boxes(width());
  QColor fill = palette().color(QPalette::WindowText);
  fill.setAlphaF(0.08F);
  for (std::size_t i = 0; i < all.size(); ++i) {
    painter.setPen(Qt::NoPen);
    painter.setBrush(fill);
    painter.drawRoundedRect(all[i], all[i].height() / 2.0, all[i].height() / 2.0);
    painter.setPen(palette().color(QPalette::WindowText));
    // Cut short only where the panel is narrower than the value.
    const QString& value = m_values[static_cast<qsizetype>(i)];
    painter.drawText(all[i].adjusted(7, 0, -7, 0), Qt::AlignVCenter | Qt::AlignLeft | Qt::TextDontClip,
                     all[i].width() < width() ? value
                                              : fontMetrics().elidedText(value, Qt::ElideRight, all[i].width() - 14));
  }
}

} // namespace mitcad
