// SPDX-License-Identifier: MIT
#include "RowDetails.hpp"

#include <algorithm>

#include <QJsonValue>
#include <QStringList>

namespace mitcad {
namespace {

QString text(const QJsonObject& object, const char* key) { return object.value(QLatin1String(key)).toString(); }

bool same(const QString& a, const QString& b) { return a.trimmed().compare(b.trimmed(), Qt::CaseInsensitive) == 0; }

// Whether the row has `number` as its part number or an article's.
bool hasNumber(const QJsonObject& row, const QString& number) {
  if (same(text(row, "part_number"), number)) {
    return true;
  }
  const QJsonArray articles = row.value(QStringLiteral("supplier_parts")).toArray();
  return std::any_of(articles.begin(), articles.end(), [&number](const QJsonValue& article) {
    return same(text(article.toObject(), "part_number"), number);
  });
}

// Whether the row is named by `word`: its name, one of its options' values,
// or a word of its designation.
bool hasWord(const QJsonObject& row, const QString& word) {
  if (same(text(row, "name"), word)) {
    return true;
  }
  const QJsonObject select = row.value(QStringLiteral("select")).toObject();
  if (std::any_of(select.begin(), select.end(), [&word](const QJsonValue& value) {
        return same(value.toString(), word);
      })) {
    return true;
  }
  const QStringList named = text(row, "designation").simplified().split(QLatin1Char(' '), Qt::SkipEmptyParts);
  return named.contains(word, Qt::CaseInsensitive);
}

} // namespace

RowDetails rowDetails(const JsonRunner& libraryRun, const RowDetailsRequest& request) {
  RowDetails out;
  const QString component = text(request.library, "component");
  QJsonObject asked{{QStringLiteral("cmd"), QStringLiteral("library_configure")},
                    {QStringLiteral("url"), text(request.library, "url")},
                    {QStringLiteral("id"), text(request.library, "id")},
                    {QStringLiteral("rev"), text(request.library, "rev")},
                    {QStringLiteral("component"), component}};
  if (request.values) {
    asked.insert(QStringLiteral("values"), *request.values);
  }
  out.supplier.suppliers = request.suppliers;
  if (request.row.isEmpty()) {
    // The user's own part numbers (mitcad#6168, My Part Numbers) of a
    // component that has no sizes; with options of its own, such as a
    // length, those of the values chosen.
    QJsonArray parts = request.component.value(QStringLiteral("supplier_parts")).toArray();
    const QJsonArray suppliers = request.component.value(QStringLiteral("suppliers")).toArray();
    const bool own = std::any_of(suppliers.begin(), suppliers.end(), [](const QJsonValue& supplier) {
      return supplier.toObject().value(QStringLiteral("own")).toBool();
    });
    if (own && parts.isEmpty() && request.values && libraryRun) {
      out.configured = libraryRun(asked);
      parts = out.configured.value(QStringLiteral("supplier_parts")).toArray();
    }
    out.supplier.row = component;
    out.supplier.title = request.name;
    out.supplier.parts = parts;
    if (!parts.isEmpty()) {
      out.log = QStringLiteral("component %1: supplier part numbers %2").arg(component, supplierPartsText(parts));
    }
    return out;
  }
  // The designation as the part would get it: the library's own answer,
  // with the standard of the Standard filter.
  asked.insert(QStringLiteral("config"), request.row);
  if (!request.standard.isEmpty()) {
    asked.insert(QStringLiteral("standard"), request.standard);
  }
  if (libraryRun) {
    out.configured = libraryRun(asked);
  }
  out.designation = text(out.configured, "designation");
  QJsonArray parts = out.configured.value(QStringLiteral("supplier_parts")).toArray();
  if (parts.isEmpty()) {
    parts = request.tableRow.value(QStringLiteral("supplier_parts")).toArray();
  }
  out.supplier.row = request.row;
  out.supplier.title = out.designation.isEmpty() ? request.row : out.designation;
  out.supplier.parts = parts;
  // A row's product page (mitcad#979): its own, else the component's.
  const QString page = text(request.tableRow, "supplier_url");
  out.supplier.productPage = page.isEmpty() ? text(request.component, "supplier_url") : page;
  const QString numbers = supplierPartsText(parts);
  out.log = QStringLiteral("row %1: designation %2; supplier part numbers %3")
                .arg(request.row, out.designation.isEmpty() ? QStringLiteral("-") : out.designation,
                     numbers.isEmpty() ? QStringLiteral("none") : numbers);
  return out;
}

QString rowOfSearch(const QJsonObject& table, const QString& search) {
  const QString wanted = search.simplified();
  const QJsonArray rows = table.value(QStringLiteral("rows")).toArray();
  if (wanted.isEmpty() || rows.size() < 2) {
    return {};
  }
  // The one row that passes, else empty; `any` whether one did.
  const auto only = [&rows](const auto& passes, bool& any) {
    QString found;
    int count = 0;
    for (const QJsonValue& value : rows) {
      const QJsonObject row = value.toObject();
      if (passes(row)) {
        found = text(row, "name");
        ++count;
      }
    }
    any = count > 0;
    return count == 1 ? found : QString();
  };
  bool any = false;
  const QString byNumber = only([&wanted](const QJsonObject& row) { return hasNumber(row, wanted); }, any);
  if (any) {
    return byNumber;
  }
  // The words that some row has: the others name the component.
  QStringList sizes;
  for (const QString& word : wanted.split(QLatin1Char(' '))) {
    if (std::any_of(rows.begin(), rows.end(),
                    [&word](const QJsonValue& value) { return hasWord(value.toObject(), word); })) {
      sizes << word;
    }
  }
  if (sizes.isEmpty()) {
    return {};
  }
  return only(
      [&sizes](const QJsonObject& row) {
        return std::all_of(sizes.begin(), sizes.end(), [&row](const QString& word) { return hasWord(row, word); });
      },
      any);
}

FoundRow startRowOfSearch(const QJsonObject& table, const QString& search, const QStringList& found) {
  if (const QString one = rowOfSearch(table, search); !one.isEmpty()) {
    return {one, {}};
  }
  const QJsonArray rows = table.value(QStringLiteral("rows")).toArray();
  QList<QJsonObject> named;
  QJsonObject standard = rows.isEmpty() ? QJsonObject() : rows.first().toObject();
  for (const QJsonValue& value : rows) {
    const QJsonObject row = value.toObject();
    if (found.contains(text(row, "name"))) {
      named << row;
    }
    if (text(row, "name") == text(table, "default")) {
      standard = row;
    }
  }
  if (named.isEmpty() || rows.size() < 2) {
    return {};
  }
  const QStringList options = tableOptions(table);
  if (named.size() == 1) {
    return {text(named.first(), "name"), {}};
  }
  // As much as can be as the component's default: "M5" of a screw whose
  // default is M4x20 starts at M5x20.
  const auto alike = [&options, &standard](const QJsonObject& row) {
    return std::count_if(options.cbegin(), options.cend(), [&](const QString& option) {
      return rowOptionText(row, option) == rowOptionText(standard, option);
    });
  };
  const auto best = std::max_element(named.cbegin(), named.cend(), [&alike](const QJsonObject& a, const QJsonObject& b) {
    return alike(a) < alike(b);
  });
  return {text(*best, "name"), options.value(0)};
}

QString starredRow(const QJsonObject& table, const QList<PartStar>& stars, const QString& library,
                   const QString& component) {
  const QJsonArray rows = table.value(QStringLiteral("rows")).toArray();
  QString found;
  for (const PartStar& star : stars) {
    if (star.library != library || star.component != component || star.row.isEmpty()) {
      continue;
    }
    const bool there = std::any_of(rows.begin(), rows.end(), [&star](const QJsonValue& value) {
      return text(value.toObject(), "name") == star.row;
    });
    if (!there) {
      continue;
    }
    if (!found.isEmpty() && found != star.row) {
      return {};
    }
    found = star.row;
  }
  return found;
}

} // namespace mitcad
