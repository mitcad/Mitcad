// SPDX-License-Identifier: MIT
#include "SelectionCardFields.hpp"

#include <QSettings>

namespace mitcad {

namespace {

// The fields by their keys' names, in SelectionCardFields' order.
struct FieldKey {
  const char* name;
  bool SelectionCardFields::*field;
};

const FieldKey kFieldKeys[] = {
    {"component", &SelectionCardFields::component}, {"body", &SelectionCardFields::body},
    {"area", &SelectionCardFields::area},           {"volume", &SelectionCardFields::volume},
    {"mass", &SelectionCardFields::mass},           {"material", &SelectionCardFields::material},
    {"totals", &SelectionCardFields::totals},
};

} // namespace

QString SelectionCardFields::describe() const {
  QStringList shown;
  for (const FieldKey& key : kFieldKeys) {
    if (this->*key.field) {
      shown << QLatin1String(key.name);
    }
  }
  return shown.isEmpty() ? QStringLiteral("none") : shown.join(QLatin1Char(' '));
}

QString selectionCardFieldsGroup() { return QStringLiteral("view/selectionCard/"); }

QStringList selectionCardFieldKeys() {
  QStringList keys;
  for (const FieldKey& key : kFieldKeys) {
    keys << selectionCardFieldsGroup() + QLatin1String(key.name);
  }
  return keys;
}

SelectionCardFields savedSelectionCardFields() {
  const QSettings settings;
  SelectionCardFields fields;
  for (const FieldKey& key : kFieldKeys) {
    const QString stored = selectionCardFieldsGroup() + QLatin1String(key.name);
    fields.*key.field = settings.value(stored, fields.*key.field).toBool();
  }
  return fields;
}

bool saveSelectionCardFields(const SelectionCardFields& fields) {
  if (savedSelectionCardFields() == fields) {
    return false;
  }
  {
    QSettings settings;
    for (const FieldKey& key : kFieldKeys) {
      settings.setValue(selectionCardFieldsGroup() + QLatin1String(key.name), fields.*key.field);
    }
  }
  emit SelectionCardFieldsNotifier::instance().selectionCardFieldsChanged();
  return true;
}

SelectionCardFieldsNotifier& SelectionCardFieldsNotifier::instance() {
  static SelectionCardFieldsNotifier notifier;
  return notifier;
}

} // namespace mitcad
