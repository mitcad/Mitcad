// SPDX-License-Identifier: MIT
#include "drawings/DraftTextToolbar.hpp"

#include <algorithm>
#include <cmath>
#include <optional>
#include <utility>

#include <QAction>
#include <QActionGroup>
#include <QApplication>
#include <QChar>
#include <QColor>
#include <QComboBox>
#include <QDebug>
#include <QEvent>
#include <QFocusEvent>
#include <QFontDatabase>
#include <QHBoxLayout>
#include <QJsonObject>
#include <QKeyEvent>
#include <QKeySequence>
#include <QMargins>
#include <QMenu>
#include <QPalette>
#include <QPoint>
#include <QSize>
#include <QToolButton>
#include <QVariant>

#include "../framework/Diagnostics.hpp"
#include "../framework/FlowLayout.hpp"
#include "../framework/Icons.hpp"
#include "../framework/Theme.hpp"
#include "../framework/UiSizes.hpp"
#include "DraftTextEditor.hpp"

namespace mitcad::drawings {
namespace {

constexpr int kMargin = 4;       // the card's room around its controls
constexpr int kGroupSpacing = 8; // between two groups
constexpr int kSpacing = 4;      // between two controls of a group

// The heights offered, over the text's.
constexpr double kHeights[] = {0.5, 0.7, 0.8, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0};
// The line spacings offered, factors of the text's lines.
constexpr double kLineSpacings[] = {0.8, 1.0, 1.25, 1.5, 2.0};

// The Color choice's item for the text's own color.
const QString kOwnColor = QStringLiteral("own");
// The role marking an item that shows a font or a height the choice does
// not offer.
constexpr int kExtraRole = Qt::UserRole + 11;

QString percent(double factor) {
  return QString::number(factor * 100.0, 'g', 6) + QChar(QChar::Nbsp) + QLatin1Char('%');
}

// What all the formats have at `key` (undefined: none sets it); none when
// they differ.
std::optional<QJsonValue> shared(const QList<QJsonObject>& formats, const QString& key) {
  const QJsonValue first = formats.constFirst().value(key);
  const bool same = std::all_of(formats.begin(), formats.end(),
                                [&first, &key](const QJsonObject& format) { return format.value(key) == first; });
  return same ? std::optional<QJsonValue>(first) : std::nullopt;
}

void removeExtra(QComboBox* combo) {
  const int extra = combo->findData(true, kExtraRole);
  if (extra >= 0) {
    combo->removeItem(extra);
  }
}

} // namespace

DraftTextToolbar::DraftTextToolbar(DraftTextEditor* editor, DraftTextColors colors, QWidget* parent)
    : GlassCard(parent), m_editor(editor), m_colors(std::move(colors)) {
  setObjectName(QStringLiteral("draftTextToolbar"));
  setAccessibleName(tr("Text formatting"));
  setCursor(Qt::ArrowCursor);
  // A click on the card or a control leaves the keyboard with the text, or
  // gives it back from a control reached with Tab.
  setFocusPolicy(Qt::ClickFocus);
  setFocusProxy(editor);

  m_content = new QWidget;
  new FlowLayout(m_content, kGroupSpacing);
  addTextGroup();
  addLetterGroup();
  addParagraphGroup();
  setContent(m_content, QMargins(kMargin, kMargin, kMargin, kMargin));
  styleButtons();

  // Tab in the text goes on through the controls.
  QWidget* before = editor;
  for (QWidget* control : std::as_const(m_controls)) {
    control->installEventFilter(this);
    if (before->window() == control->window()) {
      setTabOrder(before, control);
    }
    before = control;
  }

  connect(editor, &DraftTextEditor::formattingChanged, this, &DraftTextToolbar::refresh);
  connect(editor, &QTextEdit::cursorPositionChanged, this, &DraftTextToolbar::refresh);
  connect(editor, &QTextEdit::selectionChanged, this, &DraftTextToolbar::refresh);
  connect(editor, &QTextEdit::textChanged, this, &DraftTextToolbar::refresh);
}

QWidget* DraftTextToolbar::addGroup() {
  auto* group = new QWidget(m_content);
  auto* row = new QHBoxLayout(group);
  row->setContentsMargins(0, 0, 0, 0);
  row->setSpacing(kSpacing);
  m_content->layout()->addWidget(group);
  return group;
}

QToolButton* DraftTextToolbar::addButton(QWidget* group, const char* name, const char* icon, const QString& text,
                                         const QString& tip) {
  auto* button = new QToolButton(group);
  button->setObjectName(QString::fromLatin1(name));
  button->setIcon(themeIcon(QString::fromLatin1(icon)));
  button->setIconSize(uiIconSize(16, 16));
  button->setText(text);
  button->setToolTip(QStringLiteral("%1: %2").arg(text, tip));
  button->setAccessibleName(text);
  button->setToolButtonStyle(Qt::ToolButtonIconOnly);
  button->setAutoRaise(true);
  button->setFocusPolicy(Qt::TabFocus);
  group->layout()->addWidget(button);
  m_buttons.append(button);
  m_controls.append(button);
  return button;
}

void DraftTextToolbar::addToggle(QWidget* group, const QString& key, const char* name, const char* icon,
                                 const QString& text, const QString& tip) {
  QToolButton* button = addButton(group, name, icon, text, tip);
  button->setCheckable(true);
  m_toggles.insert(key, button);
  connect(button, &QToolButton::clicked, this, [this, key] { m_editor->toggleSpan(key); });
}

QMenu* DraftTextToolbar::addMenu(QToolButton* button) {
  auto* menu = new QMenu(button);
  menu->setObjectName(button->objectName() + QStringLiteral("Menu"));
  button->setMenu(menu);
  button->setPopupMode(QToolButton::InstantPopup);
  return menu;
}

void DraftTextToolbar::addField(QWidget* group, QComboBox* combo, const char* name, const QString& text,
                                const QString& tip) {
  combo->setObjectName(QString::fromLatin1(name));
  combo->setAccessibleName(text);
  combo->setToolTip(QStringLiteral("%1: %2").arg(text, tip));
  combo->setFocusPolicy(Qt::TabFocus);
  group->layout()->addWidget(combo);
  m_controls.append(combo);
}

// The font, the height and the color.
void DraftTextToolbar::addTextGroup() {
  QWidget* group = addGroup();
  m_font = new QComboBox(group);
  m_font->setSizeAdjustPolicy(QComboBox::AdjustToMinimumContentsLengthWithIcon);
  m_font->setMinimumContentsLength(14);
  m_font->addItem(tr("Style's Font"), QString());
  for (const QString& family : QFontDatabase::families()) {
    if (!QFontDatabase::isPrivateFamily(family)) {
      m_font->addItem(family, family);
    }
  }
  addField(group, m_font, "draftTextFont", tr("Font"),
           tr("The font of the selected letters; Style's Font takes the text style's"));
  connect(m_font, &QComboBox::activated, this,
          [this](int index) { m_editor->setSpanFont(m_font->itemData(index).toString()); });

  m_height = new QComboBox(group);
  for (const double factor : kHeights) {
    m_height->addItem(percent(factor), factor);
  }
  addField(group, m_height, "draftTextHeight", tr("Letter Height"),
           tr("The height of the selected letters, as a share of the text's height"));
  connect(m_height, &QComboBox::activated, this,
          [this](int index) { m_editor->setSpanHeight(m_height->itemData(index).toDouble()); });

  if (!m_colors.make || !m_colors.show || !m_colors.ask) {
    return;
  }
  m_color = m_colors.make();
  m_color->insertItem(0, tr("Text's Color"), kOwnColor);
  addField(group, m_color, "draftTextColor", tr("Letter Color"),
           tr("The color of the selected letters; Text's Color takes the text's own"));
  connect(m_color, &QComboBox::activated, this, [this](int index) {
    const QString key = m_color->itemData(index).toString();
    if (key == kOwnColor) {
      m_editor->setSpanColor(QJsonValue(QJsonValue::Undefined));
      return;
    }
    const QJsonValue before = m_editor->selectedSpans().constFirst().value(QStringLiteral("color"));
    // Index Color… and True Color… ask in a dialog of their own.
    const QJsonValue color = m_colors.ask(key, window(), before);
    if (color.isUndefined()) {
      refresh();
    } else {
      m_editor->setSpanColor(color);
    }
  });
}

// What a span turns on and off, and the stack.
void DraftTextToolbar::addLetterGroup() {
  QWidget* group = addGroup();
  const auto keyed = [](const QString& tip, Qt::Key key) {
    return QStringLiteral("%1 (%2)").arg(tip, QKeySequence(Qt::CTRL | key).toString(QKeySequence::NativeText));
  };
  addToggle(group, QStringLiteral("bold"), "draftTextBold", "text-bold", tr("Bold"),
            keyed(tr("Makes the selected letters bold, or plain again"), Qt::Key_B));
  addToggle(group, QStringLiteral("italic"), "draftTextItalic", "text-italic", tr("Italic"),
            keyed(tr("Slants the selected letters, or sets them upright again"), Qt::Key_I));
  addToggle(group, QStringLiteral("underline"), "draftTextUnderline", "text-underline", tr("Underline"),
            keyed(tr("Draws a line under the selected letters, or takes it away"), Qt::Key_U));
  addToggle(group, QStringLiteral("overline"), "draftTextOverline", "text-overline", tr("Overline"),
            tr("Draws a line over the selected letters, or takes it away"));
  addToggle(group, QStringLiteral("strike"), "draftTextStrike", "text-strike", tr("Strikethrough"),
            tr("Draws a line through the selected letters, or takes it away"));
  m_stack = addButton(group, "draftTextStack", "text-stack", tr("Stack"),
                      tr("Makes letters around /, # or ^ a fraction or tolerance, or a stack plain letters again"));
  m_stack->setCheckable(true);
  connect(m_stack, &QToolButton::clicked, this, [this] { m_editor->toggleStack(); });
}

// The paragraphs' alignment, lists and line spacing, and the symbols.
void DraftTextToolbar::addParagraphGroup() {
  QWidget* group = addGroup();
  const auto align = [this, group](const QString& to, const char* name, const char* icon, const QString& text,
                                   const QString& tip) {
    QToolButton* button = addButton(group, name, icon, text, tip);
    button->setCheckable(true);
    m_aligns.insert(to, button);
    connect(button, &QToolButton::clicked, this, [this, to] { m_editor->setParagraphAlign(to); });
  };
  align(QStringLiteral("left"), "draftTextAlignLeft", "text-align-left", tr("Align Left"),
        tr("Sets the selected paragraphs to the left; again gives them the text's own alignment"));
  align(QStringLiteral("center"), "draftTextAlignCenter", "text-align-center", tr("Align Center"),
        tr("Centers the selected paragraphs; again gives them the text's own alignment"));
  align(QStringLiteral("right"), "draftTextAlignRight", "text-align-right", tr("Align Right"),
        tr("Sets the selected paragraphs to the right; again gives them the text's own alignment"));

  using List = DraftTextEditor::List;
  m_list = addButton(group, "draftTextList", "text-list", tr("List"),
                     tr("Makes the selected paragraphs a list with bullets, numbers or letters"));
  m_list->setCheckable(true);
  // Pressed with the keyboard it would toggle: it shows the paragraphs' list.
  connect(m_list, &QToolButton::clicked, this, &DraftTextToolbar::refresh);
  QMenu* lists = addMenu(m_list);
  auto* kinds = new QActionGroup(lists);
  const QList<std::pair<List, QString>> choices = {{List::None, tr("No List")},
                                                   {List::Bullets, tr("Bullets")},
                                                   {List::Numbers, tr("Numbers")},
                                                   {List::Letters, tr("Letters")}};
  for (const auto& [list, label] : choices) {
    QAction* action = lists->addAction(label);
    action->setCheckable(true);
    action->setData(static_cast<int>(list));
    kinds->addAction(action);
  }
  connect(lists, &QMenu::aboutToShow, this, [this, lists] {
    for (QAction* action : lists->actions()) {
      action->setChecked(action->data().toInt() == static_cast<int>(m_editor->list()));
    }
  });
  connect(lists, &QMenu::triggered, this,
          [this](const QAction* action) { m_editor->setList(static_cast<List>(action->data().toInt())); });

  QToolButton* spacing = addButton(group, "draftTextLineSpacing", "text-line-spacing", tr("Line Spacing"),
                                   tr("The distance between the lines of the selected paragraphs"));
  QMenu* spacings = addMenu(spacing);
  auto* factors = new QActionGroup(spacings);
  const auto factor = [spacings, factors](const QString& label, double value) {
    QAction* action = spacings->addAction(label);
    action->setCheckable(true);
    action->setData(value);
    factors->addAction(action);
  };
  factor(tr("Text's Spacing"), 0.0);
  for (const double value : kLineSpacings) {
    factor(percent(value), value);
  }
  connect(spacings, &QMenu::aboutToShow, this, [this, spacings, factors] {
    const std::optional<QJsonValue> now = shared(m_editor->selectedParagraphs(), QStringLiteral("spacing"));
    // None checked for paragraphs that differ or a factor not offered.
    factors->setExclusive(false);
    for (QAction* action : spacings->actions()) {
      const double value = now ? now->toObject().value(QStringLiteral("factor")).toDouble() : -1.0;
      action->setChecked(std::abs(action->data().toDouble() - value) < 1e-9);
    }
    factors->setExclusive(true);
  });
  connect(spacings, &QMenu::triggered, this,
          [this](const QAction* action) { m_editor->setLineSpacing(action->data().toDouble()); });

  QToolButton* symbol =
      addButton(group, "draftTextSymbol", "text-symbol", tr("Symbol"), tr("Inserts a sign where the caret is"));
  QMenu* symbols = addMenu(symbol);
  const QList<std::pair<char16_t, QString>> signs = {
      {u'\u00B0', tr("Degrees")},      {u'\u00B1', tr("Plus or Minus")}, {u'\u00D8', tr("Diameter")},
      {u'\u00D7', tr("Times")},        {u'\u00B2', tr("Squared")},       {u'\u00B3', tr("Cubed")},
      {u'\u2248', tr("Almost Equal")}, {u'\u2220', tr("Angle")},         {u'\u2126', tr("Ohm")}};
  for (const auto& [sign, label] : signs) {
    const QString letter{QChar(sign)};
    QAction* action = symbols->addAction(QStringLiteral("%1  %2").arg(letter, label));
    action->setData(letter);
  }
  connect(symbols, &QMenu::triggered, this,
          [this](const QAction* action) { m_editor->insertLetters(action->data().toString()); });
}

void DraftTextToolbar::styleButtons() {
  // Flat, with the hover and press tints of the text color; a chosen one
  // outlined and tinted in the accent, the keyboard's with a thicker
  // outline.
  const auto tint = [](const QColor& color, int alpha) {
    return QStringLiteral("rgba(%1, %2, %3, %4)").arg(color.red()).arg(color.green()).arg(color.blue()).arg(alpha);
  };
  const QColor text = palette().color(QPalette::ButtonText);
  const QColor accent = accentColor(palette());
  const QString sheet =
      QStringLiteral("QToolButton { border: none; background: transparent; border-radius: %1px; padding: 4px; }"
                     "QToolButton:hover { background: %2; }"
                     "QToolButton:pressed { background: %3; }"
                     "QToolButton:checked { border: 1px solid %4; background: %5; padding: 3px; }"
                     "QToolButton:focus { border: 2px solid %4; padding: 2px; }"
                     "QToolButton:disabled { background: transparent; }")
          .arg(QString::number(kControlRadius), tint(text, 20), tint(text, 36), accent.name(), tint(accent, 51));
  for (QToolButton* button : std::as_const(m_buttons)) {
    button->setStyleSheet(sheet);
  }
}

QSize DraftTextToolbar::sizeWithin(int available) const {
  const QLayout* flow = m_content->layout();
  int line = 0;
  for (int i = 0; i < flow->count(); ++i) {
    line += flow->itemAt(i)->sizeHint().width() + (i > 0 ? kGroupSpacing : 0);
  }
  const int least = flow->minimumSize().width();
  const int inside = std::max(least, std::min(line, available - 2 * kMargin));
  return QSize(inside + 2 * kMargin, heightForContent(flow->heightForWidth(inside)));
}

void DraftTextToolbar::showFont(const QJsonValue& font, bool mixed) {
  removeExtra(m_font);
  if (mixed) {
    m_font->setCurrentIndex(-1);
    return;
  }
  const QString family = font.toString();
  int index = family.isEmpty() ? 0 : m_font->findData(family, Qt::UserRole, Qt::MatchFixedString);
  if (index < 0) {
    // One not installed, as the text names it.
    index = 1;
    m_font->insertItem(index, family, family);
    m_font->setItemData(index, true, kExtraRole);
  }
  m_font->setCurrentIndex(index);
}

void DraftTextToolbar::showHeight(double factor, bool fixed, bool mixed) {
  removeExtra(m_height);
  // A height of the letters' own in the drawing's unit is no share.
  m_height->setPlaceholderText(fixed ? tr("Fixed") : QString());
  if (fixed || mixed) {
    m_height->setCurrentIndex(-1);
    return;
  }
  int place = 0;
  while (place < m_height->count() && m_height->itemData(place).toDouble() < factor - 1e-9) {
    ++place;
  }
  if (place == m_height->count() || std::abs(m_height->itemData(place).toDouble() - factor) > 1e-9) {
    m_height->insertItem(place, percent(factor), factor);
    m_height->setItemData(place, true, kExtraRole);
  }
  m_height->setCurrentIndex(place);
}

void DraftTextToolbar::refresh() {
  if (!m_editor->isOpen() || !m_editor->isRich()) {
    return;
  }
  const QList<QJsonObject> spans = m_editor->selectedSpans();
  for (auto it = m_toggles.cbegin(); it != m_toggles.cend(); ++it) {
    const std::optional<QJsonValue> on = shared(spans, it.key());
    it.value()->setChecked(on && on->toBool());
  }
  const std::optional<QJsonValue> font = shared(spans, QStringLiteral("font"));
  showFont(font.value_or(QJsonValue()), !font);
  const std::optional<QJsonValue> height = shared(spans, QStringLiteral("height"));
  const std::optional<QJsonValue> fixed = shared(spans, QStringLiteral("absolute_height"));
  showHeight(height ? height->toDouble(1.0) : 1.0, fixed && fixed->isDouble(), !height || !fixed);
  if (m_color != nullptr) {
    const std::optional<QJsonValue> color = shared(spans, QStringLiteral("color"));
    const bool own = color && (color->isDouble() || color->isString());
    m_colors.show(m_color, own ? *color : QJsonValue(), spans.constFirst().value(QStringLiteral("rgb")).toString());
    if (color && !own) {
      m_color->setCurrentIndex(m_color->findData(kOwnColor));
    }
  }
  const bool stacked = m_editor->isStacked();
  m_stack->setChecked(stacked);
  m_stack->setEnabled(stacked || m_editor->canStack());

  const std::optional<QJsonValue> align = shared(m_editor->selectedParagraphs(), QStringLiteral("align"));
  for (auto it = m_aligns.cbegin(); it != m_aligns.cend(); ++it) {
    it.value()->setChecked(align && align->toString() == it.key());
  }
  m_list->setChecked(m_editor->list() != DraftTextEditor::List::None);
}

void DraftTextToolbar::logPlaces() const {
  if (!uiPlacesLogged()) {
    return;
  }
  for (const QToolButton* button : m_buttons) {
    const QPoint at = mapToHost(button, button->rect().center());
    qDebug().noquote()
        << QStringLiteral("Drafting text toolbar %1 at %2,%3").arg(button->objectName()).arg(at.x()).arg(at.y());
  }
}

bool DraftTextToolbar::eventFilter(QObject* watched, QEvent* event) {
  if (event->type() == QEvent::FocusOut &&
      static_cast<QFocusEvent*>(event)->reason() == Qt::MouseFocusReason &&
      m_controls.contains(qobject_cast<QWidget*>(watched))) {
    const QWidget* now = QApplication::focusWidget();
    if (now != nullptr && now != m_editor && !isAncestorOf(now)) {
      emit left();
    }
  }
  return GlassCard::eventFilter(watched, event);
}

void DraftTextToolbar::keyPressEvent(QKeyEvent* event) {
  // A key no control took: Esc goes back to the text, the others do not
  // reach the drawing under the toolbar.
  if (event->key() == Qt::Key_Escape) {
    m_editor->setFocus(Qt::OtherFocusReason);
  }
  event->accept();
}

void DraftTextToolbar::changeEvent(QEvent* event) {
  GlassCard::changeEvent(event);
  if (event->type() == QEvent::PaletteChange || event->type() == QEvent::ApplicationPaletteChange) {
    styleButtons();
  }
}

} // namespace mitcad::drawings
