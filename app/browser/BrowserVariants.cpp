// SPDX-License-Identifier: MIT
#include "BrowserVariants.hpp"

#include <QCoreApplication>
#include <QHash>
#include <QStringList>

namespace mitcad::browser_variants {

QString valuesText(const DocumentSnapshot::Component& component) {
  QStringList parts;
  for (const QPair<QString, QString>& value : component.perOccurrence) {
    if (!value.second.trimmed().isEmpty()) {
      parts << QStringLiteral("%1 = %2").arg(value.first, value.second);
    }
  }
  return parts.join(QStringLiteral(", "));
}

QString familyName(const DocumentSnapshot& snapshot, const DocumentSnapshot::Component& component) {
  if (component.variantsOf.isEmpty()) {
    return {};
  }
  return component.variantsName.isEmpty() ? snapshot.componentName(component.variantsOf) : component.variantsName;
}

QVector<int> familyNumbers(const DocumentSnapshot& snapshot, const QVector<DocumentSnapshot::Occurrence>& siblings) {
  QVector<int> numbers(siblings.size(), 0);
  QHash<QString, int> counts; // by family
  for (qsizetype i = 0; i < siblings.size(); ++i) {
    const DocumentSnapshot::Component* component = snapshot.component(siblings[i].component);
    if (component != nullptr && !component->variantsOf.isEmpty()) {
      numbers[i] = ++counts[component->variantsOf];
    }
  }
  return numbers;
}

namespace {

// Whether `name` is the one MitCad gives an occurrence of `component`: its
// name, a colon and a number.
bool givenName(const QString& name, const QString& component) {
  if (component.isEmpty() || name.size() <= component.size() + 1 || !name.startsWith(component) ||
      name.at(component.size()) != QLatin1Char(':')) {
    return false;
  }
  for (qsizetype i = component.size() + 1; i < name.size(); ++i) {
    if (!name.at(i).isDigit()) {
      return false;
    }
  }
  return true;
}

} // namespace

QString shownName(const DocumentSnapshot& snapshot, const DocumentSnapshot::Occurrence& occurrence, int number) {
  const DocumentSnapshot::Component* component = snapshot.component(occurrence.component);
  if (component == nullptr || number <= 0 || !givenName(occurrence.name, component->name)) {
    return occurrence.name;
  }
  const QString family = familyName(snapshot, *component);
  return family.isEmpty() ? occurrence.name : QStringLiteral("%1:%2").arg(family, QString::number(number));
}

QString shownName(const DocumentSnapshot& snapshot, const QString& path) {
  const QVector<DocumentSnapshot::Occurrence>* siblings = &snapshot.occurrences;
  const QStringList uids = path.split(QLatin1Char('/'), Qt::SkipEmptyParts);
  for (qsizetype depth = 0; depth < uids.size(); ++depth) {
    qsizetype found = -1;
    for (qsizetype i = 0; i < siblings->size(); ++i) {
      if ((*siblings)[i].uid == uids[depth]) {
        found = i;
        break;
      }
    }
    if (found < 0) {
      return {};
    }
    if (depth + 1 == uids.size()) {
      return shownName(snapshot, (*siblings)[found], familyNumbers(snapshot, *siblings).value(found));
    }
    siblings = &(*siblings)[found].children;
  }
  return {};
}

QString rowName(const DocumentSnapshot& snapshot, const DocumentSnapshot::Occurrence& occurrence, int number,
                bool underFamily) {
  const QString shown = shownName(snapshot, occurrence, number);
  return underFamily && shown != occurrence.name ? QStringLiteral(":%1").arg(number) : shown;
}

QString rowText(const DocumentSnapshot& snapshot, const DocumentSnapshot::Occurrence& occurrence, int number,
                bool underFamily) {
  const DocumentSnapshot::Component* component = snapshot.component(occurrence.component);
  QString values = component != nullptr ? valuesText(*component) : QString();
  // Under the family's row with one value of its own: the value alone
  // ("Shelf A"), its name in the tooltip.
  if (underFamily && component != nullptr) {
    QStringList own;
    for (const QPair<QString, QString>& value : component->perOccurrence) {
      if (!value.second.trimmed().isEmpty()) {
        own << value.second;
      }
    }
    if (own.size() == 1) {
      values = own.first();
    }
  }
  QString text = rowName(snapshot, occurrence, number, underFamily);
  if (!values.isEmpty()) {
    text += QStringLiteral(" %1 ").arg(QChar(0x2014)) + values; // after an em dash
  }
  if (component != nullptr && !component->milestone.isEmpty()) {
    text += QStringLiteral(" · ") + component->milestone;
  }
  return text;
}

QString familyRowText(const Entry& entry) {
  return QCoreApplication::translate("BrowserVariants", "%1 · %n", nullptr, static_cast<int>(entry.occurrences.size()))
      .arg(entry.name);
}

QVector<Entry> entries(const DocumentSnapshot& snapshot, const QVector<const DocumentSnapshot::Occurrence*>& group) {
  // The family of each occurrence's component, and how many of the group's
  // occurrences each family has.
  QVector<QString> families(group.size());
  QHash<QString, int> counts;
  for (qsizetype i = 0; i < group.size(); ++i) {
    const DocumentSnapshot::Component* component = snapshot.component(group[i]->component);
    if (component != nullptr && !component->variantsOf.isEmpty()) {
      families[i] = component->variantsOf;
      ++counts[component->variantsOf];
    }
  }
  QVector<Entry> out;
  QHash<QString, qsizetype> rows; // a family's entry in `out`
  for (qsizetype i = 0; i < group.size(); ++i) {
    const QString& family = families[i];
    if (family.isEmpty() || counts.value(family) < 2) {
      out.append(Entry{QString(), QString(), {static_cast<int>(i)}});
      continue;
    }
    if (const auto it = rows.constFind(family); it != rows.constEnd()) {
      out[it.value()].occurrences.append(static_cast<int>(i));
      continue;
    }
    const DocumentSnapshot::Component* component = snapshot.component(group[i]->component);
    const QString name =
        component != nullptr ? familyName(snapshot, *component) : snapshot.componentName(family);
    rows.insert(family, out.size());
    out.append(Entry{family, name, {static_cast<int>(i)}});
  }
  return out;
}

} // namespace mitcad::browser_variants
