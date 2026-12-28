// SPDX-License-Identifier: MIT
#pragma once

// The details of the component selected in Insert from Library, read outside
// the window's thread (mitcad#7269; app/command-notes/library-reading.md):
// the tiles and the selection are painted while the component's design is
// read. The newest selection wins:
//
// - one reading at a time; a selection made meanwhile takes its turn when
//   that ends, and those between the two are never read;
// - an answer goes only to the selection that asked for it, never to a
//   later one; what was read is kept, so coming back shows it at once;
// - what a double-click asked for before the details came (whenShown) runs
//   when they are shown, and another selection drops it;
// - with this object gone (the window closed) an answer on its way is let go.
//
// The questions are library commands (Libraries.hpp, componentQuestion);
// `read` runs on a thread of the pool and touches no widget. Everything else
// is on the UI thread. Insert from Library's searches that have to read
// designs go through one of their own.

#include <functional>
#include <optional>

#include <QCache>
#include <QJsonObject>
#include <QList>
#include <QObject>
#include <QString>
#include <QTimer>

namespace mitcad {

class SelectedDetails : public QObject {
public:
  using Read = std::function<QJsonObject(const QJsonObject& question)>;
  using Take = std::function<void(const QJsonObject& answer)>;

  explicit SelectedDetails(Read read, QObject* parent = nullptr);

  // Another component (or none) is selected: what the one before asked and
  // what waited for it (whenShown) is dropped.
  void select();
  // What was asked last is not wanted any more, but the selection stays
  // (another of its versions is shown).
  void drop();
  // The answer of `question` to `take`: at once when it is kept, else when it
  // has been read, unless another question or selection came first. The
  // reading starts `pause` ms after the last question.
  void ask(const QJsonObject& question, Take take, int pause = 0);
  // Whether an answer is on its way to the selection.
  bool waiting() const { return m_wanted.has_value(); }
  // `act` once the selection's details are shown: now unless waiting(). Asked
  // for again before they came (Enter pressed twice) it runs once.
  void whenShown(std::function<void()> act);
  // `act` once nothing is waited for, whatever is selected then.
  void whenSettled(std::function<void()> act);
  // Runs what waited, unless an answer is on its way: called by the owner
  // when a selection needed no reading.
  void settle();
  // The libraries changed: what was read is read again, also what is being
  // read now.
  void forget();

private:
  struct Wanted {
    QJsonObject question;
    Take take;
  };
  void begin();
  void answered(const QJsonObject& question, const QJsonObject& answer, int generation);

  Read m_read;
  std::optional<Wanted> m_wanted;
  std::optional<QJsonObject> m_reading; // the question of the reading under way
  QTimer m_start;
  QCache<QString, QJsonObject> m_kept; // by the question
  int m_generation = 0;                // counts forget()
  std::function<void()> m_whenShown;
  QList<std::function<void()>> m_settled;
};

} // namespace mitcad
