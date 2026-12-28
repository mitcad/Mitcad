// SPDX-License-Identifier: MIT
#pragma once

#include <functional>
#include <optional>

#include <QColor>
#include <QString>

class QComboBox;
class QDialogButtonBox;
class QWidget;

namespace mitcad {

// "Slicer default" as a choice (mitcad#7111): in a design's copy of a
// library item ↺ goes back to the library's value, so clearing a setting is
// a choice of its own in the fields that cannot be emptied.

// The first entry of a drop-down of values, its data invalid; taken out
// again with `offered` false. The entry shown stays, and nothing is
// signalled.
void offerSlicerDefault(QComboBox* combo, bool offered);

// A button in a dialog's button box, which calls `chosen`.
void addSlicerDefaultButton(QDialogButtonBox* buttons, const std::function<void()>& chosen);

// The color picker with that button: the color chosen, an invalid one for
// Slicer default; nothing when it was cancelled.
std::optional<QColor> pickColorOrSlicerDefault(const QColor& initial, QWidget* parent, const QString& title);

} // namespace mitcad
