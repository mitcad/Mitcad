// SPDX-License-Identifier: MIT
#pragma once

// Whether the Build tab has the group Piping (mitcad#7161): while a piping
// library for Pro or Enterprise subscribers is on this computer, or MitCad
// Cloud lets the account download one. Else the program shows nothing of it
// and says nothing of subscriptions. A run with --experimental always has it
// (framework/Unfinished.hpp, mitcad#7998).
//
// One for the application (instance()). What is on this computer is read by
// `library_piping` on a thread of its own, at the start and whenever a
// library was fetched, removed or put back; what the account may download by
// `piping_libraries`, as the account signs in, after a library's fetch and at
// the start of a signed-in window. Both answers are kept in the settings, the
// second for that service and account alone (CloudCommunity::subscriberCaller),
// so that the group is there at once at the next start, and offline.
//
// `piping_libraries` also keeps what those libraries have in the library
// cache, which the model lists as offered; while MitCad Cloud is off, and for
// an account that was not answered yet, `library_piping` is told to drop it.
//
// Logs "Piping libraries here: <id, id> (<n> design(s) read)", "Piping
// libraries offered: <n>" and "Piping: shown" ("hidden").

#include <QObject>
#include <QString>
#include <QStringList>

class QJsonObject;

namespace mitcad {

class CloudCommunity;

class PipingLibraries : public QObject {
  Q_OBJECT

public:
  // The commands it shows and hides: Piping, and Piping Component, Insert
  // from Library with the components for pipes.
  static QString commandId() { return QStringLiteral("build.piping"); }
  static QString componentCommandId() { return QStringLiteral("build.piping_component"); }
  static QStringList commandIds() { return {commandId(), componentCommandId()}; }

  static PipingLibraries& instance();

  // Whether Piping is offered now.
  bool shown() const { return m_shown; }
  // The window's MitCad Cloud: asked now when it has an account, and after
  // each library got through it.
  void follow(CloudCommunity* cloud);
  // Its account or its switch changed.
  void cloudChanged(CloudCommunity* cloud);
  // Reads what is on this computer again.
  void read();

signals:
  void shownChanged(bool shown);

private:
  explicit PipingLibraries(QObject* parent);
  // Whether MitCad Cloud offered this caller such a library last.
  bool offeredTo(const CloudCommunity& cloud) const;
  void ask(CloudCommunity* cloud);
  void readDone(const QJsonObject& answer);
  void update();

  bool m_here = false;
  bool m_offered = false;
  bool m_shown = false;
  bool m_reading = false;
  bool m_readAgain = false;
  bool m_asking = false;
};

} // namespace mitcad
