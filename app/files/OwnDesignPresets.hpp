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

#include "NewDesignPreset.hpp"
#include "mitcad_bridge/lib.h"

namespace mitcad {


// Hands the saved own presets to the model (the application's start).
void applyOwnDesignPresets();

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
