// SPDX-License-Identifier: MIT
#pragma once

// A search run once the typing pauses (mitcad#3997): Browse Components' and
// the component picker's search field ran a whole search (library_search,
// the grid and its groups made again) on every key, which stalled the
// typing with many libraries. `typed` (the field's textChanged) starts the
// pause again; when it ends, `run` gets the text typed last, once. `now`
// (Return) runs at once, and a pause that waits is dropped. Plain Qt Core,
// read by the unit test typing_pause.

#include <functional>

#include <QObject>
#include <QString>
#include <QTimer>

namespace mitcad {

class TypingPause : public QObject {
public:
  // The pause a search waits for after the last key, in milliseconds.
  static constexpr int kPause = 250;

  TypingPause(std::function<void(const QString& text)> run, QObject* parent = nullptr, int pause = kPause);

  // A key typed: the search waits for the next pause.
  void typed(const QString& text);
  // Return: the search at once with `text` (the waiting one dropped).
  void now(const QString& text);
  // The waiting search at once, if one waits (before something reads its
  // result, as an Insert from the field).
  void flush();
  // A search waits for the pause.
  bool waiting() const { return m_timer.isActive(); }

private:
  std::function<void(const QString&)> m_run;
  QTimer m_timer;
  QString m_text;
};

} // namespace mitcad
