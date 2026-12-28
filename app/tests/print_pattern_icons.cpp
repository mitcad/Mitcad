// SPDX-License-Identifier: MIT
// The print patterns' icons (mitcad#7112): every pattern of every pattern
// setting of the key table has a drawing of its own in app/icons, the same in
// every setting; Auto and Default have none. The settings and their patterns
// are read from the key table's source (core/print-keys/src/table.rs), so
// that a pattern added there without an icon fails here. A setting's
// drop-down shows the icons beside the names, keeps the names without one in
// line with the others, and dims the icon when it is read only.
#include "UnitTests.hpp"
#include "framework/Icons.hpp"
#include "print/PatternIcons.hpp"
#include "print/PrintKeys.hpp"
#include "print/SettingField.hpp"

#include <algorithm>
#include <cstdio>
#include <cstdlib>
#include <utility>

#include <QComboBox>
#include <QDir>
#include <QFile>
#include <QImage>
#include <QJsonArray>
#include <QJsonObject>
#include <QList>
#include <QRegularExpression>
#include <QString>
#include <QStringList>
#include <QStyleOptionComboBox>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "print_pattern_icons.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(expr) check((expr), #expr, __LINE__)

using namespace mitcad;

// The key table's choice settings as the `print_keys` query names them, read
// from its source: key!(<set>, "<key>", Kind::Choice(&[("<value>", "<name>"), ...
PrintKeyTable choiceKeys() {
  QFile file(QStringLiteral(":/print-keys/table.rs"));
  CHECK(file.open(QIODevice::ReadOnly));
  const QString source = QString::fromUtf8(file.readAll());
  static const QRegularExpression key(
      QStringLiteral("key!\\(\\s*\\w+,\\s*\"(\\w+)\",\\s*Kind::Choice\\(&\\[(.*?)\\]\\)"),
      QRegularExpression::DotMatchesEverythingOption);
  static const QRegularExpression choice(QStringLiteral("\\(\\s*\"([^\"]+)\",\\s*\"([^\"]+)\"\\s*\\)"));
  QJsonArray keys;
  QRegularExpressionMatchIterator matches = key.globalMatch(source);
  while (matches.hasNext()) {
    const QRegularExpressionMatch match = matches.next();
    QJsonArray choices;
    QRegularExpressionMatchIterator pairs = choice.globalMatch(match.captured(2));
    while (pairs.hasNext()) {
      const QRegularExpressionMatch pair = pairs.next();
      choices.append(
          QJsonObject{{QStringLiteral("value"), pair.captured(1)}, {QStringLiteral("name"), pair.captured(2)}});
    }
    keys.append(QJsonObject{{QStringLiteral("key"), match.captured(1)},
                            {QStringLiteral("set"), QStringLiteral("process")},
                            {QStringLiteral("name"), match.captured(1)},
                            {QStringLiteral("kind"), QStringLiteral("choice")},
                            {QStringLiteral("choices"), choices}});
  }
  // Every choice setting of the source was read.
  CHECK(keys.size() == source.count(QRegularExpression(QStringLiteral("\",\\s*Kind::Choice\\("))));
  return PrintKeyTable(QJsonObject{{QStringLiteral("keys"), keys}});
}

bool noPattern(const QString& value) {
  return value == QLatin1String("auto") || value == QLatin1String("default");
}

QImage render(const QString& name, IconBackdrop backdrop, int size) {
  return themeIcon(name, backdrop).pixmap(QSize(size, size), 1.0).toImage().convertToFormat(QImage::Format_ARGB32);
}

// How much of the square two drawings cover differently.
double difference(const QImage& a, const QImage& b) {
  int differs = 0;
  for (int y = 0; y < a.height(); ++y) {
    for (int x = 0; x < a.width(); ++x) {
      differs += std::abs(qAlpha(a.pixel(x, y)) - qAlpha(b.pixel(x, y))) >= 64 ? 1 : 0;
    }
  }
  return double(differs) / (a.width() * a.height());
}

// The style's options of the closed field.
class ShownCombo : public PatternComboBox {
public:
  using PatternComboBox::PatternComboBox;
  QStyleOptionComboBox shown() const {
    QStyleOptionComboBox option;
    initStyleOption(&option);
    return option;
  }
};

int maxAlpha(const QImage& image) {
  int most = 0;
  for (int y = 0; y < image.height(); ++y) {
    for (int x = 0; x < image.width(); ++x) {
      most = std::max(most, qAlpha(image.pixel(x, y)));
    }
  }
  return most;
}

} // namespace

