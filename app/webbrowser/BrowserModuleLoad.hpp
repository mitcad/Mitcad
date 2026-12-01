// SPDX-License-Identifier: MIT
#pragma once

// Loading the web browser component's module (mitcad#1579) from the
// component's folder, with the libraries it links (CEF's) found beside it:
// on Windows the folder is the DLL directory while it loads (SetDllDirectory;
// a folder's own DLLs are otherwise not searched for a library's imports),
// elsewhere the module's own run path ($ORIGIN, @loader_path) finds them.

#include <QString>

#include "ComponentBrowserHost.hpp"
#include "TutorialPageRules.hpp"

class QLibrary;

namespace mitcad {

struct BrowserComponentInfo;

// The loaded module, never unloaded; null with the reason in `error`.
QLibrary* loadBrowserModuleFile(const QString& path, QString* error);

// The browsing profile's folder: cookies, sign-ins, cache
// (MITCAD_WEB_PROFILE_DIR for tests; MainWindowComponentWeb.cpp).
QString browserProfileFolder();
// The tutorial pane's entry of the component's module (mitcad#2012), loaded
// once as Component from Web loads it, and the folder of the component it
// came from; null with the reason in `error`. `tooOld` (when given) is set
// when the module loaded but keeps no tutorial rules or older ones, so that
// Tutorials can replace it (mitcad#2842); it is false for any other failure.
CreateTutorialPageFunction loadTutorialPageModule(const BrowserComponentInfo& component, QString* folder,
                                                  QString* error, bool* tooOld = nullptr);
// How the loaded module's browser keeps a page from the computer
// (mitcad#2679, TutorialPageRules.hpp), asked after loadTutorialPageModule;
// Unknown for a module without the entry point.
tutorialrules::BrowserIsolation loadedTutorialIsolation();

} // namespace mitcad
