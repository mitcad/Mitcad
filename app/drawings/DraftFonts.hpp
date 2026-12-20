// SPDX-License-Identifier: MIT
// The fonts of 2D drafting's text styles (mitcad#4744, app/COMMANDS.md
// "2D drafting: texts, multileaders and tables"): a style's font, as its
// name or file, found among the font files of Preferences' Fonts folders
// (sketch/FontFiles.hpp) and the installed families, for the drafting
// tiles' texts (DraftingTiles.hpp). A shape font (.shx) is not resolved
// here: the model draws its texts' strokes (mitcad#4903).
// A drawing's shape font substitutions (mitcad#4903, app/COMMANDS.md "2D
// drafting: shape fonts and their substitution"): the user's font folders
// and font map given to the model (drafting_font_setup), and the model's
// drafting_fonts answer as one report: a status line warning with the
// count, its row in the message history opening Font Substitutions, one
// line per font (docs/ui-conventions.md "Messages and severity").
#pragma once

#include <optional>

#include <QFont>
#include <QJsonObject>
#include <QString>
#include <QStringList>

#include "../framework/MessageLog.hpp"

namespace mitcad::drawings {

// The font a style's font names: a font file (.ttf, .otf, .ttc, .woff,
// .woff2) where it is or of the same name in `folders`, else an installed
// family of its name (without case; a file's name without its suffix);
// none when neither is found or it is a shape font.
std::optional<QFont> draftingFontOf(const QString& font, const QStringList& folders);

// Sets the drafting tiles' resolver to draftingFontOf with Preferences'
// font folders; once per process.
void installDraftingFonts();

// The folders shape fonts are looked for in: `fonts` in the application's
// settings folder, then each folder of `MITCAD_DRAFTING_FONTS` (separated
// as PATH is).
QStringList draftFontFolders();

// The user's font map file: `MITCAD_DRAFTING_FONT_MAP` when it is set, else
// `drafting-fonts.txt` in the application's settings folder (a line
// `missing.shx;replacement.shx` each).
QString draftFontMapPath();

// The report of a drafting_fonts answer: the message (empty when no font
// is substituted or missing), its details and the log lines, one per font
// substituted or missing.
struct DraftFontReport {
  QString message;
  MessageDetails details;
  QStringList logLines;
};

DraftFontReport draftFontReport(const QJsonObject& answer);

} // namespace mitcad::drawings
