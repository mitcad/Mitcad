// SPDX-License-Identifier: MIT
#pragma once

#include <QLabel>
#include <QString>

namespace mitcad {

// The threads that stay cosmetic (KeptThreads.hpp, mitcad#7715), a warning
// under the Modeled threads check box of Edit Options and of the library
// window that Replace Component and Mount Component open. Hidden while there
// is nothing to say.
class KeptThreadsNote : public QLabel {
public:
  explicit KeptThreadsNote(QWidget* parent = nullptr);
  // Shows `words` with the warning's icon and word; empty hides it. True
  // when it says something else than before.
  bool say(const QString& words);

private:
  QString m_words;
};

} // namespace mitcad
