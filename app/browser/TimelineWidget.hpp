// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <utility>

#include <QColor>
#include <QHash>
#include <QPair>
#include <QPoint>
#include <QPointer>
#include <QRect>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QVector>
#include <QWidget>

#include "DocumentSnapshot.hpp"

class QHBoxLayout;
class QLabel;
class QLineEdit;
class QScrollArea;
class QTimer;
class QToolButton;
class QTreeWidget;
class QVBoxLayout;
class QWheelEvent;

namespace mitcad {

class TimelineHistoryList;
class TimelineStrip;

// The timeline, docked at the bottom: the features as icons in
// timeline order (coloured by component), the history marker, and the
// playback buttons that step it. Hovering shows a feature's name, a failed
// feature is red and one with a warning yellow, with a status badge that
// stays whatever the cell's state (mitcad#961, FeatureStatus.hpp) and the
// message as its tooltip; a placeholder of an item an import skipped (mitcad#170) is
// suppressed with a yellow outline, the file's state in its tooltip. Dragging the marker rolls the model back and forward; dragging
// a feature moves it in the timeline, and a place it cannot go shows red
// while dragging. Timeline groups (P9) have a band over their features,
// which a click folds into one folder cell (and a double-click on that
// opens again). Shift+click selects a run of features. A slow second click
// on the only selected feature renames it, as on a Browser row
// (mitcad#4576, cancelSlowRename). A filter (mitcad#98)
// shows only some components' features: the others take no room, a mark
// stands for each run of them, and the marker and the playback buttons step
// between the features shown. The search (mitcad#179) finds features by
// name, type, component and status: a field beside the filter button
// (Ctrl+F, Cmd+F on macOS), the matches outlined in the strip and listed
// with their components over it, stepped through with Enter and the arrow
// keys. The mouse wheel over the strip scrolls it sideways (mitcad#826).
// A Build mount (mitcad#4578) is one cell at its joint, standing for every
// feature the mount made (read from its record, the build_mounts query,
// not from a group: they need not be one run), its members hidden from the
// strip: a click edits the mount, the pointer resting on it asks for the
// list of what it contains (mountListRequested). The mounts of one
// operation (mitcad#7328: a Count set, a pattern's copies, one panel's
// series; `operation` of the same query) are one cell, "Mount Bracket × 5",
// with a fold arrow before it: a click on the arrow shows each mount's own
// cell under a band, another one, or one on the band, folds them again.
// An entry (mitcad#6671, GitHub mitcad/Mitcad#1791) is a cell between the
// features that is none: a component made empty, pasted, pasted as new,
// moved into or inserted as a copy there, named by the operation and the
// occurrence ("Paste Bolt:2"). The marker, the playback buttons and a
// dragged feature stop on either side of it, the filter goes by its
// components and the owner's mark by its own occurrence; a click selects
// that occurrence. It is not dragged, renamed, edited or deleted, and no
// count of features takes it. The strip's items, and the places the marker
// and reorder signals carry, count the entries too
// (DocumentSnapshot::timelinePlace).
// What the actions do is the BrowserController's.
//
// The History list (mitcad#2427, Preferences › Display › Timeline): the
// same timeline as a vertical list, a row per item with its icon and name
// (TimelineHistoryList), the playback, filter and search buttons above it,
// the search's field on a row of its own under them. It is a presentation
// of the strip's state: its rows are the strip's items, its marker and
// groups the strip's, and its clicks, drags and menus go to the strip's
// own code and this widget's signals.
class TimelineWidget : public QWidget {
  Q_OBJECT

public:
  explicit TimelineWidget(const CommandContext& model, QWidget* parent = nullptr);

  // The strip (the default) or the History list (mitcad#2427); the window
  // places the widget for it (the bottom bar, or under the Browser).
  enum class Presentation { Strip, List };
  void setPresentation(Presentation presentation);
  Presentation presentation() const { return m_presentation; }
  // The History list's height for its buttons and all its rows (a Floating
  // card's content height); the strip's height otherwise.
  int listContentHeight() const;
  // The History list's marker is pressed and dragged (mitcad#3799).
  bool listMarkerDragging() const;
  // The marker is pressed and dragged, on the strip or in the History list
  // (mitcad#4934: its steps' jobs are waited for without drawing).
  bool markerDragging() const;

