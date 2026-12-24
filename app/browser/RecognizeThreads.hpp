// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

class QWidget;

namespace mitcad {

class DocumentHost;

// Recognize Threads (mitcad#5749, `recognize_threads` and `convert_threads`
// in core/model-api/src/reference/holes-machine-elements.md): the threads
// modelled as grooves in an imported body, listed with their sizes; the
// ones checked become cosmetic threads in one undo step. Offered on an
// imported body's row in the Browser.

// The menu entry's text.
QString recognizeThreadsText();

// Lists the body's threads in a dialog (each row's text:
// RecognizedThreadText.hpp, its lengths in the design's unit; each row
// logged as "Recognize Threads row 1: <text> (checked)"): a matched thread
// without problems starts checked, an ambiguous one takes a size from the
// Size list first, one without a size or with a problem cannot be checked.
// The current row's faces are selected in the view as its preview. Convert
// turns the checked ones into cosmetic threads in one undo step; Cancel
// changes nothing. A body without threads says so in the status line.
void recognizeThreads(DocumentHost& host, QWidget* parent, const QString& body, const QString& bodyName);

} // namespace mitcad
