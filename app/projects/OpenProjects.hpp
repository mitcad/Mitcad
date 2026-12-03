// SPDX-License-Identifier: MIT
#pragma once

// The projects open in this MitCad (mitcad#2469): the Projects panel lists
// only these, not every project MitCad remembers (ProjectsSettings, which
// the Start page, Open Project's picker and the background sync keep
// using). A project is open while a design of it is open in any window or
// tab: a window's design in the project, or its untitled design while the
// project (an empty one) is the window's; a loose design adds none, and a
// window closed to the Start page none. The windows tell what they have
// (MainWindow::updateOpenProjects) and every window's panel follows
// `changed`.
//
// The order is the order they were opened: a project that stays open keeps
// its place, one opened later comes after the others, and one whose last
// design closed leaves (and comes last when it is opened again).

#include <QObject>
#include <QString>
#include <QStringList>

namespace mitcad {

// The open projects' new order: those of `previous` (in their order) that
// are still in `open`, then those of `open` not in `previous`, in `open`'s
// order; each folder once, "" never. Folders are compared cleaned
// ('/'-separated) and, on Windows, ignoring case; `previous`'s spelling of a
// folder is kept.
QStringList openProjectOrder(const QStringList& previous, const QStringList& open);

class OpenProjects : public QObject {
  Q_OBJECT

public:
  // The one list of this MitCad.
  static OpenProjects& instance();

  // The open projects' folders, in the order they were opened.
  QStringList roots() const { return m_roots; }
  // The windows' current projects now, each window's in the windows' order
  // ("" a window without one): the list follows (openProjectOrder). When
  // it changed, `changed` and the log line "Open projects: <folder> |
  // <folder>" ("Open projects: none" for none).
  void setOpen(const QStringList& open);

signals:
  void changed();

private:
  QStringList m_roots;
};

} // namespace mitcad