  // The follow (mitcad#4538, GitHub mitcad/Mitcad#1550): a rebuild that
  // adds a feature at the marker scrolls the strip, or the History list,
  // so that the marker and the feature before it are in view (a folded
  // group's cell or row, or the mark or row of the filter's run, standing
  // for it); so do a drag of the marker when it ends, and a rebuild that
  // moves the marker while Undo, Redo or a playback button names itself
  // (setMarkerMoveCause). Nothing else scrolls: an older feature
  // edited (its command's temporary roll back and forward included),
  // renamed, suppressed or recolored, a feature deleted elsewhere, a
  // design opened. Logged "Timeline follow (<cause>): marker after <name>,
  // scrolled to <value> of <maximum>" ("History follow …" in the list).
  void rebuild(const DocumentSnapshot& snapshot);
  // After a change of the design (mitcad#7018): a snapshot whose
  // timelineKey is the shown one's (a light bulb, a moved component) keeps
  // the cells and gives the History list's light bulbs their states; any
  // other rebuilds. True when it rebuilt.
  bool refresh(const DocumentSnapshot& snapshot);
  // Undo and Redo name themselves ("undo", "redo") around their refresh,
  // and an empty cause after it (mitcad#4538); so does a playback button's
  // move ("playback", mitcad#6609), whose job may take any time.
  void setMarkerMoveCause(const QString& cause) { m_markerMoveCause = cause; }
  // The follow at once, for a marker that is at its place already: asked
  // for with its cause (logged), done once the layout is (showMarker), and
  // not while the marker is dragged.
  void followMarker(const QString& cause);
  // The components' bands, the History list's bars and the search results'
  // swatches taken again from the component palette in effect (mitcad#3134:
  // Preferences › Display › Component colors changed), on the snapshot
  // shown.
  void refreshComponentColors();
  void setFeatureDetailsProvider(std::function<QString(const QString&)> provider) { m_featureDetails = std::move(provider); }
  // Runs a function that asks the provider for many features' details, each
  // read of the model made once for all of them (mitcad#6088).
  void setReadTogether(std::function<void(const std::function<void()>&)> together) { m_readTogether = std::move(together); }
  QStringList hoveredFeatures() const { return m_hoveredFeatures; }
  // Shows only some components' features (mitcad#98): all (an empty
  // filter), the active component's (kActiveFilter) or a component's (its
  // uid), with those of the components placed in it when `subcomponents`.
  // Joints and rigid groups that place occurrences of a shown component
  // are shown too. A window starts at the saved choice, Active Component
  // with its subcomponents by default (mitcad#1662); a choice of all or the
  // active component is saved (`timeline/filter`, `timeline/subcomponents`)
  // when `remember`, one named component is this window's only.
  // A body's filter (mitcad#3834, Show in Timeline Only on a body row):
  // the steps of the body's own history (the model's body_timeline) and
  // the joints that place its component's occurrences; this window's only,
  // never saved. A body that is gone shows everything again.
  void setFilter(const QString& filter, bool subcomponents, bool remember = true);
  QString filter() const { return m_filter; }
  static QString bodyFilter(const QString& body) { return kBodyFilterPrefix + body; }
  bool filtersBody() const { return m_filter.startsWith(kBodyFilterPrefix); }
  bool filterSubcomponents() const { return m_subcomponents; }
  // Whether the filter hides any feature now (its button highlighted).
  bool hidesFeatures() const { return m_hiddenCount > 0; }
  static const QString kActiveFilter;
  static const QString kBodyFilterPrefix; // "body:" before the body's uid
  // Shared presentation metadata and menu for native timeline adapters.
  QSet<QString> filteredFeatures() const;
  QString filterLabel() const;
  void showFilterMenu(const QPoint& globalPosition);
  // Selects a feature and scrolls to it (Find in Timeline).
  void selectFeature(const QString& uid);
  // Mirrors an external selection exactly (the browser's rows, mitcad#177),
  // without emitting a selection signal; logs it and scrolls to it when it
  // changed. Missing features are ignored; the selection stays in timeline
  // order.
  void setSelectedFeatures(const QStringList& uids);
  // Selects the entry of a made or copied component as a click on it does
  // (mitcad#6671), without a signal: its occurrence's row was picked. One
  // the filter hides stays hidden, unselected.
  void selectEntry(const QString& uid);
  // No entry selected any more: something else was picked.
  void dropSelectedEntry();
  // The entry selected in the timeline; empty: none.
  QString selectedEntry() const;
  // Marks the features that made what is selected in the view (mitcad#1704:
  // a face's feature, a body's last feature, a sketch's sketch) with the
  // owner's mark, a dashed ring of the selection's colour (FeatureStatus.hpp,
  // CellState::marked); the timeline's own selection stays as it is and
  // wins over a mark. A folded group's cell shows its members' marks.
  // Emits nothing. When they changed: logged in timeline order ("Timeline
  // owner marks: F2 Extrude1", "Timeline owner marks: none") and, when none
  // of their cells is in sight, the last one is scrolled to.
  void setMarkedFeatures(const QStringList& uids);
  QString selectedFeature() const;
  // The selected features (Ctrl toggles, a Shift run or an external set), in timeline order.
  QStringList selectedFeatures() const;
  // Folds a timeline group into one cell or opens it (this window's view
  // of it, P9); a renamed group keeps how it was shown.
  void setGroupCollapsed(const QString& name, bool collapsed);
  bool isGroupCollapsed(const QString& name) const { return m_collapsed.contains(name); }
  void groupRenamed(const QString& name, const QString& newName);
  // A design was opened, before its rebuild: its groups as `folds` has them
  // (mitcad#6572; DesignFolds::groupKey: folded or open), any other as it is
  // first shown; the design before's folds are forgotten.
  // The operations of mounts and the mounts open (mitcad#7328,
  // DesignFolds::openMountSets and openMounts) as it was left; the others
  // are folded.
  void designOpened(const QHash<QString, bool>& folds, const QSet<QString>& openMountSets = {},
                    const QSet<QString>& openMounts = {});
  // The groups folded or opened otherwise than they are first shown, to
  // keep for the design's next opening.
  QHash<QString, bool> groupFolds() const;
  QSet<QString> openMountSets() const { return m_openMountSets; }
  QSet<QString> openMounts() const { return m_openMounts; }
  // The mounts one operation made (mitcad#7328), known by its first mount's
  // component: shown each in its own cell and row, or folded into one. One
  // state for the strip and the History list; `component`'s items under its
  // row are the History list's alone.
  void setMountSetOpen(const QString& key, bool open);
  bool isMountSetOpen(const QString& key) const { return m_openMountSets.contains(key); }
  void setMountOpen(const QString& component, bool open);
  // The mounted components a cell stands for: a folded operation's all, a
  // mount's own one; none for another feature.
  QStringList mountCellMounts(const QString& uid) const;
  // The timeline groups as the strip shows them, for another presentation
  // of the timeline (the AppKit one, mitcad#1077): each group's name, its
  // first and last feature shown, and whether it is folded into one cell
  // (a group the marker is inside of shows open). Read from the strip, so
  // there is one folded state.
  struct ShownGroup {
    QString name;
    QString first; // feature uids
    QString last;
    bool collapsed = false;
  };
  QVector<ShownGroup> shownGroups() const;
  // Whether a feature is a Build mount's cell (mitcad#4578): the mount's
  // joint, which the strip shows for the whole mount.
  bool isMountCell(const QString& uid) const;
  // Whether that cell stands for one mount, not for a folded operation's
  // several (mitcad#7845).
  bool isOneMountCell(const QString& uid) const;
  // Previews features as the cells' own hover does (mitcad#4578: a row of
  // a mount's list); the built ones before the marker are told
  // (featuresHovered). An empty list ends the preview; until then it shows
  // whenever the pointer is on no cell and no row.
  void previewFeatures(const QStringList& uids);
  // Whether a plain click on a Build mount's cell (its joint `joint`) picks
  // it for the running command instead of editing the mount (mitcad#4606:
  // a pattern or a mirror of components takes the mounted component); it
  // is then told as a click (featuresClicked). None: the click edits.
  void setMountCellPicks(std::function<bool(const QString& joint)> picks) { m_mountCellPicks = std::move(picks); }
  // Another presentation's pointer over a cell (mitcad#1076): the
  // feature's uid, or a folded group's first feature for the group; empty
  // when it left. Previews as the strip's own hover does (featuresHovered).
  void hoverFeature(const QString& uid);
  // The cell's tooltip (rich text) as the strip shows it: the feature's
  // details (the feature details provider) and state, or a folded group's
  // name and size; empty for an unknown feature.
  QString featureToolTip(const QString& uid);
  // Renames a feature in place, or in another presentation of the timeline
  // when one is set (mitcad#1356: the AppKit timeline's Rename Feature
  // dialog, which its F2 opens too).
  void startRename(const QString& uid);
  void setPresentationRenamer(std::function<void(const QString& uid)> renamer) {
    m_presentationRenamer = std::move(renamer);
  }
  // Closes an open rename editor without renaming; false when none is open.
  bool cancelEditing();
  // The slow second click that renames (mitcad#4576, GitHub
  // mitcad/Mitcad#1580), as on a Browser row: a plain click on the feature
  // that is already the only one selected, on its cell in the strip or its
  // name in the History list, without a drag, waits the system's
  // double-click interval and then asks to rename it (renameClicked), unless
  // a double-click, another press, a key, another selection, the feature
  // gone, or the timeline hidden, deactivated or left for another control
  // came first. Logged as "Timeline slow click on <name>" when it starts
  // to wait, "Timeline slow click renames <name>" when it asks, and
  // "Timeline slow click on <name> cancelled" when something came first.
  void cancelSlowRename();
  bool slowRenamePending() const { return !m_slowRename.isEmpty(); }
  // Logs where the features and the marker are, for UI tests (when changed).
  void logLayout();
  // The search (mitcad#179): opens the field with the keys in it (Ctrl+F in
  // the timeline or the browser), or closes it, which clears it. Clearing
  // the search brings back the scroll position and the selection it began
  // with, unless something else was selected since.
  void openSearch();
  void closeSearch();
  bool isSearchOpen() const;
  // Other toolkit presentations use this same search and restoration state.
  void beginExternalSearch();
  void setSearchText(const QString& text);
  QString searchText() const;
  QString searchCountText() const;
  QStringList searchMatches() const { return m_matches; }
  int currentSearchMatch() const { return m_match; }
  // A match's tooltip in the results: its name, then its level word,
  // Suppressed or Rolled back (mitcad#1040, mitcad#1104); the AppKit
  // results show the same (mitcad#1358).
  QString searchResultToolTip(const QString& uid) const;
  // A match's component colour in the results, its swatch beside the
  // component's name: the band colour the strip draws under the feature
  // (mitcad#1104); invalid for a feature of the root, which has no band and
  // no swatch. The AppKit results draw the same (mitcad#1380).
  QColor searchResultColor(const QString& uid) const;
  void stepSearch(int delta);
  void goToMatch(int index);
  void showSearchMenu(const QPoint& globalPosition);

