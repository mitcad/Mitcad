// SPDX-License-Identifier: MIT
#pragma once

// What the part grid says over its tiles when it lists none (mitcad#7929;
// app/command-notes/library-search.md): why, and with a button what helps.
// emptyList chooses the text from what the grid and its window know;
// EmptyListNote shows it. The unit test part_picker_data reads the texts.

#include <QString>
#include <QWidget>

class QLabel;
class QPushButton;

namespace mitcad {

struct EmptyFacts {
  QString search;    // the words searched for, "" none
  QString group;     // the group shown, as its row names it
  bool all = true;   // it is All components
  bool favorites = false;
  int hiddenHere = 0;      // found in the group shown, hidden by the filters
  int elsewhere = 0;       // shown in All components
  int hiddenElsewhere = 0; // found in All components, hidden by the filters
  // The caller's own sentence when it has no component to list (mitcad#8172:
  // nothing fits where the profiles meet), "" none.
  QString nothing;
  // Why the libraries could not be read, "" none: then it is not known whether
  // anything fits.
  QString problem;
  // Insert from Library's window:
  bool noLibrary = false;        // no enabled library is on this computer
  bool lookingForNumber = false; // the text is looked for as a part number
  bool toComeHere = false;       // MitCad Cloud has components for the group shown
  bool communityOnly = false;    // only MitCad Cloud's components are listed
  bool reading = false;          // MitCad Cloud is being asked
  bool notReached = false;       // MitCad Cloud did not answer
};

enum class EmptyAction { None, ShowAll, AllComponents, Update, TryAgain };

struct EmptyText {
  QString text;
  EmptyAction action = EmptyAction::None;
  QString button; // the action's words, "" none
  QString log;    // for the UI tests, "Library browser empty: <log>"
};

EmptyText emptyList(const EmptyFacts& facts);

// The text in the middle of `over`, below what `leaveTop` keeps free, with the
// button under it; it takes no press but the button's.
class EmptyListNote : public QWidget {
  Q_OBJECT

public:
  explicit EmptyListNote(QWidget* over);
  void showText(const EmptyText& text);
  // The height at the top that it leaves free: a tile that is no component.
  void leaveTop(int height);
  void clear();

signals:
  void pressed(mitcad::EmptyAction action);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;

private:
  void place();

  int m_top = 0;
  QLabel* m_text = nullptr;
  QPushButton* m_button = nullptr;
  EmptyAction m_action = EmptyAction::None;
};

} // namespace mitcad
