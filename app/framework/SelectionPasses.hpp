// SPDX-License-Identifier: MIT
#pragma once

// A pass over the selection that shows it: the view's highlights and the
// selection card, item by item (MainWindow::updateIdleHighlights,
// updateIdleCard; mitcad#7748, GitHub mitcad/Mitcad#2069).
//
// A pass reads the model for its items, and a read may wait: the selection
// card's reads for the item picked before hold the document, they are asked
// to stop, and the window's events run until they have
// (DocumentSession::yieldBackgroundJob). A pick already queued was delivered
// there and gave the window another selection, whose assignment freed the
// items the pass was reading: a crash. Such a pick waits for the model since
// mitcad#6716; a pass keeps to these rules whatever comes:
// - it reads items of its own (Pass::items shares the window's list until
//   that is assigned, so begin() copies no item);
// - one that another pass overtook, begun later and finished already, shows
//   nothing: what it read is older than what is shown (finish()).
//
// Plain Qt Core, UI thread only.

#include <QtGlobal>

#include "Selection.hpp"

namespace mitcad {

class SelectionPasses {
public:
  struct Pass {
    Selection items;
    quint64 finishedBefore = 0; // the passes finished as this one began
  };

  Pass begin(const Selection& selection) const { return Pass{selection, m_finished}; }

  // True: the pass shows what it made. False: another one did meanwhile.
  bool finish(const Pass& pass) {
    if (pass.finishedBefore != m_finished) {
      return false;
    }
    ++m_finished;
    return true;
  }

private:
  quint64 m_finished = 0;
};

} // namespace mitcad