int printPatternIconTests() {
  failures = 0;
  const PrintKeyTable table = choiceKeys();

  // The pattern settings are the app's (isPrintPatternKey), and the ten of
  // mitcad#7112 are among them.
  QStringList patternKeys;
  for (const PrintKey* key : table.keys(QStringLiteral("process"))) {
    if (isPrintPatternKey(key->key)) {
      patternKeys << key->key;
    }
  }
  for (const char* key :
       {"top_fill_pattern", "bottom_fill_pattern", "internal_solid_infill_pattern", "fill_pattern",
        "locked_skin_infill_pattern", "locked_skeleton_infill_pattern", "ironing_pattern", "support_ironing_pattern",
        "support_material_pattern", "support_material_interface_pattern"}) {
    if (!patternKeys.contains(QString::fromLatin1(key))) {
      std::fprintf(stderr, "%s is no pattern setting of the key table\n", key);
      CHECK(false);
    }
  }
  CHECK(!isPrintPatternKey(QStringLiteral("seam_position")));

  // Every pattern has its icon; Auto and Default have none.
  QStringList icons;
  for (const QString& name : std::as_const(patternKeys)) {
    const PrintKey* key = table.find(name);
    CHECK(key != nullptr && !key->choices.isEmpty());
    if (key == nullptr) {
      continue;
    }
    SettingField field(*key);
    auto* combo = field.findChild<QComboBox*>();
    CHECK(combo != nullptr && combo->count() >= key->choices.size());
    for (const auto& [value, plain] : key->choices) {
      const QString icon = printPatternIcon(value);
      if (noPattern(value)) {
        CHECK(icon.isEmpty());
      } else if (icon.isEmpty() || themeIcon(icon).isNull()) {
        std::fprintf(stderr, "%s: %s (%s) has no icon %s.svg: draw it in tools/make-pattern-icons.py\n",
                     qPrintable(name), qPrintable(plain), qPrintable(value), qPrintable(icon));
        CHECK(false);
      } else if (!icons.contains(icon)) {
        icons << icon;
      }
      // Its item in the setting's drop-down.
      const int item = combo != nullptr ? combo->findData(value) : -1;
      CHECK(item >= 0);
      if (item >= 0) {
        const bool drawn = maxAlpha(combo->itemIcon(item).pixmap(combo->iconSize()).toImage()) > 0;
        CHECK(!combo->itemIcon(item).isNull()); // an empty one keeps the name in line
        CHECK(drawn == !noPattern(value));
      }
    }
  }
  CHECK(icons.size() >= 35);
  // No drawing without its pattern.
  for (const QString& file :
       QDir(QStringLiteral(":/icons")).entryList({QStringLiteral("print-pattern-*.svg")}, QDir::Files)) {
    if (!icons.contains(file.chopped(4))) {
      std::fprintf(stderr, "%s is no pattern of the key table\n", qPrintable(file));
      CHECK(false);
    }
  }

  // Each differs from every other at the size shown, at 100 % and 200 %.
  for (const int size : {16, 32}) {
    for (const IconBackdrop backdrop : {IconBackdrop::Light, IconBackdrop::Dark}) {
      QList<QImage> drawings;
      for (const QString& icon : std::as_const(icons)) {
        drawings << render(icon, backdrop, size);
      }
      for (int i = 0; i < drawings.size(); ++i) {
        for (int j = 0; j < i; ++j) {
          const double differs = difference(drawings.at(i), drawings.at(j));
          if (differs < 0.06) {
            std::fprintf(stderr, "%s and %s at %d: only %.3f of the square differs\n", qPrintable(icons.at(i)),
                         qPrintable(icons.at(j)), size, differs);
            CHECK(false);
          }
        }
      }
    }
  }

  // The closed field: the chosen pattern's icon; unset, the placeholder in
  // line with the names (an empty icon of the same size).
  ShownCombo combo(QStringLiteral("fill_pattern"));
  combo.setPlaceholderText(QStringLiteral("Slicer default"));
  combo.addItem(QStringLiteral("Auto"), QStringLiteral("auto"));
  combo.addItem(QStringLiteral("Gyroid"), QStringLiteral("gyroid"));
  combo.addItem(QStringLiteral("Unknown"), QStringLiteral("a-pattern-mitcad-has-not"));
  combo.insertSeparator(combo.count());
  combo.setCurrentIndex(-1);
  CHECK(!combo.shown().currentIcon.isNull());
  CHECK(maxAlpha(combo.shown().currentIcon.pixmap(combo.iconSize()).toImage()) == 0);
  combo.setCurrentIndex(1);
  CHECK(maxAlpha(combo.shown().currentIcon.pixmap(combo.iconSize()).toImage()) > 128);
  combo.setCurrentIndex(2);
  CHECK(!combo.shown().currentIcon.isNull());
  CHECK(maxAlpha(combo.shown().currentIcon.pixmap(combo.iconSize()).toImage()) == 0);
  CHECK(combo.itemIcon(3).isNull()); // the line

  // Read only: the field disabled, and its icon dimmed.
  if (const PrintKey* key = table.find(QStringLiteral("fill_pattern")); key != nullptr) {
    SettingField field(*key);
    field.setValue(QStringLiteral("gyroid"));
    field.setReadOnly(true);
    const auto* shown = field.findChild<QComboBox*>();
    CHECK(shown != nullptr && !shown->isEnabled() && shown->currentText() == QStringLiteral("Gyroid"));
    if (shown != nullptr) {
      const QImage dimmed =
          shown->itemIcon(shown->currentIndex()).pixmap(shown->iconSize(), 1.0, QIcon::Disabled).toImage();
      const int alpha = maxAlpha(dimmed);
      CHECK(alpha > 0 && alpha <= qRound(kDisabledIconOpacity * 255) + 1);
    }
  }
  return failures;
}
MITCAD_UNIT_TEST(printPatternIconTests);
