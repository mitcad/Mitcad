// SPDX-License-Identifier: MIT
#pragma once

#include <optional>
#include <utility>

#include <QPoint>

#include "../framework/HeldRows.hpp"
#include "StartBrowser.hpp"

namespace mitcad::start {

// A project design's or other file's card, or a folder's row of the tree
// (mitcad#7844), dragged onto a folder of the Start page (mitcad#7379): the
// press, the drag once the pointer has moved far enough, and its one end.
// What is dragged is kept as data, never its card or row: they are made again
// whenever the projects are read. What the drop means is decided at the end,
// with the projects as they are then (movedPath).
//
// The cards wait in `rows` while one is held down or dragged. A dragged card
// gets no release of its own, so the drag's end, with or without a drop,
// lets the rows go: what was put off since the press is made then
// (mitcad#7542).
class CardDrag {
public:
  // `rows` lives as long as this.
  explicit CardDrag(HeldRows& rows) : m_rows(rows) {}
  // A press with the left button on a card that may be dragged.
  void press(const Card& card, const QPoint& at) {
    m_card = card;
    m_pressed = at;
    m_state = State::Pressed;
  }
  // The pointer moved with the button down; whether the card is dragged.
  bool move(const QPoint& at, int distance) {
    if (m_state == State::Pressed && (at - m_pressed).manhattanLength() >= distance) {
      m_state = State::Dragging;
    }
    return m_state == State::Dragging;
  }
  // The button went up: the design dragged, once; none for a click or after
  // a cancel.
  std::optional<Card> release() {
    const bool dragged = m_state == State::Dragging;
    m_state = State::Idle;
    if (dragged) {
      m_rows.letGo();
    }
    return dragged ? std::optional<Card>(std::exchange(m_card, Card())) : std::nullopt;
  }
  // Escape, another button, a dialog, the page hidden: nothing moves. The
  // press stays taken until the button goes up, so that it is no click.
  void cancel() {
    const bool dragged = m_state == State::Dragging;
    if (m_state != State::Idle) {
      m_state = dragged ? State::Canceled : State::Idle;
    }
    if (dragged) {
      m_rows.letGo();
    }
  }
  bool dragging() const { return m_state == State::Dragging; }
  // A press that may still become a drag.
  bool pressed() const { return m_state == State::Pressed; }
  // The button's events are the drag's, not the card's.
  bool taken() const { return m_state == State::Dragging || m_state == State::Canceled; }
  const Card& card() const { return m_card; }

private:
  enum class State { Idle, Pressed, Dragging, Canceled };
  HeldRows& m_rows;
  State m_state = State::Idle;
  Card m_card;
  QPoint m_pressed;
};

} // namespace mitcad::start
