// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

class QJsonObject;
class QWidget;

namespace mitcad {

class DocumentHost;

// Discard History (mitcad#3720, `discard_history` in
// core/model-api/src/reference/core.md): a component's bodies as its timeline
// leaves them kept as bodies of a base feature, and the features that made
// them removed, in one undo step. Offered on the root's and each
// component's row in the browser and in a feature's timeline menu (for the
// feature's component).

// The menu entry's text.
QString discardHistoryText();

// What the plan (the `discard_history` query's answer) says is lost and
// left alone, in words with the counts' plural forms: what goes, the work
// lost with it (suppressed features and those after the timeline marker),
// what becomes of the bodies, and what is left alone. Never names or ids.
QString discardHistoryLostText(const QJsonObject& plan);

// Asks first, listing in words what is lost, with the Flatten option and
// its One body per component choice; Cancel changes nothing. The model's
// check runs before the question: a component it refuses (a linked or
// library one) is not asked about, its reason shown in the status bar.
// `component` is the component's uid; empty or C0: the design's root.
void discardHistory(DocumentHost& host, QWidget* parent, const QString& component);

} // namespace mitcad