  // A sketch's work steps above the timeline (mitcad#5214, Preferences ›
  // Display › Sketch steps: Above the timeline; MainWindowSketchSteps.cpp).
  // The feature sketch mode edits: its cell (a folded group's or a mount's
  // cell standing for it) drawn as a selected one and its History list row
  // selected, brought into sight; empty: none. Logged "Timeline edited
  // mark: Sketch2" and "Timeline edited mark: none" when it changes.
  void setEditedFeature(const QString& uid);
  QString editedFeature() const { return m_editedFeature; }
  // For reading only (while a sketch is edited with its steps above): the
  // pointer's hover, the tooltips and the wheel work, a press, a
  // double-click, a release, a key and a context menu on the strip or the
  // History list are not taken (no feature edited or selected, no marker or
  // feature dragged, nothing renamed or deleted), and the playback buttons
  // are disabled. Logged "Timeline read-only: on" and "... off", and
  // "Timeline read-only: click not taken" for each press it refuses.
  void setReadOnly(bool readOnly);
  bool isReadOnly() const { return m_readOnly; }
  // Where a feature's cell (or the folded group's or mount's cell standing
  // for it) or its History list row is, in global coordinates, when it is
  // in sight; an empty rectangle otherwise.
  QRect featureAnchor(const QString& uid) const;
  // For the UI tests (mitcad#6004): in the strip, the tooltip of the named
  // feature's cell, or of the marker (`marker`), asked for as the pointer's
  // rest asks for it (the request at the cell's or the marker's middle,
  // scrolled into sight first); returns that cell or the marker in global
  // coordinates, or an empty rectangle when the strip does not show it.
  QRect requestStripTooltip(const QString& name);

signals:
  // The pointer rests on a 2D sketch's cell or History list row (as a
  // tooltip comes): `sketch` its uid, `anchor` the cell or row in global
  // coordinates (mitcad#5214). The tooltip shows as before.
  void sketchStepsRequested(const QString& sketch, const QRect& anchor);
  // The pointer left that sketch's cell or row.
  void sketchHoverLeft();
  // The timeline's selection changed (a click, the Browser's rows, the
  // view), in timeline order (mitcad#5214).
  void selectedFeaturesChanged(const QStringList& uids);
  // The cells or rows moved in the panel (scrolled), so that what is
  // placed by them follows (mitcad#5214).
  void cellsMoved();
  void filterChanged();
  // Preview only: leaves the selection and history marker untouched. The
  // built features whose faces show, and a failed one whose error's places
  // are painted (mitcad#6399).
  void featuresHovered(const QStringList& uids);
  // A click selected a feature, a Shift+click a run of them (in timeline
  // order); or the uid of the entry clicked, alone (mitcad#6671).
  void featuresClicked(const QStringList& uids);
  void editRequested(const QString& uid);
  void contextMenuRequested(const QString& uid, const QPoint& globalPosition);
  void deleteRequested(const QStringList& uids);
  void renamed(const QString& uid, const QString& name);
  // A slow second click on the only selected feature asks to rename it
  // (mitcad#4576); the controller starts the rename when the model can
  // change (startRename).
  void renameClicked(const QString& uid);
  // The marker: a drag starts, crosses features, ends; the playback
  // buttons ask for a position. Positions and the index of a reorder are
  // places among the timeline's items (DocumentSnapshot::timelinePlace).
  void markerDragStarted();
  void markerDragged(int position);
  void markerDragFinished(int position);
  void markerRequested(int position);
  void reorderRequested(const QString& uid, int index);
  // A right click on a group's band or folded cell.
  void groupMenuRequested(const QString& name, const QPoint& globalPosition);
  // A group was folded or opened (setGroupCollapsed), after the strip shows
  // it so (mitcad#1077).
  void groupCollapsedChanged(const QString& name, bool collapsed);
  // The pointer rests on a Build mount's cell (mitcad#4578), the strip's or
  // the History list's row: `joint` the mount's joint (its cell's
  // feature), `anchor` the cell in global coordinates. The window shows the
  // list of what the mount contains above it.
  void mountListRequested(const QString& joint, const QRect& anchor);
  // The pointer left a mount's cell: its list closes unless the pointer
  // goes on into it.
  void mountHoverLeft();
  // The pointer over a cell or row of mounts an operation made with others
  // (mitcad#7328): the mounted components it stands for, to be marked in
  // the view with what their mounts made (featuresHovered); none when it
  // left.
  void mountsHovered(const QStringList& components);
  // The menu of a whole operation, asked for on its arrow, its band or its
  // open row in the History list; `key` its first mount's component. (Its
  // folded cell asks with contextMenuRequested.)
  void mountSetMenuRequested(const QString& key, const QPoint& globalPosition);
  // An item's row under a mount in the History list: the pointer on it (an
  // empty component when it left), and a click. `item`: its place among the
  // mount's items (mountItems, in the tree).
  void mountItemHovered(const QString& component, int item);
  void mountItemClicked(const QString& component, int item);
  // The fx badge of a feature suppressed by a condition (mitcad#862): the
  // pointer rests on it (`pinned` false) or it was clicked; `anchor` is
  // the badge in global coordinates.
  void bindingsRequested(const QString& uid, const QRect& anchor, bool pinned);
  // A search began (its text is no longer empty): what is selected now
  // comes back when it is cleared. A step to a match selects it as a click
  // does (featuresClicked).
  void searchStarted();
  void searchChanged();
  // The search was cleared after it selected matches, with nothing else
  // selected since: the timeline shows its selection from before again;
  // the rest of the window is to follow.
  void searchRestored();
  // A row's light bulb in the History list (mitcad#2427): a sketch's or a
  // construction feature's own, or the bodies a feature made or last
  // changed (DocumentSnapshot::bodiesByFeature).
  void eyeClicked(const QString& uid);
  // The History list's rows changed in number or folding: its height for
  // them changed (listContentHeight).
  void listHeightChanged();
  // The History list's marker pressed (`held` true) and its drag ended,
  // released or taken by a modal dialog (false, after markerDragFinished):
  // the window holds the list's place meanwhile (mitcad#3799,
  // FloatingLayout::holdLeftColumn). Not for the strip's marker. Also from
  // a click on a row until the time for a double-click has passed
  // (mitcad#7652): what the click selects can add rows to the Browser, and
  // the second press then met another row, whose feature opened. And on
  // while the pointer is then on the buttons over the list (W-842).
  void listMarkerHeld(bool held);

protected:
  void changeEvent(QEvent* event) override;
  bool event(QEvent* event) override;
  bool eventFilter(QObject* watched, QEvent* event) override;
  void resizeEvent(QResizeEvent* event) override;

private:
  friend class TimelineStrip;
  friend class TimelineHistoryList;

