// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QCoreApplication>
#include <QDialog>
#include <QJsonObject>
#include <QPointer>
#include <QString>

#include "../framework/Selection.hpp"

class QComboBox;
class QLabel;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;
class QWidget;

namespace mitcad {

// What Dependencies… needs of the design and of the window around it
// (mitcad#5752). `query` runs the model's `dependencies` query and throws
// when the model cannot answer (ModelBusy while it computes); the others
// act on one of the answer's nodes, by its key and its description (the
// answer's `nodes` entry), and may be empty.
struct DependencySource {
  std::function<QJsonObject(const QJsonObject& query)> query;
  // The chosen row's object highlighted for as long as it is chosen; an
  // empty key ends the highlight.
  std::function<void(const QString& key, const QJsonObject& node)> highlight;
  // Its row in the Browser, its cell in the Timeline: false when there is
  // none.
  std::function<bool(const QString& key, const QJsonObject& node)> findInBrowser;
  std::function<bool(const QString& key, const QJsonObject& node)> findInTimeline;
  // Opens its editor; run once the window has closed.
  std::function<void(const QString& key, const QJsonObject& node)> edit;
};

// What a selection item's dependencies are asked of (the query's `of`): a
// body, a face, an edge or a vertex the feature that made it (a body by
// its uid), a sketch and what is picked in it the sketch, construction
// geometry its feature or the origin plane, a component's occurrence that
// placement (the root's row: the root component), a timeline feature the
// feature. Empty for an item that has none (an origin axis or point).
QJsonObject dependencyTarget(const SelectionItem& item, const QString& component = QString());

// An answer's node in words, as a row shows it: "Extrude1", "Sketch2 in
// Bracket", "Pocket1 (suppressed)", "spacing = 10 mm", "Bracket:1", "XY
// Plane", "Linked file part.mitcad", "Assembly around the design
// (holder.mitcad)", "A feature the design no longer has".
QString dependencyNodeText(const QJsonObject& node);
// Why a branch's child depends on its parent, in words: "Profile", "Sketch
// plane at Bracket:1", "Parameter spacing", "Positions it".
QString dependencyReasonText(const QJsonObject& branch);
// What is wrong with a branch or its node, in words; empty when nothing:
// "Source is gone", "No longer matches its source", "Missing", "Fails:
// <the model's message>", "External", "Circular: leads back to an object
// above", "Also listed above"; several joined by "; ".
QString dependencyStateText(const QJsonObject& branch, const QJsonObject& node);
// What a change may do to an impact item, in words: "Loses an input",
// "May change", "Fails now", "Fails with the change: <message>", "Built
// in the preview", "Not evaluated in the preview".
QString dependencyEffectText(const QJsonObject& item);

// Dependencies… (mitcad#5752, GitHub mitcad/Mitcad#1809): a read-only
// window that shows what the selected object is made from above it (Made
// From) and what is made from it below it (Used By), as the model's
// `dependencies` query gives them: each row with why it depends and what
// is wrong (a lost projection, a missing source, a failure, an external
// file, a circular path), its own branches expandable. Choosing a row
// highlights its object in the view and the Timeline for as long as it is
// chosen; Find in Browser, Find in Timeline and Edit go to the object
// itself, Show Dependencies shows the chosen object's. What If lists what
// an edit or a deletion of the object may affect, read-only: the objects
// on its paths, those that lose an input, those that fail now, and what a
// held preview of the edit built or failed; what nothing evaluated never
// reads as built. The window only reads: the design, its undo history,
// visibility, the Timeline marker and an open command's inputs stay as
// they were; the highlight ends with the window.
//
// Logged for UI tests: "Dependencies of <name>: <p> parent(s), <c>
// child(ren): parents <rows>; children <rows>" each time an object is
// shown (top-level rows as "<name> (<reason>[, <state>])" joined by " | "),
// "Dependencies highlight <name>" / "Dependencies highlight cleared",
// "Dependencies impact <edit|delete>: <n> item(s) in <m> component(s):
// <name>: <effect>; …", "Dependencies failed: <why>".
class DependenciesDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::DependenciesDialog)

public:
  DependenciesDialog(DependencySource source, const QJsonObject& of, QWidget* parent = nullptr);
  ~DependenciesDialog() override;
  DependenciesDialog(const DependenciesDialog&) = delete;
  DependenciesDialog& operator=(const DependenciesDialog&) = delete;

  // Shows another object's dependencies.
  void showOf(const QJsonObject& of);
  // The design changed while the window is open (mitcad#5799: an Undo, a
  // recompute, an agent's command): its rows read again, so that none
  // shows an object that is gone; the chosen row stays chosen while its
  // object is still listed, else the shown object is, and the highlight
  // follows (none stays on an object that is gone). When the shown object
  // itself is gone, the window says so and shows no rows. Logged
  // "Dependencies refreshed: the design changed".
  void designChanged();
  // What If: 0 nothing, 1 an edit, 2 a deletion.
  void setImpact(int change);
  // Chooses the first row of the node `key`; false when none shows it.
  bool chooseNode(const QString& key);
  // The chosen row's node key; empty for none (a group's row).
  QString chosenKey() const;
  // The buttons' actions on the chosen row.
  void findChosenInBrowser();
  void findChosenInTimeline();
  void editChosen();
  void showChosen();
  // The edit Edit asked for, run by openDependencies once the window has
  // closed; empty for none.
  QString editKey() const { return m_editKey; }
  QJsonObject editNode() const { return m_nodes.value(m_editKey).toObject(); }

  QTreeWidget* tree() const { return m_tree; }
  QTreeWidget* impactList() const { return m_impact; }
  QString summary() const;
  QSize sizeHint() const override;

protected:
  void done(int result) override;

private:
  // `shownBefore`: the name the window showed before the design changed;
  // a query that now fails says that it is gone.
  void refresh(const QString& shownBefore = QString());
  void refreshImpact();
  void chosenChanged();
  void clearHighlight();
  QTreeWidgetItem* addBranch(QTreeWidgetItem* under, const QJsonObject& branch);

  DependencySource m_source;
  QJsonObject m_of;
  QJsonObject m_nodes;
  QString m_name;
  QString m_highlighted;
  QString m_editKey;
  bool m_refreshing = false; // designChanged's own refresh (mitcad#5799)
  QLabel* m_summary = nullptr;
  QTreeWidget* m_tree = nullptr;
  QComboBox* m_whatIf = nullptr;
  QLabel* m_impactSummary = nullptr;
  QTreeWidget* m_impact = nullptr;
  QPushButton* m_show = nullptr;
  QPushButton* m_browser = nullptr;
  QPushButton* m_timeline = nullptr;
  QPushButton* m_edit = nullptr;
};

// Opens Dependencies… over `parent` for `of`, modal, and runs the Edit
// chosen in it once it has closed. False, and nothing opens, without a
// query or a target. `open`, when given, points at the window while it is
// open (mitcad#5799: the design's refresh tells it that the design
// changed); it is null again once the window is gone.
bool openDependencies(QWidget* parent, const DependencySource& source, const QJsonObject& of,
                      QPointer<DependenciesDialog>* open = nullptr);

} // namespace mitcad
