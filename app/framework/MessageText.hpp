// SPDX-License-Identifier: MIT
#pragma once

#include <vector>

#include <QString>

#include "MessageLog.hpp"

namespace mitcad {

// A message as text of its own, whole whatever the width it shows in
// (mitcad#7827): what Copy Message, Copy All Messages, Copy File Path and
// an unfolded row of the message history have.

// The level's word and the message ("Warning: …"), then how often it came
// ("(×2)") and that its cause was put right, as its history row says them.
// Its own line breaks stay.
QString messageWholeText(const MessageEntry& entry);

// The messages one per line in their order, each after its time.
QString messagesText(const std::vector<MessageEntry>& entries);

// The time of day of a message, as its history row shows it.
QString messageTimeText(const MessageEntry& entry);

// The files a message is about (MessageEntry::files), one per line, in the
// system's own form; empty for none.
QString messageFilesText(const MessageEntry& entry);

} // namespace mitcad