  // The strip's state as the History list reads it (mitcad#2427), and its
  // gestures given to the strip's own code: the items in timeline order,
  // whether the filter hides one, its component colour (-1: the root), the
  // groups as the strip shows them (their first and last item), the
  // marker, the boundaries the marker and a dragged feature can take, the
  // search's matches and the owners' marks.
  struct GroupRange {
    QString name;
    int first = 0;
    int last = 0;
    bool collapsed = false;
  };
  int itemCount() const;
  const DocumentSnapshot::Feature& itemFeature(int i) const;
  bool itemFiltered(int i) const;
  int itemColour(int i) const;
  QVector<GroupRange> groupRanges() const;
  // A Build mount's cell (mitcad#4578): the item that is one (its joint's),
  // an item it stands for (hidden), the cell's text ("Mount Bracket") and
  // the items it stands for (a folded group's run, else the item itself).
  bool itemIsMountHead(int i) const;
  bool itemIsMountMember(int i) const;
  QString itemMountLabel(int i) const;
  QString itemMountIcon(int i) const;
  // The operations that made several mounts (mitcad#7328), as the strip
  // shows them: known by `key`, its row's text and its name in the logs,
  // whether a click edits it (a Count set) and whether its mounts are shown;
  // the first cell's item (-1: the filter hides it) and its last item.
  struct MountSetRow {
    QString key;
    QString text;
    QString logName;
    bool edited = false;
    bool open = false;
    int head = -1;
    int last = -1;
  };
  QVector<MountSetRow> mountSetRows() const;
  // The operation item i's mount cell is in or stands for (empty: none),
  // the component it mounted (its first), its name in the logs, and how
  // many of a folded one's mounts are after the marker while others are not.
  QString itemMountSet(int i) const;
  QString itemMountComponent(int i) const;
  QString itemMountLogName(int i) const;
  int itemMountsAfterMarker(int i) const;
  // A click on an open operation's row: a Count set's edit, else all its
  // mounts selected; and the pointer on it.
  void clickMountSet(const QString& key);
  void hoverMountSet(const QString& key);
  void hoverFeatures(const QStringList& features);
  void tellMountsHovered(const QStringList& components);
  // The open operations and mounts of the snapshot before kept for this
  // one's, those that are gone forgotten.
  void carryMountFolds();
  // An item that is the entry of a made or copied component (mitcad#6671),
  // no feature; and how many of a run of items are features.
  bool itemIsEntry(int i) const;
  int itemFeatures(int first, int last) const;
  QVector<int> itemCellMembers(int i) const;
  int markerPosition() const;
  bool boundaryAllowed(int g) const;
  bool itemFound(const QString& uid) const;
  bool itemMarked(const QString& uid) const;
  QString itemToolTip(int i);
  void clickItem(int i, bool shift, bool toggle);
  void contextItem(int i, const QPoint& globalPosition);
  bool canMoveItem(int item, int index, QString* reason);
  const DocumentSnapshot& snapshot() const { return m_snapshot; }
  // The marker's bar and its handle in the strip's colours.
  QColor listMarkerColor() const;
  QColor listMarkerHandleColor() const;
  // The History list follows the strip's selection, marks and matches.
  void followList();
  // The slow second click (mitcad#4576): whether a press on the feature
  // may be one (it is the only one selected and no rename editor is open),
  // and the wait for the double-click interval after its release.
  bool slowRenameTarget(const QString& uid) const;
  void armSlowRename(const QString& uid);
  // Cancels the wait when the selection is no longer the feature alone.
  void followSlowRename();
  // A focus change the user made (a click or Tab elsewhere, another window
  // active), which ends the wait; not one a command's code makes.
  static bool focusTakenAway(Qt::FocusReason reason);
  // The follow followMarker asked for (mitcad#4538).
  void showMarker();

