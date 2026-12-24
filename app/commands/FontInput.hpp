// SPDX-License-Identifier: MIT
#pragma once

// The font chooser of a command panel (mitcad#473, mitcad#6177), shared by
// the sketch's Edit Text and the V-Carve's typed text: the bundled font, the
// installed ones and the font files of Preferences' folders, each with a
// preview, and File… beside them, which chooses any font file. Its value is
// a family, or a file's choice (`file:<path>`, sketch::fontFileChoice).

#include <functional>

#include <QString>

#include "../framework/Command.hpp"

namespace mitcad {

class DocumentHost;

namespace cmd {

// The family of the bundled font, which a text without a font is in.
QString defaultFontFamily();

// The chooser as input `id` of command `command` ("sketch.edit_text"),
// called `logName` in the log. `host` gives the window File… asks in and
// chooses the file through (DocumentHost::chooseInCommand). A new text is in
// the font `first`, the bundled Droid Sans when empty.
InputDef fontInput(const QString& command, const QString& logName, const QString& id,
                   std::function<DocumentHost*()> host, const QString& first = {});

// The chooser's value for a text saved in `family` or, when not empty, in
// the font file `file`: the file where it is now, which is where it was read
// or one of the same name in the font folders.
QString fontChoice(const QString& family, const QString& file);

} // namespace cmd
} // namespace mitcad
