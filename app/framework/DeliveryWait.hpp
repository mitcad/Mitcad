// SPDX-License-Identifier: MIT
#pragma once

// When a file or a link from outside (files/FileOpenFilter.hpp,
// cloud/CloudLinks.hpp) may go to a window (mitcad#6763). Its delivery runs
// from a timer, which also fires inside the event loop's turns of a long
// step (an open showing its design, BusyTurns.hpp) and of a job's wait: a
// second open started there met the first one's model.

#include <functional>

class QObject;

namespace mitcad {

// True when a delivery must wait now: a long step holds a BusyTurns::Scope,
// a modal dialog waits for an answer, or `busy` (none: never) says so.
// `again` then runs later on `context`, which asks again: after the
// outermost scope's end, else in a moment. One waiting call per context.
bool deliveryWaits(QObject* context, const std::function<bool()>& busy, std::function<void()> again);

} // namespace mitcad