  // The playback buttons' icons and the marker in the colours of the
  // palette, light or dark (mitcad#14); logs them when they change.
  void applyPalette();
  // The filter (mitcad#98): the components whose features it shows (empty:
  // all), whether a feature is shown, its menu and its button's state.
  QSet<QString> filteredComponents() const;
  bool passesFilter(const DocumentSnapshot::Feature& feature, const QSet<QString>& components,
                    const QHash<QString, QString>& occurrenceComponents) const;
  // A joint or rigid group that places occurrences of one of the
  // components (its sides' paths or its members).
  bool jointReaches(const DocumentSnapshot::Feature& feature, const QSet<QString>& components,
                    const QHash<QString, QString>& occurrenceComponents) const;
  // A body's filter (mitcad#3834): its steps and component read again from
  // the model; false when the body is gone (the filter then clears).
  bool readBodySteps();
  void showFilterMenu();
  void updateFilterButton();
  // The filter's name in words while it hides features (mitcad#8049):
  // beside the button (Strip) or on a row of its own (List), cut with "…"
  // where its room ends; whole in its accessible name and tooltip.
  void fitFilterScope();
  // The choice of all or the active component saved (mitcad#1662).
  void saveFilter() const;
  // The search (mitcad#179): the field's text changed; the matches found
  // again (after a change of the text or the timeline); a step to the
  // previous or next match, or to one; the list of matches over the field;
  // the field's menu of filters.
  void searchTextChanged();
  void endSearch();
  void updateMatches();
  void updateSearchCount();
  void fillSearchList();
  void showSearchList();
  void hideSearchList();
  void placeSearchList();
  void showSearchMenu();
  void logSearchList();
  // A wheel over the strip or its scroll bar (mitcad#826): the larger of
  // its two deltas scrolls the strip sideways; nothing goes on to the view.
  void wheelStrip(QWheelEvent* event);
  // The rename editor over its cell in the scroll area's viewport, as wide
  // as the name needs and wholly in the visible timeline (mitcad#1742);
  // logs its place when it changes.
  void placeEditor();

