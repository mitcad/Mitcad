// SPDX-License-Identifier: MIT
#pragma once

// The material new designs start with (mitcad#6570, app/COMMANDS.md
// "Default material for new designs"): Preferences › Design › Default
// material and the Materials manager's Use for New Designs, one setting
// (GeneralSettings::newDesignMaterial, a library item's key
// "<place>/<id>"). Plain Qt Core and the model's bridge, read by the unit
// test new_design_material.

#include <QJsonArray>
#include <QObject>
#include <QString>

namespace mitcad {

// Tells the windows that the setting changed: an untitled design nothing is
// made in yet starts again with it, and an open Materials manager marks it.
class NewDesignMaterialNotifier : public QObject {
  Q_OBJECT

public:
  static NewDesignMaterialNotifier& instance();

signals:
  void changed();
};

// Whether a material of `place` can be every design's default: a built-in
// one (`mitcad`) or one of My library (`user`); not a project's or a
// design's.
bool usableForNewDesigns(const QString& place);

// The setting as saved, whether its material is there or not.
QString savedNewDesignMaterial();

// Saves the setting; false when it was `key` already. Tells nobody
// (NewDesignMaterialNotifier): the caller does, once it has shown it.
bool saveNewDesignMaterial(const QString& key);

// The material the next new design starts with, for the model's
// new_design_document_with and a project's new_design. One that is not
// there any more (deleted from My library) or cannot be used: Steel from
// now on, the setting too, logged, and takeNewDesignMaterialNotice() has a
// message to show once.
QString newDesignMaterialKey();

// The message of a default material that was lost since the last call, empty
// when none was: shown once.
QString takeNewDesignMaterialNotice();

// The default material of a design's root as such a key, from the
// `materials` query: a library's copy by the item it came from, else the
// built-in's id; Steel without one.
QString rootMaterialKey(const QJsonArray& materials);

} // namespace mitcad
