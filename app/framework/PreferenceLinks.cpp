// SPDX-License-Identifier: MIT
#include "PreferenceLinks.hpp"

#include <utility>

#include <QApplication>
#include <QDebug>
#include <QEvent>
#include <QKeyEvent>
#include <QPointer>
#include <QRegularExpression>
#include <QTimer>

#include "ChromeStyle.hpp"
#include "Command.hpp"
#include "GlassCard.hpp"
#include "Icons.hpp"
#include "PreferencesSearch.hpp"
#include "UiSizes.hpp"

namespace mitcad {
namespace {

// The settings a field's value or starting value comes from (mitcad#3246):
// the page by its id and the control by its object name, as
// ViewController::showPreferences builds them; the labels as Preferences
// shows them (the same source texts and contexts, so translated alike).
// Preferences › General › Default distance is read by the fields marked
// InputDef::withDefaultDistance, Extrude starts with by the Operation of a
// command with CommandDef::autoOperation (preferenceLinkOf).
const std::vector<PreferenceLink>& linkTable() {
  static const std::vector<PreferenceLink> links{
      {kExtrudeStartLink, "general", QT_TRANSLATE_NOOP("View", "General"), "preferencesExtrudeStart",
       QT_TRANSLATE_NOOP("mitcad::ViewController", "E&xtrude starts with:"), "mitcad::ViewController",
       QT_TRANSLATE_NOOP("mitcad::PreferenceLinks", "A new extrusion starts with it; an edit keeps its own."),
       PreferenceApplies::Start},
      {kDefaultDistanceLink, "general", QT_TRANSLATE_NOOP("View", "General"), "preferencesDefaultDistance",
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
                         "The next sketch on a planar face starts with the face's outline; the box here changes "
                         "the setting itself."),
       PreferenceApplies::Start},
  };
  return links;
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

QString preferenceLinkOf(const CommandDef& def, const InputDef& input, bool editing) {
  if (editing) {
    return QString(); // an edit keeps its own values
  }
  if (!input.preferenceLink.isEmpty()) {
    return input.preferenceLink;
  }
  // Preferences › General › Default distance (mitcad#3245).
  if (input.defaultDistance && input.type == InputDef::Type::Value && input.valueKind == ValueKind::Length) {
    return QLatin1String(kDefaultDistanceLink);
  }
  // Preferences › General › Extrude starts with (mitcad#2164).
  if (def.autoOperation && input.type == InputDef::Type::Choice && input.id == QLatin1String("operation")) {
    return QLatin1String(kExtrudeStartLink);
  }
  return QString();
}

const std::vector<PreferenceLink>& PreferenceLinks::all() { return linkTable(); }

const PreferenceLink* PreferenceLinks::find(const QString& id) {
  for (const PreferenceLink& link : linkTable()) {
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
  //: A setting's place: the window, its page and the setting ("Preferences › General › Extrude starts with").
  return tr("%1 › %2 › %3").arg(window, QCoreApplication::translate("View", link.pageName), settingName(link));
}

QString PreferenceLinks::accessibleName(const PreferenceLink& link) {
  return link.applies == PreferenceApplies::Start ? tr("Starting value: %1").arg(settingPath(link))
                                                  : tr("Current and starting value: %1").arg(settingPath(link));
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

bool PreferenceLinks::open(const QString& id, QWidget* from) {
  const PreferenceLink* link = find(id);
  if (link == nullptr) {
    return false;
  }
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

// ---------------------------------------------------------------------------
// The button

PreferenceLinkButton::PreferenceLinkButton(const PreferenceLink& link, QWidget* parent)
    : QToolButton(parent), m_id(QLatin1String(link.id)) {
  setAutoRaise(true);
  // Tab reaches it; a click leaves the keyboard where it was.
  setFocusPolicy(Qt::TabFocus);
  setCursor(Qt::PointingHandCursor);
  setIconSize(uiIconSize(16, 16));
  if (chromeStyle() == ChromeStyle::Floating) {
    setFlatCardButton(this);
    const int side = uiTextRoomSize(24, fontMetrics().height(), 8);
    setFixedSize(side, side);
  }
  applyTexts();
  connect(this, &QToolButton::clicked, this, [this] { PreferenceLinks::open(m_id, this); });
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
    click();
    return;
  }
  QToolButton::keyPressEvent(event);
}

void PreferenceLinkButton::changeEvent(QEvent* event) {
  QToolButton::changeEvent(event);
  // The icon drawn for the palette, the texts in the language shown.
  if (event->type() == QEvent::PaletteChange || event->type() == QEvent::LanguageChange) {
    applyTexts();
  }
}

} // namespace mitcad
