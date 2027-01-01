// SPDX-License-Identifier: MIT
#include "PreferenceLinks.hpp"

#include <cstring>
#include <utility>

#include <QApplication>
#include <QDebug>
#include <QEvent>
#include <QFocusEvent>
#include <QKeyEvent>
#include <QPainter>
#include <QPen>
#include <QPointer>
#include <QRectF>
#include <QRegularExpression>
#include <QStyle>
#include <QStyleOptionToolButton>
#include <QTimer>

#include "ChromeStyle.hpp"
#include "Command.hpp"
#include "GlassCard.hpp"
#include "Icons.hpp"
#include "KeyboardStop.hpp"
#include "PreferencesSearch.hpp"
#include "TestSync.hpp"
#include "Theme.hpp"
#include "UiSizes.hpp"

namespace mitcad {
namespace {

// The settings a field's value or starting value comes from (mitcad#3246):
// the page by its id and the control by its object name, as
// ViewController::showPreferences builds them; the labels as Preferences
// shows them (the same source texts and contexts, so translated alike).
// Preferences › Design › Default distance is read by the fields marked
// InputDef::withDefaultDistance, Extrude › Extrude starts with by the
// Operation of a command with CommandDef::autoOperation (settingsLinkOf),
// Design › Use drop-down lists for command options by every icon choice;
// the pages since mitcad#5812 (view/PreferencePages: Extrude's card and the
// Selection card have pages of their own).
const std::vector<PreferenceLink>& linkTable() {
  static const std::vector<PreferenceLink> links{
      {kExtrudeStartLink, "extrude", QT_TRANSLATE_NOOP("View", "Extrude"), "preferencesExtrudeStart",
       QT_TRANSLATE_NOOP("mitcad::ViewController", "E&xtrude starts with:"), "mitcad::ViewController",
       QT_TRANSLATE_NOOP("mitcad::PreferenceLinks", "A new extrusion starts with it; an edit keeps its own."),
       PreferenceApplies::Start},
      {kDefaultDistanceLink, "design", QT_TRANSLATE_NOOP("View", "Design"), "preferencesDefaultDistance",
       QT_TRANSLATE_NOOP("mitcad::ViewController", "Default &distance:"), "mitcad::ViewController",
       QT_TRANSLATE_NOOP("mitcad::PreferenceLinks",
                         "A new feature's distance starts with it unless it is Off; an edit keeps its own."),
       PreferenceApplies::Start},
      {kShowProfilesLink, "sketch", QT_TRANSLATE_NOOP("View", "Sketch"), "showProfilesOnOpen",
       QT_TRANSLATE_NOOP("mitcad::ViewController", "Show &profiles when a sketch opens"), "mitcad::ViewController",
       QT_TRANSLATE_NOOP("mitcad::PreferenceLinks",
                         "Each sketch opens with it; the box here changes the open sketch only."),
       PreferenceApplies::Start},
      // Project's box is the setting itself (mitcad#4700): a change in
      // either is saved and shows in the other.
      {kProjectFaceLink, "sketch", QT_TRANSLATE_NOOP("View", "Sketch"), "projectFaceOnCreate",
       QT_TRANSLATE_NOOP("mitcad::ViewController", "Project the face's &edges into a sketch on a face"),
       "mitcad::ViewController",
       QT_TRANSLATE_NOOP("mitcad::PreferenceLinks",
                         "The next sketch on a planar face starts with the face's outline; the box here "
                         "sets it too."),
       PreferenceApplies::Start},
      // The rows of icon buttons of every open card (mitcad#7660).
      {kChoiceListsLink, "design", QT_TRANSLATE_NOOP("View", "Design"), "extrudeDropDowns",
       QT_TRANSLATE_NOOP("mitcad::ViewController", "Use drop-down lists for command options"),
       "mitcad::ViewController",
       QT_TRANSLATE_NOOP("mitcad::PreferenceLinks", "Every command panel follows it, the open ones at once."),
       PreferenceApplies::Session},
  };
  return links;
}

// The cards' title row settings buttons (mitcad#5827): the card-level row
// of each field row a command's input names, with words of its own that
// fit a new feature and an edit alike. Its page, control and label are
// the field row's (cardRows), so that the button opens wherever
// Preferences holds the setting: the card's own page (Extrude) or the page
// of the setting's subject (Design, Sketch), since mitcad#5812.
struct CardLink {
  const char* field;
  const char* card;
  const char* when; // translated in PreferenceLinks' context
};
constexpr CardLink kCardLinks[] = {
    {kExtrudeStartLink, kExtrudeSettingsLink,
     QT_TRANSLATE_NOOP("mitcad::PreferenceLinks",
                       "The operation a new extrusion starts with; the open card keeps its own choices.")},
    {kDefaultDistanceLink, kDistanceSettingsLink,
     QT_TRANSLATE_NOOP("mitcad::PreferenceLinks",
                       "The distance a new feature starts with unless it is Off; the open card keeps its own "
                       "values.")},
    {kProjectFaceLink, kProjectSettingsLink,
     QT_TRANSLATE_NOOP("mitcad::PreferenceLinks",
                       "Whether the next sketch on a planar face starts with the face's outline; the card's "
                       "box sets it.")},
    {kChoiceListsLink, kChoiceListsSettingsLink,
     QT_TRANSLATE_NOOP("mitcad::PreferenceLinks",
                       "Lists of names instead of icon buttons; the open card changes at once and keeps its "
                       "values.")},
};

// The field rows (linkTable) and after them the card rows, each a copy of
// its field row with the card's id, words and PreferenceApplies::Card; last
// the Selection card's, which has no field row (mitcad#6009): its own page
// under Work (mitcad#5812), at the button whose menu checks the lines.
const std::vector<PreferenceLink>& cardRows() {
  static const std::vector<PreferenceLink> rows = [] {
    std::vector<PreferenceLink> made = linkTable();
    for (const CardLink& each : kCardLinks) {
      for (const PreferenceLink& field : linkTable()) {
        if (std::strcmp(field.id, each.field) == 0) {
          PreferenceLink card = field;
          card.id = each.card;
          card.when = each.when;
          card.applies = PreferenceApplies::Card;
          made.push_back(card);
          break;
        }
      }
    }
    made.push_back({kSelectionCardSettingsLink, "selection_card", QT_TRANSLATE_NOOP("View", "Selection card"),
                    "selectionCardFields", QT_TRANSLATE_NOOP("mitcad::ViewController", "Lines"),
                    "mitcad::ViewController",
                    QT_TRANSLATE_NOOP("mitcad::PreferenceLinks",
                                      "Which lines the card shows of the selected items, and their totals; a change "
                                      "shows at once."),
                    PreferenceApplies::Card});
    return made;
  }();
  return rows;
}

bool isAutoOperation(const CommandDef& def, const InputDef& input) {
  return def.autoOperation && input.type == InputDef::Type::Choice && input.id == QLatin1String("operation");
}

bool isDefaultDistance(const InputDef& input) {
  return input.defaultDistance && input.type == InputDef::Type::Value && input.valueKind == ValueKind::Length;
}

// The first input of `inputs` (a command's or a list's children), list
// children included, that `wanted` takes.
template <typename Inputs>
const InputDef* findInput(const Inputs& inputs, const std::function<bool(const InputDef&)>& wanted) {
  for (const InputDef& input : inputs) {
    if (wanted(input)) {
      return &input;
    }
    if (const InputDef* child = findInput(input.children, wanted)) {
      return child;
    }
  }
  return nullptr;
}

struct OpenerEntry {
  QPointer<QWidget> host;
  QPointer<QObject> owner;
  PreferenceLinks::Opener opener;
};

std::vector<OpenerEntry>& openers() {
  static std::vector<OpenerEntry> entries;
  return entries;
}

// A label as read: no mnemonic (a translation's "(&D)" after the text
// too), no colon at its end (a translation's full-width one too).
QString plainLabel(const QString& text) {
  static const QRegularExpression mnemonicMark(QStringLiteral("\\s*[(\\x{FF08}]&[^)\\x{FF09}][)\\x{FF09}]"));
  QString shown = text;
  shown.remove(mnemonicMark);
  QString plain = preferencesPlainText(shown).trimmed();
  while (plain.endsWith(QLatin1Char(':')) || plain.endsWith(QChar(u'\uFF1A'))) {
    plain.chop(1);
    plain = plain.trimmed();
  }
  return plain;
}

} // namespace

QString cardLinkOf(const QString& fieldLink) {
  for (const CardLink& each : kCardLinks) {
    if (fieldLink == QLatin1String(each.field)) {
      return QLatin1String(each.card);
    }
  }
  return fieldLink;
}

QString settingsLinkOf(const CommandDef& def, const CommandState* state) {
  if (!def.settingsLink.isEmpty()) {
    return def.settingsLink;
  }
  // Preferences › Extrude, the card's own page (mitcad#2164, mitcad#5812).
  if (findInput(def.inputs, [&def](const InputDef& input) { return isAutoOperation(def, input); }) != nullptr) {
    return QLatin1String(kExtrudeSettingsLink);
  }
  // A link of an input's own (Project's box, mitcad#4700), while the card
  // shows its row: where it does not, the setting has no effect
  // (mitcad#6815).
  if (const InputDef* own = findInput(def.inputs, [state](const InputDef& input) {
        return !input.preferenceLink.isEmpty() && (state == nullptr || !input.visible || input.visible(*state));
      })) {
    return cardLinkOf(own->preferenceLink);
  }
  // Preferences › Design › Default distance (mitcad#3245, mitcad#5812).
  if (findInput(def.inputs, isDefaultDistance) != nullptr) {
    return QLatin1String(kDistanceSettingsLink);
  }
  // Preferences › Design › Use drop-down lists for command options
  // (mitcad#7660), also while the choice's row is not shown: another choice
  // in the card shows it.
  if (findInput(def.inputs, [](const InputDef& input) { return input.iconChoice(); }) != nullptr) {
    return QLatin1String(kChoiceListsSettingsLink);
  }
  return QString();
}

const std::vector<PreferenceLink>& PreferenceLinks::all() { return cardRows(); }

const PreferenceLink* PreferenceLinks::find(const QString& id) {
  for (const PreferenceLink& link : cardRows()) {
    if (id == QLatin1String(link.id)) {
      return &link;
    }
  }
  return nullptr;
}

QString PreferenceLinks::settingName(const PreferenceLink& link) {
  return plainLabel(QCoreApplication::translate(link.labelContext, link.label));
}

QString PreferenceLinks::settingPath(const PreferenceLink& link) {
#ifdef Q_OS_MACOS
  const QString window = tr("Settings"); // the window's name on macOS
#else
  const QString window = tr("Preferences");
#endif
  //: A setting's place: the window, its page and the setting ("Preferences › Design › Default distance").
  return tr("%1 › %2 › %3").arg(window, QCoreApplication::translate("View", link.pageName), settingName(link));
}

QString PreferenceLinks::accessibleName(const PreferenceLink& link) {
  switch (link.applies) {
  case PreferenceApplies::Start:
    return tr("Starting value: %1").arg(settingPath(link));
  case PreferenceApplies::Session:
    return tr("Current and starting value: %1").arg(settingPath(link));
  case PreferenceApplies::Card:
    //: A card's settings button: the settings it opens ("Settings: Preferences › Extrude › Extrude starts with").
    return tr("Settings: %1").arg(settingPath(link));
  }
  return settingPath(link);
}

QString PreferenceLinks::tooltip(const PreferenceLink& link) {
  return QStringLiteral("%1\n%2").arg(accessibleName(link), QCoreApplication::translate("mitcad::PreferenceLinks", link.when));
}

QString PreferenceLinks::accessibleDescription(const PreferenceLink& link) {
  return QStringLiteral("%1 %2").arg(QCoreApplication::translate("mitcad::PreferenceLinks", link.when), tr("Opens the setting."));
}

void PreferenceLinks::setOpener(QWidget* host, QObject* owner, Opener opener) {
  auto& entries = openers();
  // The entries of windows that are gone, and an earlier one of `host`.
  for (auto it = entries.begin(); it != entries.end();) {
    if (it->host.isNull() || it->owner.isNull() || it->host == host) {
      it = entries.erase(it);
    } else {
      ++it;
    }
  }
  entries.push_back(OpenerEntry{host, owner, std::move(opener)});
}

namespace {

// The opener for a button under `from`: its window's (the first host above
// it), else the active window's, else any; nullptr for none.
const OpenerEntry* openerFor(const QWidget* from);

} // namespace

bool PreferenceLinks::open(const QString& id, QWidget* from) {
  const PreferenceLink* link = find(id);
  if (link == nullptr) {
    return false;
  }
  const OpenerEntry* chosen = openerFor(from);
  if (chosen == nullptr) {
    qDebug().noquote() << QStringLiteral("Preference link %1: no window to open Preferences in").arg(id);
    return false;
  }
  qDebug().noquote() << QStringLiteral("Preference link %1 opened: %2 at %3")
                            .arg(id, QLatin1String(link->page), QLatin1String(link->control));
  // Once the click or the key that asked has returned: the Preferences
  // dialog runs its own event loop.
  const Opener opener = chosen->opener;
  const QString page = QLatin1String(link->page);
  const QString control = QLatin1String(link->control);
  QTimer::singleShot(0, chosen->owner.data(), [opener, page, control] { opener(page, control); });
  return true;
}

bool PreferenceLinks::openPage(const QString& page, QWidget* from) {
  const OpenerEntry* chosen = openerFor(from);
  if (chosen == nullptr) {
    qDebug().noquote() << QStringLiteral("Preference page %1: no window to open Preferences in").arg(page);
    return false;
  }
  qDebug().noquote() << QStringLiteral("Preference page %1 opened").arg(page);
  const Opener opener = chosen->opener;
  QTimer::singleShot(0, chosen->owner.data(), [opener, page] { opener(page, QString()); });
  return true;
}

namespace {

const OpenerEntry* openerFor(const QWidget* from) {
  const OpenerEntry* chosen = nullptr;
  const auto live = [](const OpenerEntry& entry) { return !entry.host.isNull() && !entry.owner.isNull() && entry.opener; };
  // The window the button is in: the first host above it (a card or a
  // floated panel has its window as its parent).
  for (const QWidget* at = from; at != nullptr && chosen == nullptr; at = at->parentWidget()) {
    for (const OpenerEntry& entry : openers()) {
      if (live(entry) && entry.host == at) {
        chosen = &entry;
        break;
      }
    }
  }
  const QWidget* active = QApplication::activeWindow();
  for (const OpenerEntry& entry : openers()) {
    if (chosen == nullptr && live(entry) && active != nullptr && entry.host->window() == active) {
      chosen = &entry;
    }
  }
  for (const OpenerEntry& entry : openers()) {
    if (chosen == nullptr && live(entry)) {
      chosen = &entry;
    }
  }
  return chosen;
}

} // namespace

// ---------------------------------------------------------------------------
// A card's settings button (mitcad#5804)

PreferencePageButton::PreferencePageButton(const QString& page, const char* pageName, QWidget* parent)
    : QToolButton(parent), m_page(page), m_pageName(pageName) {
  setAutoRaise(true);
  // Flat, as the title row's other buttons; a click leaves the keyboard
  // where it was, Tab still reaches it.
  setFocusPolicy(Qt::TabFocus);
  setCursor(Qt::PointingHandCursor);
  setIconSize(uiIconSize(16, 16));
  if (chromeStyle() == ChromeStyle::Floating) {
    setFlatCardButton(this);
    const int side = uiTextRoomSize(24, fontMetrics().height(), 8);
    setFixedSize(side, side);
  }
  applyTexts();
  connect(this, &QToolButton::clicked, this, [this] { PreferenceLinks::openPage(m_page, this); });
  keyboardstop::watch(this);
}

void PreferencePageButton::focusInEvent(QFocusEvent* event) {
  QToolButton::focusInEvent(event);
  keyboardstop::focusIn(this, *event);
}

void PreferencePageButton::focusOutEvent(QFocusEvent* event) {
  keyboardstop::focusOut(this);
  QToolButton::focusOutEvent(event);
}

QString PreferencePageButton::pagePath() const {
#ifdef Q_OS_MACOS
  const QString window = PreferenceLinks::tr("Settings");
#else
  const QString window = PreferenceLinks::tr("Preferences");
#endif
  //: A Preferences page's place: the window and the page ("Preferences › Sketch").
  return PreferenceLinks::tr("%1 › %2").arg(window, QCoreApplication::translate("View", m_pageName));
}

void PreferencePageButton::applyTexts() {
  setIcon(themeIcon(QStringLiteral("settings")));
  //: A card's settings button: what it opens ("Opens Preferences › Sketch").
  const QString text = PreferenceLinks::tr("Opens %1").arg(pagePath());
  setToolTip(text);
  setAccessibleName(text);
}

void PreferencePageButton::changeEvent(QEvent* event) {
  QToolButton::changeEvent(event);
  if (event->type() == QEvent::LanguageChange || event->type() == QEvent::PaletteChange) {
    applyTexts();
  }
}

// ---------------------------------------------------------------------------
// The button

PreferenceLinkButton::PreferenceLinkButton(const PreferenceLink& link, QWidget* parent)
    : QToolButton(parent), m_id(QLatin1String(link.id)) {
  // As the title row's other buttons (CommandPanel::addHeaderAction).
  setToolButtonStyle(Qt::ToolButtonIconOnly);
  setAutoRaise(true);
  // Tab reaches it; a click leaves the keyboard where it was.
  setFocusPolicy(Qt::TabFocus);
  applyTexts();
  connect(this, &QToolButton::clicked, this, [this] { PreferenceLinks::open(m_id, this); });
  keyboardstop::watch(this);
}

PreferenceLinkButton* PreferenceLinkButton::create(const QString& id, QWidget* parent) {
  const PreferenceLink* link = PreferenceLinks::find(id);
  return link != nullptr ? new PreferenceLinkButton(*link, parent) : nullptr;
}

void PreferenceLinkButton::applyTexts() {
  const PreferenceLink* link = PreferenceLinks::find(m_id);
  if (link == nullptr) {
    return;
  }
  setIcon(themeIcon(QStringLiteral("settings")));
  setToolTip(PreferenceLinks::tooltip(*link));
  setAccessibleName(PreferenceLinks::accessibleName(*link));
  setAccessibleDescription(PreferenceLinks::accessibleDescription(*link));
}

bool PreferenceLinkButton::event(QEvent* event) {
  // Return and Enter are the button's while it has the keyboard, never a
  // panel's OK or a window's shortcut.
  if (event->type() == QEvent::ShortcutOverride) {
    const auto* key = static_cast<QKeyEvent*>(event);
    const Qt::KeyboardModifiers modifiers = key->modifiers() & ~Qt::KeypadModifier;
    if (modifiers == Qt::NoModifier &&
        (key->key() == Qt::Key_Return || key->key() == Qt::Key_Enter || key->key() == Qt::Key_Space)) {
      event->accept();
      return true;
    }
  }
  return QToolButton::event(event);
}

void PreferenceLinkButton::keyPressEvent(QKeyEvent* event) {
  const Qt::KeyboardModifiers modifiers = event->modifiers() & ~Qt::KeypadModifier;
  if (modifiers == Qt::NoModifier && (event->key() == Qt::Key_Return || event->key() == Qt::Key_Enter)) {
    event->accept();
    if (!event->isAutoRepeat()) {
      click(); // a key held down presses it once
    }
    return;
  }
  QToolButton::keyPressEvent(event);
}

void PreferenceLinkButton::giveKeyboard(Qt::FocusReason reason) {
  // Before its window becomes active, which may be after this returns: the
  // activation then finds it here and leaves it (focusInEvent).
  keyboardstop::give(this);
  QWidget* own = window();
  const QWidget* active = QApplication::activeWindow();
  if (active != nullptr && active != own && QApplication::activePopupWidget() == nullptr &&
      GlassCard::keyboardHost(active) == GlassCard::keyboardHost(own)) {
    own->activateWindow();
    TestInputTime::activated(own);
  }
  setFocus(reason);
}

void PreferenceLinkButton::focusInEvent(QFocusEvent* event) {
  QToolButton::focusInEvent(event);
  // Only from the user: elsewhere Return would open Preferences instead of
  // being the card's OK (mitcad#6317, mitcad#7660, mitcad#7863).
  keyboardstop::focusIn(this, *event);
}

void PreferenceLinkButton::focusOutEvent(QFocusEvent* event) {
  keyboardstop::focusOut(this);
  QToolButton::focusOutEvent(event);
}

void PreferenceLinkButton::initStyleOption(QStyleOptionToolButton* option) const {
  QToolButton::initStyleOption(option);
  // The ring is paintEvent's: a style's own differs or is missing.
  option->state &= ~QStyle::State_HasFocus;
}

void PreferenceLinkButton::paintEvent(QPaintEvent* event) {
  QToolButton::paintEvent(event);
  if (!hasFocus()) {
    return;
  }
  // The value fields' focus ring: 1.5 px in the accent, at the edge. The
  // accent for what the button is on: a flat one's own palette has no
  // background colour to tell light from dark by (surfacePalette).
  constexpr double kRing = 1.5;
  constexpr double kInset = kRing / 2.0;
  QPainter painter(this);
  painter.setRenderHint(QPainter::Antialiasing);
  painter.setPen(QPen(accentColor(surfacePalette(this)), kRing));
  painter.setBrush(Qt::NoBrush);
  painter.drawRoundedRect(QRectF(rect()).adjusted(kInset, kInset, -kInset, -kInset), kControlRadius, kControlRadius);
}

void PreferenceLinkButton::changeEvent(QEvent* event) {
  QToolButton::changeEvent(event);
  // The icon drawn for the palette, the texts in the language shown.
  if (event->type() == QEvent::PaletteChange || event->type() == QEvent::LanguageChange) {
    applyTexts();
  }
}

} // namespace mitcad
