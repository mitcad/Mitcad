// SPDX-License-Identifier: MIT
#pragma once

// The marks of what a copy changes from its library item (mitcad#7111),
// shared by the settings form of the print managers and the CNC Libraries
// window's tools (mitcad#7226): the line on top, "3 changes from My
// library's Fine", with Reset All, the Changed only box, a changed value's
// name in bold and ↺ beside it.

#include <QWidget>

#include "LibraryChanges.hpp"

class QCheckBox;
class QLabel;
class QPushButton;
class QToolButton;

namespace mitcad {

class LibraryChangesBar : public QWidget {
  Q_OBJECT

public:
  explicit LibraryChangesBar(QWidget* parent = nullptr);

  void setChanges(const LibraryChanges& changes);
  QString text() const;
  QPushButton* resetAll() const { return m_resetAll; }

private:
  QLabel* m_text = nullptr;
  QPushButton* m_resetAll = nullptr;
};

// Changed only, its box after its words; hidden until there is a copy.
QCheckBox* makeChangedOnlyBox();
// ↺ after a value.
QToolButton* makeResetValueButton();
// A value's name, bold while it is `changed`; `width` the bold name's while
// the item is `compared` with a library's, so that nothing moves when a
// value changes, between `least` and `most` else.
void markChangedName(QLabel* label, const QString& title, bool changed, bool compared, int least, int most);

} // namespace mitcad
