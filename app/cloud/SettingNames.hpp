// SPDX-License-Identifier: MIT
#pragma once

// The synced settings in words (mitcad#1959): their names, which the core's
// catalogue gives in English, in the interface's language, and their values
// as the preview of a settings profile shows them. Plain Qt Core and Gui.

#include <QJsonValue>
#include <QString>

namespace mitcad {

// A name of the core's catalogue ("Theme") in the interface's language.
QString settingName(const QString& name);

// A setting's value of the preview in words: On, Off, a number, a shortcut
// as the platform writes it, a stored choice as a word ("follow-view":
// "Follow view"), the message band's time as Preferences lists it, Default
// for none, and Custom for one that is no word (a list, a layout).
QString settingValueText(const QString& key, const QJsonValue& value);

} // namespace mitcad
