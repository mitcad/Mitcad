// SPDX-License-Identifier: MIT
// The 2D drafting snap toggles (owner's decisions of 14.12.2026;
// docs/ui-conventions.md "Drafting snaps and tracking"): a row of four
// checkable buttons, Snaps, Ortho, Polar and Tracking, the drawing's status
// buttons under the drafting command line, and their keys F3, F8, F10 and
// F11 while a drafting space has the keys (the sheet, the Model tab's
// drawing area, the command line: takeKeysOf). Shared Qt on every platform.
// It knows no drawing: setSettings shows the drawing's settings (the
// drawing query's `drafting_snaps`, the `snaps` of drafting_snap_settings'
// answer), and turnAsked asks for a toggle's other state, which the
// workspace sets with the model's drafting_snap_settings.
#pragma once

#include <QJsonObject>
#include <QString>
#include <QWidget>

#include <array>
#include <cstddef>

class QToolButton;

namespace mitcad {

class DraftSnapToggles : public QWidget {
  Q_OBJECT
public:
  // The toggles, in the row's order.
  enum Toggle { Snaps = 0, Ortho = 1, Polar = 2, Tracking = 3 };
  static constexpr int kToggleCount = 4;

  explicit DraftSnapToggles(QWidget* parent = nullptr);

  // The drawing's settings: each button checked as its field is; a field
  // left out leaves its button as it is.
  void setSettings(const QJsonObject& snaps);
  bool isOn(int toggle) const;
  QToolButton* button(int toggle) const;
  // Asks for a toggle's other state, as its key does (`by`: the key's name,
  // for the log).
  void turn(int toggle, const QString& by);
  // Takes the toggles' keys while `widget` has the keys: their shortcut
  // offer is taken (an application-wide key of the same name, F11's Full
  // Screen, gives way meanwhile), their press turns the toggle.
  void takeKeysOf(QWidget* widget);
  // The toggles' state in English, for the log: "Snaps on, Ortho off, …".
  QString stateText() const;

  // The toggle a key stands for (F3, F8, F10, F11 without a modifier); -1
  // for another key.
  static int toggleOfKey(int key, Qt::KeyboardModifiers modifiers);
  // The field of drafting_snap_settings a toggle sets (object_snaps,
  // ortho, polar, tracking); empty for no toggle.
  static QString settingKey(int toggle);
  // Its key's name (F3) and its name in English (Snaps).
  static QString keyName(int toggle);
  static QString englishName(int toggle);

signals:
  // A toggle's other state asked for: its settings field and the value.
  void turnAsked(const QString& key, bool on, const QString& by);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  std::array<QToolButton*, static_cast<std::size_t>(kToggleCount)> buttons_{};
};

} // namespace mitcad
