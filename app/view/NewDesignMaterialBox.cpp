// SPDX-License-Identifier: MIT
#include "NewDesignMaterialBox.hpp"

#include <algorithm>

#include <QIcon>
#include <QJsonObject>
#include <QObject>
#include <QPixmap>
#include <QSignalBlocker>
#include <QtLogging>

#include "../files/NewDesignMaterial.hpp"
#include "../framework/AppSettings.hpp"
#include "../framework/Appearances.hpp"
#include "../print/PrintItemsHost.hpp"

namespace mitcad {

QVector<LibraryItem> newDesignMaterials(const QVector<LibraryItem>& items, const QString& saved) {
  QVector<LibraryItem> listed;
  for (const QString& place : {QStringLiteral("mitcad"), QStringLiteral("user")}) {
    for (const LibraryItem& item : items) {
      if (item.place == place && (!item.hidden || item.key() == saved)) {
        listed.append(item);
      }
    }
  }
  // Steel, the default, first; the others in the lists' order.
  std::stable_partition(listed.begin(), listed.end(),
                        [](const LibraryItem& item) { return item.key() == GeneralSettings::steelMaterial(); });
  return listed;
}

NewDesignMaterialBox::NewDesignMaterialBox(QWidget* parent) : PickerComboBox(QObject::tr("Default Material"), parent) {
  setObjectName(QStringLiteral("newDesignMaterial"));
  const QString saved = savedNewDesignMaterial();
  addItem(saved == GeneralSettings::steelMaterial()
              ? shownMaterialName(QStringLiteral("steel"), QStringLiteral("Steel"))
              : QObject::tr("Reading materials…"),
          saved);
  // As the managers without a design read their items (mitcad#1018).
  const QJsonObject request{{QStringLiteral("query"), QStringLiteral("library_items")},
                            {QStringLiteral("kind"), QStringLiteral("material")},
                            {QStringLiteral("by_place"), true}};
  readAhead(this, {request}, [this](const QueryAnswers& answers, qint64) {
    LibraryItemsHost libraries;
    libraries.setAnswers(answers);
    list(queryPlaceItems(libraries.model(), QStringLiteral("material"), QString()));
  });
}

void NewDesignMaterialBox::showSaved(const QString& key) {
  if (const int row = findData(key); row >= 0) {
    const QSignalBlocker blocker(this);
    setCurrentIndex(row);
  }
}

void NewDesignMaterialBox::list(const QVector<LibraryItem>& items) {
  const QString shown = chosen();
  const QVector<LibraryItem> listed = newDesignMaterials(items, shown);
  if (listed.isEmpty()) {
    return; // nothing could be read: the saved one stays
  }
  bool lost = false;
  {
    const QSignalBlocker blocker(this);
    clear();
    QVector<ChoicePickerRow> rows;
    for (const LibraryItem& item : listed) {
      const QString name = item.shownName();
      addItem(QIcon(QPixmap::fromImage(materialSwatch(item.displayColor))), name, item.key());
      // Built-in ones by their stored names too (mitcad#1689).
      rows.append(ChoicePickerRow{item.key(), placeName(item.place), name, QString(),
                                  name == item.name ? QString() : item.name});
    }
    setRows(rows);
    int row = findData(shown);
    if (row < 0) {
      // Deleted from My library: Steel, the setting too, said once.
      lost = true;
      row = findData(newDesignMaterialKey());
    }
    setCurrentIndex(std::max(0, row));
  }
  qDebug().noquote() << QStringLiteral("Preferences: default material lists %1 materials, %2 chosen")
                            .arg(count())
                            .arg(currentText());
  if (lost) {
    emit NewDesignMaterialNotifier::instance().changed();
  }
}

} // namespace mitcad
