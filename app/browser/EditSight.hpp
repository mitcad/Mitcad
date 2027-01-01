// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QObject>

class QWidget;

namespace mitcad {

class DocumentHost;

// Brings a design's tab for an edit in its Parameters window, or does nothing.
using ShowDesign = std::function<void()>;

// Whether an edit in a window kept visible beside another design (mitcad#8100)
// brings its own design's tab. That is decided as the user makes the edit,
// for its command may run later, after a computation, when another tab has
// been chosen: that one then stays. A window not kept goes with its tab and
// never brings it.
class EditSight : public QObject {
public:
  EditSight(DocumentHost& host, QWidget* window);

  // For the edit made now, to be called just before its command.
  ShowDesign onEdit() const;

private:
  DocumentHost& m_host;
  QWidget* m_window;
  // As the keyboard last came to a field of the window, while it is there: a
  // field left by a click on a design's tab may commit only after that tab is
  // shown.
  ShowDesign m_focused;
};

} // namespace mitcad
