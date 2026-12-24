// SPDX-License-Identifier: MIT
#pragma once

// A combo whose choices come from the service and may be read again at any
// time, also while the user has its list open (the profiles of Preferences ›
// Sync, SyncPreferences.cpp): a list filled again under the pointer loses
// the row the user is about to click.

#include <functional>

#include <QList>
#include <QString>

class QComboBox;
class QObject;

namespace mitcad {

struct ListChoice {
  QString text;
  QString id; // the item's data

  bool operator==(const ListChoice& other) const { return text == other.text && id == other.id; }
};

// Fills the combo with the choices. A combo that has exactly these keeps its
// items and its current one; otherwise the caller sets the current one.
void setListChoices(QComboBox* box, const QList<ListChoice>& choices);

// The combo's list is open.
bool listOpen(const QComboBox* box);

// Runs `then` once, from the event loop, after the combo's open list has
// closed and its choice, if one was made, was handled. Not run when
// `context` is gone by then.
void whenListCloses(const QComboBox* box, QObject* context, std::function<void()> then);

} // namespace mitcad
