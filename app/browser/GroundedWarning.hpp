// SPDX-License-Identifier: MIT
#pragma once
// Warn when no component is grounded (mitcad#6027, GitHub mitcad/Mitcad#1858;
// app/COMMANDS.md "Warn when no component is grounded"): Preferences ›
// Assembly's check box, off by default, and the rule MainWindow applies
// when a design has opened. With it on, a design whose root places at
// least one occurrence, none of them grounded, gets a warning in the
// message band: a drag can then move every component. A design without
// occurrences (bodies in the root only) and a new untitled design get
// none. The rule reads the snapshot the open already made.
#include <QString>
#include <QVector>

#include "DocumentSnapshot.hpp"

namespace mitcad {

// The saved check box (setting "assembly/warnNoGroundedComponent"), false
// when never saved.
bool warnNoGroundedComponent();
// Saves it; whether the saved value changed.
bool setWarnNoGroundedComponent(bool on);

// Whether `occurrences` (those the root places, DocumentSnapshot's
// `occurrences`) asks for the warning: at least one, none grounded.
bool lacksGroundedComponent(const QVector<DocumentSnapshot::Occurrence>& occurrences);

// The message band's warning.
QString noGroundedComponentMessage();

} // namespace mitcad
