// SPDX-License-Identifier: MIT
#pragma once

#include <QString>

class QJsonObject;

namespace mitcad {

// A row's text in Recognize Threads (mitcad#5749, RecognizeThreads.hpp) for
// one thread of the `recognize_threads` query's answer: its size (or that
// one has to be chosen, or that none fits), its side, length and hand, and
// what keeps it from being converted. In words, without names or ids. Its
// lengths are written in the design's length unit `unit` ("mm", "in"), of
// `unitMillimetres` mm (mitcad#5978: CommandContext::lengthUnit and
// unitMillimetres); a designation keeps its own form (M6x1).
QString recognizedThreadText(const QJsonObject& thread, const QString& unit, double unitMillimetres);

// A length of a thread in the design's unit, as the rows write it: to about
// a hundredth of a millimetre, trailing zeros left out ("9.08 mm",
// "0.3575 in"), with a no-break space (U+00A0) before the unit, so that a
// size never breaks inside.
QString recognizedLengthText(double millimetres, const QString& unit, double unitMillimetres);

} // namespace mitcad
