// SPDX-License-Identifier: MIT
// Set All to Transparent (mitcad#3286, GitHub mitcad/Mitcad#901;
// app/COMMANDS.md "Set All to Transparent"): a Browser row's group drawn
// see-through for a while, each group with a checkbox of its own. The
// design's Transparent settings, appearances and visibility are never
// changed and nothing goes into Undo: the 3D view draws a shown body
// see-through while its own Transparent or a group that is on covers it
// (MainWindow::displayBodies), and draws it as before once no group covers
// it any more.
//
// Plain Qt Core, read by the unit test group_see_through.
#pragma once

#include <QString>
#include <QVector>

namespace mitcad {

// A group of a Browser row: the whole design (the root's row), what one
// occurrence places (a placed component's row: its own bodies and those of
// the components nested in it, in that placement alone), or the other
// bodies directly under the same placed parent as a body (a body's row:
// the body itself stays as it is, and so do the same bodies in another
// placement and those of the components nested beside them).
struct SeeThroughGroup {
  enum class Scope { Design, Occurrence, Siblings };
  Scope scope = Scope::Design;
  // Occurrence: its path by ids ("O1/O4"); Siblings: the parent's path
  // (empty: the root).
  QString occurrence;
  // Siblings: the body whose row it is.
  QString body;

  static SeeThroughGroup design() { return SeeThroughGroup{}; }
  static SeeThroughGroup inOccurrence(const QString& path) { return {Scope::Occurrence, path, QString()}; }
  static SeeThroughGroup siblingsOf(const QString& body, const QString& parent) {
    return {Scope::Siblings, parent, body};
  }

  // Whether the group holds a body where an occurrence places it (its
  // path by ids; empty for a body of the root).
  bool covers(const QString& placedBody, const QString& placedIn) const;
  // For the log: "design", "O1/O4", "siblings of F1.b0 in O1".
  QString text() const;

  bool operator==(const SeeThroughGroup& other) const {
    return scope == other.scope && occurrence == other.occurrence && body == other.body;
  }
  bool operator!=(const SeeThroughGroup& other) const { return !(*this == other); }
};

// The groups that are on. A body two groups cover stays see-through until
// both are off.
class GroupSeeThrough {
public:
  bool isEmpty() const { return m_groups.isEmpty(); }
  int count() const { return static_cast<int>(m_groups.size()); }
  // The group's checkbox is checked.
  bool isOn(const SeeThroughGroup& group) const { return m_groups.contains(group); }
  // Turns the group on or off; false when it was so already.
  bool set(const SeeThroughGroup& group, bool on);
  // A group that is on covers this body where this occurrence places it.
  bool covers(const QString& body, const QString& occurrence) const;
  // Every group off (a closed document).
  void clear() { m_groups.clear(); }

private:
  QVector<SeeThroughGroup> m_groups;
};

} // namespace mitcad
