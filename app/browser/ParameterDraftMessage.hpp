// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

namespace mitcad {

// The Parameters window's message line after the empty row's draft is typed
// in again (mitcad#3049, GitHub mitcad/Mitcad#1070). `shown` is what the line
// says now, `draftLine` the line the draft's last refusal (or cancel) put
// there, empty when it put none. While the line still says the draft's own
// message, the message no longer describes the draft and goes (empty);
// anything else (another row's refusal, a newer message, a problem shown
// while the expression is typed) stays as it is.
QString messageAfterDraftEdit(const QString& shown, const QString& draftLine);

} // namespace mitcad
