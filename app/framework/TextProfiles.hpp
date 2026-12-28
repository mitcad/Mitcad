// SPDX-License-Identifier: MIT
#pragma once

#include <functional>

#include <QString>
#include <QStringList>
#include <QVector>

#include "Selection.hpp"

namespace mitcad {

class CommandContext;

// A sketch text in a profile input (mitcad#7368): every letter of a text is
// the text, one entry `r{t<n>}` (isWholeTextProfile, mitcad#4339) that
// follows the text as its parameter changes, however the letters came into
// the input: by the command's start, a whole sketch, a frame or click by
// click. A part of a text stays the letters picked.

// The regions of a sketch text as it lays out now (the model's `profiles`
// query with `texts`): the strokes of its letters, also in pieces that
// other curves cut, and the openings in them (the inside of an O).
struct TextProfile {
  QString text; // "t5"
  QStringList ink;
  QStringList openings;
  bool unused = true; // no feature takes one of its letters
};

// Whether a region's key names a curve of a letter: what a sketch with a
// text has at least one region of, so that no other sketch is asked for
// its texts.
bool namesLetter(const QString& region);

// The texts of `sketch` that have letters; a QR code is none.
QVector<TextProfile> textProfilesOf(const QString& sketch, const CommandContext& context);
using TextProfilesOf = std::function<QVector<TextProfile>(const QString& sketch)>;

// The regions a profile means now, by the model's `profile` query: asked
// once per item while the resolver lives (a pick, a start), as the model
// does not change in between.
ItemResolver profileResolver(const CommandContext& context);

// The text `text` ("t5") of `sketch` as one profile.
SelectionItem textProfileItem(const QString& sketch, const QString& text, const QString& occurrence = QString());

// `after`, with each text whose letters it holds completely as one entry,
// in the place of the first of them: per sketch and occurrence, and only a
// text that a profile not in `before` is a letter of, so that letters a
// saved feature holds stay as they are. Openings picked and every other
// entry stay.
Selection withWholeTexts(const Selection& before, const Selection& after, const ItemResolver& resolve,
                         const TextProfilesOf& texts);
Selection withWholeTexts(const Selection& before, const Selection& after, const CommandContext& context);

// The items a frame took, without the openings of the texts it took
// letters of: a frame around a text leaves the inside of an O open. An
// opening framed alone stays.
Selection withoutFramedOpenings(const Selection& framed, const ItemResolver& resolve, const TextProfilesOf& texts);

// Each whole text of `items` as its letters, for an input that takes one
// region per entry (a new sheet's Face).
Selection withLettersOfTexts(const Selection& items, const CommandContext& context);

} // namespace mitcad
