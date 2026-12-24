// SPDX-License-Identifier: MIT
#pragma once

// Own design presets and a project's design policy with the model
// (mitcad#4973, files/NewDesignPreset.hpp for the presets themselves): the
// own presets handed to the model at start and after each change, checked
// by it before they are saved; a project's design policy read from its
// settings; and an open design given the policy of the project its file is
// in (after Save As and a change of Project Settings; opening a file does
// it in the model).

#include <QJsonObject>
#include <QList>
#include <QString>
#include <QStringList>

#include "NewDesignPreset.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {


// Hands the saved own presets to the model (the application's start, an
// import of preferences). A saved preset whose name a built-in preset has
// taken since (Drawing, Drawing Only: mitcad#5953) is kept as "<name>
// (own)": the list is saved so, Default design preset follows it, and the
// returned notices say it in words (each logged as "Own design preset
// renamed: …"), to be shown once, as information.
QStringList applyOwnDesignPresets();

// Checks `presets` with the model (names, settings), then saves them and
// hands them to the model. False with the reason in words, nothing changed,
// when they are refused.
bool storeOwnDesignPresets(const QList<OwnDesignPreset>& presets, QString* error);

// The design policy of the project in folder `root` (its project_settings);
// none when it has none or cannot be read.
ProjectDesignPolicy projectDesignPolicyAt(const QString& root);

// Gives `document` the design policy of the project the file `path` is in
// (none outside a project): the project_policy query's answer, an empty
// object when it fails.
QJsonObject useProjectPolicy(Document& document, const QString& path);

} // namespace mitcad
