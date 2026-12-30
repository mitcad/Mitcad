// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QCoreApplication>
#include <QDialog>
#include <QJsonArray>
#include <QJsonObject>
#include <QKeySequence>
#include <QList>
#include <QString>
#include <QStringList>

#include "../framework/Selection.hpp"
#include "../framework/ShownGeometry.hpp"

class QComboBox;
class QKeyEvent;
class QLabel;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;
class QWidget;

namespace mitcad {

// A row of the window (mitcad#7005): its object, and what the feature
// `usedBy` uses of the object the dependency is on, as the answer's branch
// lists it (its `geometry` and `used_by`); no geometry where the dependency
// names none (a profile, a whole body, a parameter) and for the shown object.
struct DependencyRow {
  QString key;
  QJsonObject node;
  QString usedBy;
  QJsonArray geometry;
};

// What Dependencies… needs of the design and of the window around it
// (mitcad#5752). `query` runs the model's `dependencies` query and throws
// when the model cannot answer (ModelBusy while it computes); the others
// act on one of the answer's nodes, by its key and its description (the
// answer's `nodes` entry), and may be empty.
struct DependencySource {
  std::function<QJsonObject(const QJsonObject& query)> query;
  // The chosen row highlighted for as long as it is chosen: only its
  // geometry where it has any, else its object's whole result; a row with
  // an empty key ends the highlight. How much is highlighted.
  std::function<ShownGeometry(const DependencyRow& row)> highlight;
  // Brings what is highlighted into view and frames it: "zoom", "pan", or
  // "none" when nothing is shown (the camera stays).
  std::function<QString()> frame;
  // Its row in the Browser, its cell in the Timeline: false when there is
  // none.
  std::function<bool(const QString& key, const QJsonObject& node)> findInBrowser;
  std::function<bool(const QString& key, const QJsonObject& node)> findInTimeline;
  // Opens its editor; run once the window has closed.
  std::function<void(const QString& key, const QJsonObject& node)> edit;
  // Fit (mitcad#6964): whether the object has a shape to frame in the
  // view, the view framed to it (false when there was nothing), and the
  // keys View › Fit has now, which do the same while the window has the
  // keyboard.
  std::function<bool(const QString& key, const QJsonObject& node)> canFit;
  std::function<bool(const QString& key, const QJsonObject& node)> fit;
  std::function<QList<QKeySequence>()> fitKeys;
  // Whether a drawing's sheet covers the view now, which canFit then
  // refuses for every object: said as Fit's reason (mitcad#7124).
  std::function<bool()> drawingOpen;
  // The icon (app/icons) of a node's row (mitcad#7223); empty: no icons.
  std::function<QString(const QJsonObject& node)> icon;
};

// What a selection item's dependencies are asked of (the query's `of`): a
// body, a face, an edge or a vertex the feature that made it (a body by
// its uid), a sketch and what is picked in it the sketch, construction
// geometry its feature or the origin plane, a component's occurrence that
// placement (the root's row: the root component), a timeline feature the
// feature. Empty for an item that has none (an origin axis or point).
QJsonObject dependencyTarget(const SelectionItem& item, const QString& component = QString());

// An answer's node in words, as a row shows it: "Extrude1", "Sketch2 in
// Bracket", "Pocket1 (suppressed)", "Pocket 1 in Setup 1" (an operation),
// "spacing = 10 mm", "Bracket:1", "XY Plane", "Linked file part.mitcad", "Assembly around the design
// (holder.mitcad)", "A feature the design no longer has".
// A mount frame's joint origin is named by the frame, "End A" (mitcad#7050).
QString dependencyNodeText(const QJsonObject& node);
// The same for the log, with the name as it is stored ("mount:end_a").
QString dependencyNodeLog(const QJsonObject& node);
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
// highlights what the dependency uses (the faces, edges and points it names,
// mitcad#7005), or the row's whole object where it names none, for as long
// as the row is chosen, and brings it into view; the rows listed anew (the
// window opened, the design changed) move no camera. Fit frames the row's
// whole object (mitcad#6964), Find in Browser, Find in Timeline and Edit go
// to the object itself, Show Dependencies shows the chosen object's. A click
// on a setup's or an operation's row selects it in the Browser
// (mitcad#7223). The window is modeless: the view, the Browser and the
// Timeline take input while it is open. A button that does not take the
// chosen row says why in its tooltip while it is disabled (mitcad#7124).
// What If lists what an edit or a deletion of the object may affect,
// read-only: the objects on its paths, those that lose an input, those that
// fail now, and what a
// held preview of the edit built or failed; what nothing evaluated never
// reads as built. The window only reads: the design, its undo history,
// visibility, the Timeline marker and an open command's inputs stay as
// they were (a chosen row and Fit move the camera alone); the highlight
// ends with the window.
//
// Logged for UI tests: "Dependencies of <name>: <p> parent(s), <c>
// child(ren): parents <rows>; children <rows>" each time an object is
// shown (top-level rows as "<name> (<reason>[, <state>])" joined by " | "),
// "Dependencies highlight <name>: <n> faces, <n> edges" / "Dependencies
// highlight cleared", "Dependencies view <name>: <zoom|pan|none>" when a row
// is chosen (not when the rows are listed anew),
// "Dependencies fit <name>" ("Dependencies fit <name>: nothing to show"),
// "Dependencies impact <edit|delete>: <n> item(s) in <m> component(s):
// <name>: <effect>; …", "Dependencies failed: <why>".
class DependenciesDialog : public QDialog {
  Q_DECLARE_TR_FUNCTIONS(mitcad::DependenciesDialog)

public:
  DependenciesDialog(DependencySource source, const QJsonObject& of, QWidget* parent = nullptr);
  DependenciesDialog(const DependenciesDialog&) = delete;
  DependenciesDialog& operator=(const DependenciesDialog&) = delete;

