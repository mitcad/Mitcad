// SPDX-License-Identifier: MIT
#pragma once

// The text of a chat row of the user's own (mitcad#3312, mitcad#3552,
// mitcad#4958): the message, then the line on the pictures that went with it
// (the history keeps how many, not the pictures) after an empty line, then
// its delivery state (Sent, Delivery uncertain, Correction accepted) on a
// line of its own. Plain Qt Core, read by the unit test chat_row_text.

#include <QString>

namespace mitcad::agent {

// `delivery` is the entry's "delivery" value ("sent", "uncertain",
// "accepted" or empty). The texts are translated in the chat panel's context.
QString userRowText(const QString& text, int pictures, const QString& delivery);

} // namespace mitcad::agent
