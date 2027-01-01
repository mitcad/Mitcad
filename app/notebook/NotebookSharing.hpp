// SPDX-License-Identifier: MIT
#pragma once

#include <QSettings>

namespace mitcad::agent {

// Preferences › AI Assistants › Share what I write with AI assistants
// (mitcad#8137), off unless the user turns it on: what they type or paste in
// MitCad on this computer is approved for the AI assistants as it is saved.
// This computer's own choice, never exported or synchronized, so that no
// file turns it on.
inline constexpr const char* kShareWhatIWriteKey = "ai/shareWhatIWrite";

inline bool sharesWhatIWrite() { return QSettings().value(QLatin1String(kShareWhatIWriteKey), false).toBool(); }
inline void saveSharesWhatIWrite(bool on) { QSettings().setValue(QLatin1String(kShareWhatIWriteKey), on); }

} // namespace mitcad::agent
