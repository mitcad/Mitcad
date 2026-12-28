// SPDX-License-Identifier: MIT
// A setup's Stock Material in the panels (mitcad#7215, docs/cam.md "The
// stock's material"): the design's and the libraries' materials as the
// Material tool lists them, From Body first, and what the setup says of the
// one it has. Plain Qt Core, so that tests use it without a panel.
#pragma once

#include <QColor>
#include <QJsonArray>
#include <QJsonObject>
#include <QJsonValue>
#include <QString>
#include <QVector>

#include "../print/PrintLibrary.hpp"

namespace mitcad::cam {

// The picker's value of From Body. The others are a material's key
// ("<place>/<id>", LibraryItem::key), empty for Not Given, or the word of a
// cutting group: a made default of before, or a setup of before whose
// material another one of the design has taken the place of.
QString stockFromBody();

// A material the picker offers.
struct StockMaterial {
  QString value;   // its key
  QString id;      // the design's id of it, else its library's
  QString library; // base, user or project for one not in the design yet
  QString name;    // as shown
  QString heading; // where it lives
  QString group;   // what it cuts like; empty when that is not set
  QColor color;
};

// The materials of the `library_items` query in the picker's order
// (materialPickerRows, by place), without the built-in ones that are not
// machined (glass, water, resins). One of the user's own without cutting
// values is listed: the setup says so and offers to set them.
QVector<StockMaterial> stockMaterials(const QVector<LibraryItem>& items);
QJsonArray stockMaterialsJson(const QVector<StockMaterial>& materials);
QVector<StockMaterial> stockMaterialsOf(const QJsonArray& json);

// The same with the shop's list for the machine first, under its own
// heading: `cuttingData` is the `cam_cutting_data` answer, `router` for a
// machine whose rigidity is Router.
QVector<StockMaterial> shopMaterialsFirst(const QVector<StockMaterial>& materials, const QJsonObject& cuttingData,
                                          bool router);

// The picker's value of a setup's `stock_material`, and of a made default as
// the settings keep it (a cutting group's word from before as the material
// it means); empty for a default this design and the libraries do not have.
QString stockValue(const QJsonValue& given, const QVector<StockMaterial>& materials);
QString madeStockValue(const QString& made, const QVector<StockMaterial>& materials, const QJsonObject& cuttingData);

// A value as a command's `stock_material`; `library` gets the library the
// command names for one that is not in the design yet.
QJsonValue stockField(const QString& value, const QVector<StockMaterial>& materials, QString* library);

// What the setup's `stock_material_now` says: the material by its name, From
// Body as its option in the picker ("From Body (Aluminum)"), and the line
// under it ("Steel from Body1, cut as Steel 1040").
QString stockName(const QJsonObject& now);
QString fromBodyText(const QJsonObject& now);
QString stockLine(const QJsonObject& now);

} // namespace mitcad::cam
