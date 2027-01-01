// SPDX-License-Identifier: MIT
#pragma once

// The part grid's filters (mitcad#7929; app/command-notes/library-search.md),
// shared by Insert from Library and the Build tab's component picker:
//
// - **Filters**, a button at the end of the search field with the number of
//   filters in use, opens a small panel under itself (a popup: Esc or a
//   press elsewhere closes it, never the window) with a labelled row for
//   each filter of the window, the check boxes and Show All. A change takes
//   effect at once and the panel stays open.
// - This widget, the row under the search: each filter in use as a chip with
//   its value and an ×, then how many components they hide in the group
//   shown with Show All, and the tiles' size at the right end. The row keeps
//   its height while no filter is in use and wraps where the window is
//   narrow.
//
// The fields are the caller's combo boxes and check boxes with their usual
// names; what a change of one does is the caller's too (changed). Plain Qt
// Widgets, so that the unit test part_grid_look lays it out.

#include <QList>
#include <QString>
#include <QStringList>
#include <QVariant>
#include <QWidget>

class QAbstractButton;
class QCheckBox;
class QComboBox;
class QFrame;
class QGridLayout;
class QHBoxLayout;
class QLabel;
class QPushButton;
class QShortcut;

namespace mitcad {

class PartFilters : public QWidget {
  Q_OBJECT

public:
  explicit PartFilters(QWidget* parent = nullptr);
  ~PartFilters() override;

  // Filters, for the search field's row ("partPickerFilters").
  QPushButton* button() const { return m_button; }
  // The panel's window ("partPickerFilterPanel").
  QFrame* panel() const { return m_panel; }

  // A filter with a list of choices; with the data `everything` chosen it
  // hides nothing. `label`'s access key reaches it in the open panel, and
  // from the window it opens the panel there while `fromWindow`.
  void addChoice(const QString& label, QComboBox* field, const QVariant& everything, bool fromWindow = true);
  // A check box that is a filter while it is on.
  void addSwitch(QCheckBox* field);
  // A check box that adds components rather than hides them: no chip, not in
  // the number, and Show All leaves it.
  void addOption(QCheckBox* field);
  // Whether the window has the filter now (a row nobody needs is left out).
  void setOffered(const QWidget* field, bool offered);
  bool offered(const QWidget* field) const;
  // Its access key no longer opens the panel from the window, whose own
  // control has the key.
  void dropWindowKey(const QWidget* field);
  // Whether the filter is in use: offered and not on everything.
  bool inUse(const QWidget* field) const;
  int countInUse() const;
  // The values of those in use, in the panel's order, as their chips say.
  QStringList valuesInUse() const;
  // The chips and the number again, after a field changed without a signal.
  void follow();
  // What the filters hide in the group shown; 0 takes the text and Show All
  // away.
  void setHiddenCount(int hidden);
  // Whether the empty list has the button Show All now: the row's is away
  // meanwhile, as both have the same key.
  void setListShowsAll(bool shows);
  // The label, with its key, and the tooltip of Show All, the same in the
  // panel, in the row and in an empty list (EmptyListNote).
  static QString showAllLabel();
  static QString showAllTip();
  // The widget at the row's right end (the tiles' size).
  void setTrailing(QWidget* widget);

  // The panel under the button, the keyboard on `field` (null: its first row).
  void open(QWidget* field = nullptr);
  // Every filter offered on everything (Show All): changed once, with
  // all of them.
  void clearAll();

signals:
  // The user changed these filters: one, or all with Show All.
  void changed(const QList<QWidget*>& fields);
  // Show All took itself away: the keyboard goes on elsewhere.
  void showAllPressed();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void showEvent(QShowEvent* event) override;

private:
  enum class Kind { Choice, Switch, Option };
  struct Filter {
    QWidget* field = nullptr;
    Kind kind = Kind::Choice;
    QVariant everything;
    QLabel* label = nullptr;    // a choice's
    QShortcut* key = nullptr;   // from the window
    QWidget* chip = nullptr;    // none of an option
    QAbstractButton* value = nullptr;
    QAbstractButton* remove = nullptr;
    bool offered = true;
    bool fromWindow = true;
  };
  Filter* find(const QWidget* field);
  const Filter* find(const QWidget* field) const;
  static bool isSet(const Filter& filter);
  static QString valueOf(const Filter& filter);
  static void setEverything(Filter& filter);
  void add(Filter filter, const QString& text);
  void clearOne(QWidget* field);
  void placePanel();
  void followKeys();

  QPushButton* m_button = nullptr;
  QFrame* m_panel = nullptr;
  QGridLayout* m_rows = nullptr;
  QHBoxLayout* m_line = nullptr;
  QWidget* m_chips = nullptr;
  QLabel* m_hidden = nullptr;
  QAbstractButton* m_showAll = nullptr;
  QList<Filter> m_filters;
  QWidget* m_trailing = nullptr;
  bool m_clearing = false;
  bool m_listShowsAll = false; // the empty list has Show All
  bool m_open = false;    // the panel is
  bool m_ordered = false; // the tab order is made
};

} // namespace mitcad
