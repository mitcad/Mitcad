// SPDX-License-Identifier: MIT
// Where Insert from Library's attribution says a library comes from
// (mitcad#5612): plain Qt Core, read by the unit test library_attribution.
#pragma once

#include <QString>

namespace mitcad {

// The address an attribution names: the library's homepage when its
// manifest has one, else the address it was got from when that is one on
// the web or a server (https, http, ssh, git, or git's user@host:path);
// empty for a folder on this computer (a path, or a file: address), which
// says nothing to whoever the design is shared with and shows the folders
// of the computer it was inserted on.
QString libraryAttributionAddress(const QString& homepage, const QString& url);

} // namespace mitcad
