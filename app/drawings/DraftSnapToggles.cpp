// SPDX-License-Identifier: MIT
// The 2D drafting snap toggles (owner's decisions of 14.12.2026): see
// DraftSnapToggles.hpp.
#include "DraftSnapToggles.hpp"

#include <QEvent>
#include <QHBoxLayout>
#include <QJsonValue>
#include <QKeyEvent>
#include <QKeySequence>
#include <QSignalBlocker>
#include <QStringList>
#include <QToolButton>

namespace mitcad {
namespace {

// A toggle: its field of drafting_snap_settings, its key, its button's
// object name and its name in English (the log's).
struct ToggleDef {
  const char* key;
  int shortcut;
  const char* object;
  const char* english;
};

const std::array<ToggleDef, static_cast<std::size_t>(DraftSnapToggles::kToggleCount)>& toggleDefs() {
  static const std::array<ToggleDef, static_cast<std::size_t>(DraftSnapToggles::kToggleCount)> defs{{
      {"object_snaps", Qt::Key_F3, "draft_snaps_toggle", "Snaps"},
      {"ortho", Qt::Key_F8, "draft_ortho_toggle", "Ortho"},
      {"polar", Qt::Key_F10, "draft_polar_toggle", "Polar"},
      {"tracking", Qt::Key_F11, "draft_tracking_toggle", "Tracking"},
  }};
  return defs;
}

bool validToggle(int toggle) { return toggle >= 0 && toggle < DraftSnapToggles::kToggleCount; }

const ToggleDef& toggleDef(int toggle) { return toggleDefs().at(static_cast<std::size_t>(toggle)); }

} // namespace

DraftSnapToggles::DraftSnapToggles(QWidget* parent) : QWidget(parent) {
  setObjectName(QStringLiteral("draft_snap_toggles"));
  auto* row = new QHBoxLayout(this);
  row->setContentsMargins(0, 0, 0, 0);
  row->setSpacing(2);
  // The buttons' texts and tooltips, translated (the log keeps English).
  const std::array<QString, static_cast<std::size_t>(kToggleCount)> texts{
      {tr("Snaps"), tr("Ortho"), tr("Polar"), tr("Tracking")}};
  const std::array<QString, static_cast<std::size_t>(kToggleCount)> tips{
      {tr("Turns the running object snaps on or off (%1)"), tr("Turns ortho on or off (%1)"),
       tr("Turns polar tracking on or off (%1)"), tr("Turns object snap tracking on or off (%1)")}};
  for (int t = 0; t < kToggleCount; ++t) {
    const auto at = static_cast<std::size_t>(t);
    auto* b = new QToolButton(this);
    b->setObjectName(QString::fromLatin1(toggleDef(t).object));
    b->setText(texts.at(at));
    // The key as the system writes it.
    b->setToolTip(tips.at(at).arg(QKeySequence(toggleDef(t).shortcut).toString(QKeySequence::NativeText)));
    b->setCheckable(true);
    b->setAutoRaise(true);
    // The keys stay in the drafting space the user works in.
    b->setFocusPolicy(Qt::NoFocus);
    b->setToolButtonStyle(Qt::ToolButtonTextOnly);
    // The click has checked or unchecked it already: the state it shows is
    // the one asked for; the drawing's answer (setSettings) settles it.
    connect(b, &QToolButton::clicked, this,
            [this, t](bool checked) { emit turnAsked(settingKey(t), checked, QStringLiteral("button")); });
    row->addWidget(b);
    buttons_.at(at) = b;
  }
  row->addStretch(1);
}

void DraftSnapToggles::setSettings(const QJsonObject& snaps) {
  for (int t = 0; t < kToggleCount; ++t) {
    const QJsonValue value = snaps.value(settingKey(t));
    if (value.isBool()) {
      QToolButton* b = button(t);
      const QSignalBlocker quiet(b);
      b->setChecked(value.toBool());
    }
  }
}

bool DraftSnapToggles::isOn(int toggle) const {
  return validToggle(toggle) && button(toggle)->isChecked();
}

QToolButton* DraftSnapToggles::button(int toggle) const {
  return validToggle(toggle) ? buttons_.at(static_cast<std::size_t>(toggle)) : nullptr;
}

void DraftSnapToggles::turn(int toggle, const QString& by) {
  if (validToggle(toggle)) {
    emit turnAsked(settingKey(toggle), !isOn(toggle), by);
  }
}

void DraftSnapToggles::takeKeysOf(QWidget* widget) {
  if (widget != nullptr) {
    widget->installEventFilter(this);
  }
}

QString DraftSnapToggles::stateText() const {
  QStringList parts;
  for (int t = 0; t < kToggleCount; ++t) {
    parts << QStringLiteral("%1 %2").arg(englishName(t), isOn(t) ? QStringLiteral("on") : QStringLiteral("off"));
  }
  return parts.join(QStringLiteral(", "));
}

int DraftSnapToggles::toggleOfKey(int key, Qt::KeyboardModifiers modifiers) {
  modifiers.setFlag(Qt::KeypadModifier, false);
  if (modifiers != Qt::NoModifier) {
    return -1;
  }
  for (int t = 0; t < kToggleCount; ++t) {
    if (toggleDef(t).shortcut == key) {
      return t;
    }
  }
  return -1;
}

QString DraftSnapToggles::settingKey(int toggle) {
  return validToggle(toggle) ? QString::fromLatin1(toggleDef(toggle).key) : QString();
}

QString DraftSnapToggles::keyName(int toggle) {
  return validToggle(toggle) ? QStringLiteral("F%1").arg(toggleDef(toggle).shortcut - Qt::Key_F1 + 1) : QString();
}

QString DraftSnapToggles::englishName(int toggle) {
  return validToggle(toggle) ? QString::fromLatin1(toggleDef(toggle).english) : QString();
}

bool DraftSnapToggles::eventFilter(QObject* watched, QEvent* event) {
  const QEvent::Type type = event->type();
  if ((type == QEvent::ShortcutOverride || type == QEvent::KeyPress) && isEnabled()) {
    const auto* key = static_cast<QKeyEvent*>(event);
    const int toggle = toggleOfKey(key->key(), key->modifiers());
    if (toggle >= 0) {
      // Taken: no shortcut of the window's runs with it, and the widget
      // with the keys does not see it.
      event->accept();
      if (type == QEvent::KeyPress && !key->isAutoRepeat()) {
        turn(toggle, keyName(toggle));
      }
      return true;
    }
  }
  return QWidget::eventFilter(watched, event);
}

} // namespace mitcad
