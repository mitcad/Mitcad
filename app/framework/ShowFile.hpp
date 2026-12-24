// SPDX-License-Identifier: MIT
// A file shown in the system's file manager: Explorer, Finder, or the
// desktop's (Connect AI Assistant's extension; the Zip of Send to a
// manufacturing service, mitcad#2043).
#pragma once

#include <QString>

namespace mitcad {

// Shows the file in the file manager, selected where the system can; else
// its folder. With MITCAD_TEST_LOG_URLS set (the UI tests) it only logs
// "Show file (test, not opened): <path>", as openExternalUrl does.
void showFileInManager(const QString& path);

} // namespace mitcad