  // Shows another object's dependencies.
  void showOf(const QJsonObject& of);
  // The design changed while the window is open (mitcad#5799: an Undo, a
  // recompute, an agent's command): its rows read again, so that none
  // shows an object that is gone; the chosen row stays chosen while its
  // object is still listed, else the shown object is, and the highlight
  // follows (none stays on an object that is gone); the branches opened
  // stay open. When the shown object itself is gone, the window says so
  // and shows no rows. Logged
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
  void fitChosen(); // nothing while Fit is disabled
  // The edit Edit asked for, run by openDependencies once the window has
  // closed; empty for none.
  QString editKey() const { return m_editKey; }
  QJsonObject editNode() const { return m_nodes.value(m_editKey).toObject(); }

  QTreeWidget* tree() const { return m_tree; }
  QTreeWidget* impactList() const { return m_impact; }
  QString summary() const;
  QSize sizeHint() const override;

protected:
  // Ends the highlight, whatever closes the window. (Destroyed without it,
  // with its design's window, the highlight goes with that.)
  void done(int result) override;
  // View › Fit's keys (mitcad#6964), before the menu bar's shortcuts.
  bool event(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;

private:
  // `shownBefore`: the name the window showed before the design changed;
  // a query that now fails says that it is gone.
  void refresh(const QString& shownBefore = QString());
  void refreshImpact();
  void chosenChanged();
  // The buttons' tooltips for the chosen node: what an enabled one does,
  // why a disabled one is (mitcad#7124).
  void explainButtons(const QString& key, const QString& kind);
  // A click on a row: a setup or an operation is selected in the Browser
  // (mitcad#7223).
  void rowClicked(const QTreeWidgetItem* item);
  void setRowIcon(QTreeWidgetItem* item, const QJsonObject& node) const;
  bool drawingOpen() const;
  void clearHighlight();
  // The chosen row, and where a row is among the rows: the keys and reasons
  // from the top (one object can be listed many times, mitcad#7005).
  DependencyRow chosenRow() const;
  static QStringList rowPath(QTreeWidgetItem* item);
  void choose(QTreeWidgetItem* item);
  bool chooseRow(const QStringList& path);
  bool isFitKey(const QKeyEvent* key) const;
  void showTitle(); // with m_name (mitcad#7662)
  QTreeWidgetItem* addBranch(QTreeWidgetItem* under, const QJsonObject& branch);

  DependencySource m_source;
  QJsonObject m_of;
  QJsonObject m_nodes;
  QString m_name;
  QString m_highlighted;
  QString m_editKey;
  QString m_fitAsked; // the chosen node canFit was asked of; empty: ask again
  bool m_refreshing = false; // designChanged's own refresh (mitcad#5799)
  bool m_listing = false;    // the rows listed anew: the camera stays (mitcad#7005)
  QLabel* m_summary = nullptr;
  QTreeWidget* m_tree = nullptr;
  QComboBox* m_whatIf = nullptr;
  QLabel* m_impactSummary = nullptr;
  QTreeWidget* m_impact = nullptr;
  QPushButton* m_show = nullptr;
  QPushButton* m_fit = nullptr;
  QPushButton* m_browser = nullptr;
  QPushButton* m_timeline = nullptr;
  QPushButton* m_edit = nullptr;
};

// Opens Dependencies… over `parent`, the design's page, for `of`, modeless
// (mitcad#6964), and returns at once with the window, which is deleted when
// it closes; the Edit chosen in it runs then. Null, and nothing opens,
// without a query or a target.
DependenciesDialog* openDependencies(QWidget* parent, const DependencySource& source, const QJsonObject& of);

} // namespace mitcad
