// SPDX-License-Identifier: MIT
#pragma once

#include <QJsonArray>
#include <QJsonObject>
#include <QStringList>
#include <QWidget>

#include "Selection.hpp"

class QLabel;
class QModelIndex;
class QPushButton;
class QTreeWidget;
class QTreeWidgetItem;

namespace mitcad {

// Pure scope edits: neither a changed preview nor an empty candidate list
// changes these persistent identities.
QJsonObject setCutTargetChecked(const QJsonObject& scope, const QJsonObject& target,
                                const QString& body, bool checked);
QJsonObject selectCutTargets(const QJsonObject& scope, bool all);
// A row an automatic scope leaves out only because it moves against the
// cut's component through joints (the report row's `joint_motion`,
// mitcad#1789), checked in the list: the scope turns explicit with every
// eligible row of `report` (the preview's `cut_targets`) checked now, their
// body exceptions kept, plus `target`, in one step. With `body`, only that
// body of the target: its other bodies go to `excluded_bodies`.
QJsonObject includeMovingCutTarget(const QJsonObject& scope, const QJsonObject& report,
                                   const QJsonObject& target, const QString& body);

// What the view hides when a new cut's panel opens (mitcad#475), from the
// model's `components` and `bodies` queries and the `document` query's
// display: {"hidden_occurrences": [paths whose light bulb is off],
// "hidden_bodies": [uids whose light bulb is off], "isolated": [the
// isolated items], "seen": []}.
QJsonObject cutTargetVisibility(const QJsonObject& components, const QJsonArray& bodies,
                                const QJsonObject& document);
// What an Affected components row says under its name (mitcad#5895, GitHub
// mitcad/Mitcad#1842): a row's `reason`, `note` or `walls` in the words a
// person reads (the text before a `[placed: …]` tail, userText),
// translated, without the row's name `name` before it ("Root / Part1: …"
// as a failed boolean's reason gave it); empty for an empty text.
QString cutRowText(const QString& text, const QString& name);
// A preview's cut targets against that visibility (mitcad#475): each row
// seen for the first time in an automatic scope starts unchecked when it is
// hidden (its occurrence's light bulb or one above it off, or Isolate
// shows none of its bodies: `excluded`), or only its hidden bodies do
// (`excluded_bodies`); a row seen before keeps what the user chose. In an
// explicit scope (a new cut of its own component alone, mitcad#4588) an
// included row seen for the first time does so too: hidden, it leaves
// `included`, else its hidden bodies are excluded. The
// rows and bodies of the report that are hidden get "hidden": true, for
// the list. True when the scope changed.
bool excludeHiddenCutTargets(QJsonObject& scope, QJsonObject& visibility, QJsonObject& report);

class CutTargetsPanel final : public QWidget {
  Q_OBJECT
public:
  explicit CutTargetsPanel(QWidget* parent = nullptr);
  void setScope(const QJsonObject& scope);
  // The preview's `cut_targets`; empty: the list is stale while the inputs
  // change, its line kept until a preview computes (setComputing) or ends.
  void setPreview(const QJsonObject& report);
  // A whole preview report (mitcad#2118): its `cut_targets` (setPreview);
  // without them, a failed preview's (`status` "error") cause in the words a
  // person reads, the same as the panel's message ("Affected components
  // could not be found: …"), or, `status` "incomplete", inputs that make no
  // cut yet; empty: stale.
  void setPreviewResult(const QJsonObject& report);
  // A preview of the inputs computing: "Updating affected components…"
  // while the list is stale, only then.
  void setComputing(bool computing);
  // For UI tests: "Cut target row C1@O1 at x,y" and "Cut target check C1@O1
  // at x,y" for each row in sight, in the window's coordinates.
  QStringList places() const;
  // Select All and Select none, whose places the command panel logs with
  // its inputs' (mitcad#4588).
  const QWidget* selectAllButton() const;
  const QWidget* selectNoneButton() const;

signals:
  void scopeChanged(const QJsonObject& scope);
  void highlightChanged(const mitcad::Selection& items);
  // The places of the row under the pointer (mitcad#5895: where the cut's
  // boolean failed, its reason's places), painted in the view meanwhile;
  // empty when the pointer left the rows or the row has none.
  void placesHovered(const QJsonArray& places);

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void hideEvent(QHideEvent* event) override;

private:
  void rebuild();
  void highlight(const QModelIndex& index);
  // The line over the list, logged when it changes (for UI tests).
  void setStatus(const QString& text);
  // The stale list: rows and buttons off.
  void markStale();
  // No row hovered any more: nothing highlighted, no places painted.
  void clearHover();
  // What the view highlights for the row, given once per change
  // (highlightChanged): the list turns stale at every typed character, and
  // the command draws every pick's highlight anew when told (mitcad#6402).
  void setHighlighted(const mitcad::Selection& items);
  mitcad::Selection m_highlighted;
  // The places of the row under the pointer, given once per change
  // (placesHovered).
  void setHoveredPlaces(const QJsonArray& places);
  QJsonArray m_hoveredPlaces;
  QJsonObject m_scope;
  QJsonObject m_report;
  bool m_current = false;
  bool m_computing = false;
  bool m_refreshing = false;
  bool m_wraps = false; // a row shows a wrapped reason or note
  QTreeWidget* m_tree = nullptr;
  QLabel* m_status = nullptr;
  QPushButton* m_all = nullptr;
  QPushButton* m_none = nullptr;
};

} // namespace mitcad