  std::function<QString(const QString&)> m_featureDetails;
  std::function<void(const std::function<void()>&)> m_readTogether; // setReadTogether
  std::function<void(const QString&)> m_presentationRenamer; // setPresentationRenamer
  QStringList m_hoveredFeatures;
  // Another control's preview (previewFeatures: the Dependencies window's
  // chosen row, a mount card's row; empty: none), not the pointer's hover
  // (mitcad#5799): the pointer leaving the Timeline, or its window losing
  // the input, does not end it. The pointer on a cell or a row takes over
  // and gives it back as it leaves (mitcad#6964).
  QStringList m_previewed;
  // The cells' tooltips the visible-text guard read since the last rebuild
  // (mitcad#1741).
  QStringList m_guardTexts;
  const CommandContext& m_model;
  DocumentSnapshot m_snapshot; // the last rebuild's
  QSet<QString> m_collapsed;   // folded groups
  QSet<QString> m_seenGroups;  // groups shown before, by name and first feature (mitcad#5579)
  // The operations of mounts shown open, the mounts open under them, and
  // the operation each mount was in at the last rebuild (mitcad#7328).
  QSet<QString> m_openMountSets;
  QSet<QString> m_openMounts;
  QHash<QString, QString> m_mountSetOf;
  QStringList m_hoveredMounts;
  QVector<QPair<QString, QToolButton*>> m_buttons; // the playback buttons
  QVector<int> m_buttonIcons; // their QStyle::StandardPixmap
  QStringList m_buttonSymbols; // their SF Symbols in a floating card; empty: the style's
  QString m_loggedColours;
  // The components' band colours as last logged (mitcad#1876): "Timeline
  // component colors: Bolt #e0892a, Plate #3aa35b" (the root has no band;
  // "none" without components), the colours the Browser's bars take too.
  QString m_loggedComponentColors;
  // Whether the last rebuild took the components' colours for a dark
  // palette (mitcad#3134: an accessible palette's values differ by it).
  bool m_componentColorsDark = false;
  // The features' colour marks as last logged (mitcad#2185): "Timeline
  // feature colors: Extrude1 root, Extrude2 #e0892a", each feature by the
  // component it makes, else its own.
  QString m_loggedFeatureColors;
  // The mounts shown as one cell each as last logged (mitcad#4578):
  // "Timeline mounts: Bracket (11 features)", "Timeline mounts: none".
  QString m_loggedMounts;
  // The features of mounts out of date as last logged (mitcad#4374);
  // nothing is logged while there are none.
  QString m_loggedStaleMounts = QStringLiteral("Timeline holes out of date: none");
  // setMountCellPicks (mitcad#4606).
  std::function<bool(const QString&)> m_mountCellPicks;
  TimelineStrip* m_strip = nullptr;
  QScrollArea* m_scroll = nullptr;
  QLineEdit* m_editor = nullptr;
  QString m_editing; // the feature being renamed
  QString m_loggedEditor; // placeEditor's last log line
  QString m_logged;
  QString m_filter; // empty: all components; kActiveFilter, a component's uid or bodyFilter()
  bool m_subcomponents = true;
  // A body's filter (mitcad#3834): the steps it shows, the component the
  // body ends in, and its name for the filter's label.
  QSet<QString> m_bodySteps;
  QString m_bodyComponent;
  QString m_bodyName;
  int m_featureCount = 0; // the timeline's features
  int m_hiddenCount = 0;  // of them, the ones the filter hides
  QToolButton* m_filterButton = nullptr;
  QLabel* m_filterScope = nullptr; // what the filter shows, while it hides features
  QString m_loggedFilter;
  // The search (mitcad#179).
  QToolButton* m_searchButton = nullptr;
  QWidget* m_searchBar = nullptr; // the field, the count and the step buttons
  QLineEdit* m_searchField = nullptr;
  QLabel* m_searchCount = nullptr;
  QToolButton* m_searchPrevious = nullptr;
  QToolButton* m_searchNext = nullptr;
  QPointer<QTreeWidget> m_searchList; // over the window (its child), made when first shown
  QStringList m_matches;     // in timeline order
  int m_match = -1;          // the match stepped to
  bool m_externalSearch = false; // Native presentation owns focus, results and scrolling.
  bool m_searching = false;  // the field has a text
  int m_savedScroll = 0;     // when the search began
  double m_wheelRemainder = 0; // part of a wheel step not scrolled yet, in pixels
  QStringList m_savedSelection;
  QString m_searchSelected;  // the match last selected by a step
  QString m_loggedSearch;
  QString m_loggedResults;
  // The History list (mitcad#2427): the presentation, the layouts the
  // widget's parts move between, the list.
  Presentation m_presentation = Presentation::Strip;
  QVBoxLayout* m_outer = nullptr;   // the bar's row, the search's row (List), the list
  QHBoxLayout* m_barRow = nullptr;  // the buttons, the search (Strip) and the strip
  TimelineHistoryList* m_list = nullptr;
  // The slow second click (mitcad#4576): its timer and the feature it
  // renames (empty: none waits).
  QTimer* m_slowRenameTimer = nullptr;
  QString m_slowRename;
  // The History list's place held after a click on a row (mitcad#7652).
  QTimer* m_listHoldTimer = nullptr;
  void holdListForSecondClick();
  // That hold goes on past the double-click's time while the pointer is on
  // the buttons over the list (W-842): the column laid out just then moved
  // the button away under the pointer, and the press selected a row of the
  // Browser. This timer runs meanwhile and ends it once the pointer is on none
  // of them any more; the pointer gone from the timeline or back on the rows
  // ends it at once.
  QTimer* m_listButtonsTimer = nullptr;
  bool pointerOnListButtons() const;
  void endHoldForButtons();
  // The follow (mitcad#4538): the cause of the one asked for and not done
  // yet (empty: none), and Undo's, Redo's or a playback button's while it
  // moves the marker and refreshes.
  QString m_followCause;
  QString m_markerMoveCause;

  // A sketch's work steps above the timeline (mitcad#5214): whether item i
  // is a 2D sketch's own cell (not a folded group's or a mount's), the
  // selection told when it changed (selectedFeaturesChanged), the refusal
  // of the gestures that change something while read-only, the edited
  // sketch and the selection last told.
  bool itemIsStepsSketch(int i) const;
  void noteSelection();
  bool readOnlyEvent(QObject* watched, QEvent* event);
  QString m_editedFeature;
  bool m_readOnly = false;
  QStringList m_noticedSelection;
  // The pointer resting on a 2D sketch's cell or row: sketchStepsRequested
  // once it has rested there for a tooltip's wait, whether or not the
  // window is active (Qt's tooltip event comes only in an active window);
  // an empty uid when the pointer is on anything else.
  void restOnSketch(const QString& uid);
  QTimer* m_sketchRest = nullptr;
  QString m_sketchRestUid;
};

} // namespace mitcad
