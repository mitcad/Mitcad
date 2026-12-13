// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QPointer>
#include <QRect>
#include <QString>
#include <QStringList>
#include <QTimer>
#include <QVector>

#include "../framework/GlassCard.hpp"

class QEnterEvent;
class QEvent;
class QHideEvent;
class QKeyEvent;
class QListWidget;

namespace mitcad {

// The list of what a Build mount contains (mitcad#4578), above the
// timeline's mount cell while the pointer rests on it: the mount's title
// ("Mount Bracket"), then a row per item in words, its icon before it:
// the joint that places the component, its points, its holes, the
// component itself with its mount setup frames and, for a copy the mount
// made, the copy's own features, and its screws, washers and nuts. Each
// row starts with the colour mark of the component it belongs to (the
// timeline's component colour, none for the root's), so that a row in the
// mounted component reads apart from one in the profile. The pointer on a row
// asks for that item to be marked in the view (Actions::hover, with no
// row: the mark ends); a click on a row asks to edit it (Actions::edit).
// The card closes when the pointer has left both the cell and the card,
// on Esc, and when a row is clicked.
//
// It is a card of the tool cards' template (docs/ui-conventions.md, 14.
// Cards; GlassCard): the cards' material, radius and shadow, the title as
// the card's header, the content's margins, a command panel's width, and
// the rows as the Browser card's (the row under the pointer in HoverFill).
// A widget over the window the cell is in (the design window, or the
// Timeline's own window or a floating dock), a window of its own with the
// native glass as the other cards (glassActive()).
//
// Logged for UI tests: `Mount list shown for Mount Bracket: Joint: Joint 3,
// Point: Point 1, …`, `Mount list marks for Mount Bracket: Joint: Joint 3
// root, Point: Point 1 #4e79a7, …` (each row's mark: its colour, `root` or
// `none` while None is chosen in Component colors), `Mount list row Point 1
// hovered`, `Mount list row Point 1 clicked`, `Mount list closed`.
class MountCard : public GlassCard {
  Q_OBJECT

public:
  // A row of the list: its text, its icon's name, and what it is about.
  struct Row {
    // Setup: a mount setup frame of the component; ComponentFeature: a
    // feature of a copy the mount made (mitcad#4578). Neither is the
    // mount's own: they are edited directly.
    enum class Kind { Joint, Point, Hole, Component, Hardware, Setup, ComponentFeature };
    Kind kind = Kind::Joint;
    QString text;
    QString icon;
    // A feature's uid (Joint, Point, Hole; Hardware: its derived part),
    // or the component's (Component).
    QString uid;
    // The features the row marks in the view while the pointer is on it
    // (Hardware: its derived part and its joint).
    QStringList features;
    // The component's occurrence path (Component, Hardware), for the
    // bodies' preview.
    QString occurrence;
    // The mount the row is of: the mounted component's uid and name, and
    // its joint (the cell's feature).
    QString mount;
    QString mountName;
    QString mountJoint;
    // The colour of the component the row belongs to: its index into the
    // component palette (ComponentColors.hpp), -1 for none (the root's).
    int colour = -1;
  };
  struct Actions {
    std::function<void(const Row*)> hover; // nullptr: the mark ends
    std::function<void(const Row&)> edit;
  };

  // `window`: the design window, where the card is unless the cell is in
  // another window.
  MountCard(Actions actions, QWidget* window);

  // Shows the list of the mount `title` above `anchor` (the cell, in
  // global coordinates). `joint` names the mount (its joint's uid).
  void showFor(const QString& joint, const QString& title, QVector<Row> rows, const QRect& anchor);
  QString joint() const { return m_joint; }
  // The pointer left the cell: the card closes unless the pointer goes on
  // into it.
  void cellLeft();
  void dismiss();

protected:
  bool eventFilter(QObject* watched, QEvent* event) override;
  void enterEvent(QEnterEvent* event) override;
  void leaveEvent(QEvent* event) override;
  void keyPressEvent(QKeyEvent* event) override;
  void hideEvent(QHideEvent* event) override;

private:
  void hoverRow(int row);
  // The window the cell at `anchor` is in (its widget under the anchor's
  // middle), the design window when that is where it is or none is found.
  QWidget* hostFor(const QRect& anchor) const;
  // The card made a part of `host` (a no-op when it is already).
  void placeIn(QWidget* host);

  Actions m_actions;
  QPointer<QWidget> m_window;
  QString m_joint;
  QVector<Row> m_rows;
  QListWidget* m_list = nullptr;
  // Closes the card a moment after the pointer left the cell or the card,
  // unless it came into the card (or back onto the cell) meanwhile.
  QTimer m_closing;
  int m_hovered = -1;
};

} // namespace mitcad
