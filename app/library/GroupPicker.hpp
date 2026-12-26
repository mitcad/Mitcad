// SPDX-License-Identifier: MIT
#pragma once

// The tree placement picker (mitcad#2776, app/COMMANDS.md "Library
// Manager"): where a library component goes in the one tree of groups.
// The tree merges the groups of the installed libraries and of the
// library being edited with the curated Community tree of MitCad Cloud
// (when MitCad Cloud is on), groups known by their names in any case
// (docs/libraries.md "Groups"); a search filters it. New Group… proposes
// a group under the chosen one: while its name is typed, similar existing
// groups (by name and synonyms, the Community tree's search) are offered
// first. A place the Community tree does not have, now or as a moved
// group's earlier path (cloudlibrary::isCommunityPlace), is a proposal:
// marked so until the curators approve it.
//
// Logs for the UI tests: "Group picker: <n> groups (<m> from the
// Community)", "Group picker: similar to \"<text>\": <paths>" and "Group
// picker: chose <path>" (" (proposed)" for a proposal).

#include <functional>

#include <QDialog>
#include <QList>
#include <QString>
#include <QStringList>

#include "../cloud/CloudLibraryData.hpp"

class QLabel;
class QLineEdit;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

// The Community tree's groups (`q` empty: all; else those whose name or
// synonyms hold it), or the failure in words; null: no Community tree
// (MitCad Cloud is off).
using CommunityGroupsQuery =
    std::function<void(const QString& q, std::function<void(const QList<cloudlibrary::Group>& groups,
                                                             const QString& error)>
                                             done)>;

class CloudCommunity;

// The Community tree asked through the window's MitCad Cloud (logged
// "Community groups: <n>" or "Community groups \"<q>\": <n>"); null while
// MitCad Cloud is off or none is given.
CommunityGroupsQuery communityGroupsQuery(CloudCommunity* cloud);

// The groups of the installed libraries as paths of names ("Wood/Boards"),
// from the libraries' search, each once.
QStringList installedGroupPaths();

class GroupPicker : public QDialog {
  Q_OBJECT

public:
  // `local`: the paths of the library's own and the installed libraries'
  // groups; `current`: the place to select first ("" none).
  GroupPicker(const QStringList& local, CommunityGroupsQuery community, const QString& current,
              QWidget* parent = nullptr);
  // The chosen place ("Fasteners/Screws"), "" none.
  QString chosen() const { return m_chosen; }
  // The chosen place leads to no group of the Community tree (a proposal),
  // while the tree is known.
  bool proposed() const;

private:
  struct Node {
    QString path;
    bool local = false;
    bool community = false;
    bool proposal = false;
  };
  // A group made here that the Community tree, once known, does not lead to.
  bool isProposal(const Node& node) const;
  void addPath(const QString& path, bool local, bool community, bool proposal);
  void rebuild();
  void filter();
  void newGroup();
  void choose();
  QString selectedPath() const;

  CommunityGroupsQuery m_community;
  QList<Node> m_nodes;
  QList<cloudlibrary::Group> m_groups;
  bool m_communityKnown = false;
  QLineEdit* m_search = nullptr;
  QTreeWidget* m_tree = nullptr;
  QLabel* m_note = nullptr;
  QPushButton* m_choose = nullptr;
  QString m_current;
  QString m_chosen;
};

} // namespace mitcad
