// SPDX-License-Identifier: MIT
#pragma once

// Votes on and reports of a Community component (mitcad#1962), the row under
// the details of Insert from Library: Vote Up and Vote Down with their
// counts, the account's own vote pressed in (pressing it again takes it
// back), Report… and the number of open reports. Shown for a component of
// the Community library, also once its library is on this computer; hidden
// for every other.
//
// The counts come with the catalogue's answers (learn) and else from the
// component's page, asked when it is shown. Counts read without an account
// do not know its vote, so they are asked again after a sign-in. A vote
// without an account asks to sign in first and is then sent; a report needs
// no account (ComponentReportDialog).
//
// Logs for the UI tests: "Community component votes: <library>/<component>
// 3 up (mine), 1 down, 0 open reports" when what is shown changes ("not
// read" before the counts are), "Community component vote: <library>/
// <component> up" ("down", "taken back") as one is sent, "Community
// component vote refused: <words>", and "Community component vote needs a
// sign-in".

#include <functional>
#include <utility>

#include <QHash>
#include <QList>
#include <QSet>
#include <QString>
#include <QWidget>

#include "CloudLibraryData.hpp"

class QLabel;
class QPushButton;
class QToolButton;

namespace mitcad {

class CloudCommunity;

class ComponentVotes : public QWidget {
  Q_OBJECT

public:
  // `cloud`: the window's community of MitCad Cloud; null hides the row for
  // good.
  explicit ComponentVotes(CloudCommunity* cloud, QWidget* parent = nullptr);

  // The component shown, by its library's and its own id in MitCad Cloud;
  // empty ids hide the row. `name`: for people.
  void setComponent(const QString& library, const QString& component, const QString& name);
  // What a question to MitCad Cloud stands for, taken as it is asked: with
  // the account or without, and the votes counted by then.
  struct Asked {
    bool account = false;
    int counted = 0;
  };
  Asked asking() const;
  // The votes a catalogue answer brought; `asked`: asking() at its question.
  // A component voted on since keeps its newer counts.
  void learn(const QList<cloudlibrary::Component>& components, const Asked& asked);
  // Every count forgotten (Update): the component shown is asked again.
  void forget();
  // The size chosen in the window, a report's to start with.
  void setSizeSource(std::function<QString()> size) { m_size = std::move(size); }
  // The row's controls in their order, for the window's tab order.
  QList<QWidget*> fields() const;

private:
  struct Known {
    cloudlibrary::Votes votes;
    bool account = false; // read with an account: its own vote is known
    int counted = 0;      // the vote these counts answer, 0 none
  };

  QString shownKey() const;
  void ask();
  void take(const QString& key, const cloudlibrary::Votes& votes, const Asked& asked);
  void askUnlessKnown();
  void showVotes();
  void vote(int pressed);
  void report();

  CloudCommunity* m_cloud = nullptr;
  QString m_library;
  QString m_component;
  QString m_name;
  std::function<QString()> m_size;
  QHash<QString, Known> m_known; // by "<library>/<component>"
  QSet<QString> m_asked;         // asked now
  bool m_voting = false;         // a vote is on its way
  int m_counted = 0;             // the votes counted from this window
  QString m_logged;
  QToolButton* m_up = nullptr;
  QToolButton* m_down = nullptr;
  QPushButton* m_report = nullptr;
  QLabel* m_openReports = nullptr;
};

} // namespace mitcad
