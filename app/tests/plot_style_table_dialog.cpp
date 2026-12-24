// SPDX-License-Identifier: MIT
// The Plot Style Table editor (mitcad#5328) without the model: a
// color-dependent table's styles listed by color with their swatches, a
// named table's by name; the chosen style's settings shown; each change one
// command on that style, none for the same value again; a typed value taken
// when another style is chosen and when the dialog closes; styles added,
// renamed and deleted in a named table only, never Normal; a refusal said
// in the message line with the table's value back in the field; and the
// styles above the settings in a narrow window. The model's side is tested
// in core/model-tests/api/src/drafting_plot_styles_5225_tests.rs.
#include "UnitTests.hpp"
#include "drawings/PlotStyleTableDialog.hpp"

#include <cstdio>

#include <QCheckBox>
#include <QComboBox>
#include <QCoreApplication>
#include <QJsonArray>
#include <QJsonObject>
#include <QLabel>
#include <QLineEdit>
#include <QList>
#include <QListWidget>
#include <QPushButton>
#include <QSpinBox>
#include <QSplitter>

namespace {

int failures = 0;

void check(bool condition, const char* expression, int line) {
  if (!condition) {
    std::fprintf(stderr, "plot_style_table_dialog.cpp:%d: check failed: %s\n", line, expression);
    ++failures;
  }
}

#define CHECK(condition) check((condition), #condition, __LINE__)

QJsonObject plainStyle(const QString& name) {
  return {{QStringLiteral("name"), name},
          {QStringLiteral("description"), QString()},
          {QStringLiteral("color"), QStringLiteral("object")},
          {QStringLiteral("dither"), true},
          {QStringLiteral("grayscale"), false},
          {QStringLiteral("pen"), 0},
          {QStringLiteral("virtual_pen"), 0},
          {QStringLiteral("screening"), 100},
          {QStringLiteral("linetype"), QStringLiteral("object")},
          {QStringLiteral("adaptive"), true},
          {QStringLiteral("lineweight"), QStringLiteral("object")},
          {QStringLiteral("line_end"), QStringLiteral("object")},
          {QStringLiteral("line_join"), QStringLiteral("object")},
          {QStringLiteral("fill"), QStringLiteral("object")}};
}

// A drawing's tables as the model answers them: MitCad's monochrome.ctb and
// the drawing's office.stb; the edits the dialog makes applied to them.
struct Drawing {
  QJsonObject color;
  QJsonObject named;
  QList<QJsonObject> asked;
  QString refusal;

  Drawing() {
    QJsonArray styles;
    for (int i = 1; i <= 255; ++i) {
      QJsonObject style = plainStyle(QStringLiteral("Color_%1").arg(i));
      style.insert(QStringLiteral("color"), QStringLiteral("#000000"));
      style.insert(QStringLiteral("index_rgb"), QStringLiteral("#ff0000"));
      styles.append(style);
    }
    color = {{QStringLiteral("name"), QStringLiteral("monochrome.ctb")},
             {QStringLiteral("kind"), QStringLiteral("color")},
             {QStringLiteral("description"), QString()},
             {QStringLiteral("styles"), styles}};
    QJsonObject thick = plainStyle(QStringLiteral("Thick"));
    thick.insert(QStringLiteral("lineweight"), 0.7);
    thick.insert(QStringLiteral("linetype"), 3);
    thick.insert(QStringLiteral("color"), QStringLiteral("#123456"));
    named = {{QStringLiteral("name"), QStringLiteral("office.stb")},
             {QStringLiteral("kind"), QStringLiteral("named")},
             {QStringLiteral("description"), QStringLiteral("Office pens")},
             {QStringLiteral("styles"), QJsonArray{plainStyle(QStringLiteral("Normal")), thick}}};
  }

  void apply(QJsonObject& table, const QJsonObject& edit) {
    QJsonArray styles = table.value(QStringLiteral("styles")).toArray();
    const auto position = [&styles](const QJsonValue& key) {
      if (key.isDouble()) {
        return key.toInt() - 1;
      }
      for (int i = 0; i < styles.size(); ++i) {
        if (styles.at(i).toObject().value(QStringLiteral("name")) == key) {
          return i;
        }
      }
      return -1;
    };
    if (edit.contains(QStringLiteral("description"))) {
      table.insert(QStringLiteral("description"), edit.value(QStringLiteral("description")));
    }
    for (const QJsonValue& name : edit.value(QStringLiteral("delete")).toArray()) {
      styles.removeAt(position(name));
    }
    for (const QJsonValue& value : edit.value(QStringLiteral("rename")).toArray()) {
      const int at = position(value.toObject().value(QStringLiteral("from")));
      QJsonObject style = styles.at(at).toObject();
      style.insert(QStringLiteral("name"), value.toObject().value(QStringLiteral("to")));
      styles.replace(at, style);
    }
    for (const QJsonValue& name : edit.value(QStringLiteral("add")).toArray()) {
      styles.append(plainStyle(name.toString()));
    }
    for (const QJsonValue& value : edit.value(QStringLiteral("styles")).toArray()) {
      const QJsonObject change = value.toObject();
      const int at = position(change.value(QStringLiteral("style")));
      QJsonObject style = styles.at(at).toObject();
      for (auto it = change.begin(); it != change.end(); ++it) {
        if (it.key() != QStringLiteral("style")) {
          style.insert(it.key(), it.value());
        }
      }
      styles.replace(at, style);
    }
    table.insert(QStringLiteral("styles"), styles);
  }

  mitcad::drawings::PlotStyleHost host() {
    mitcad::drawings::PlotStyleHost host;
    host.setup = [this](const QString& table) {
      QJsonArray tables;
      for (const QJsonObject& entry : {color, named}) {
        tables.append(QJsonObject{{QStringLiteral("name"), entry.value(QStringLiteral("name"))},
                                  {QStringLiteral("kind"), entry.value(QStringLiteral("kind"))},
                                  {QStringLiteral("builtin"), entry == color}});
      }
      QJsonObject answer{{QStringLiteral("tables"), tables}, {QStringLiteral("color_dependent"), true}};
      if (!table.isEmpty()) {
        answer.insert(QStringLiteral("table"), table == QStringLiteral("office.stb") ? named : color);
      }
      return answer;
    };
    host.run = [this](const QJsonObject& fields, QJsonObject*, QString* error) {
      asked << fields;
      if (!refusal.isEmpty()) {
        *error = refusal;
        return false;
      }
      apply(fields.value(QStringLiteral("table")).toString() == QStringLiteral("office.stb") ? named : color,
            fields.value(QStringLiteral("edit")).toObject());
      return true;
    };
    return host;
  }

  // The last command's change of one style.
  QJsonObject lastStyle() const {
    return asked.isEmpty() ? QJsonObject()
                           : asked.last()
                                 .value(QStringLiteral("edit"))
                                 .toObject()
                                 .value(QStringLiteral("styles"))
                                 .toArray()
                                 .at(0)
                                 .toObject();
  }
};

template <typename T>
T* find(const QWidget& dialog, const char* name) {
  T* found = dialog.findChild<T*>(QString::fromLatin1(name));
  if (found == nullptr) {
    std::fprintf(stderr, "plot_style_table_dialog.cpp: no %s\n", name);
    ++failures;
    return new T; // the checks after it fail, none crashes
  }
  return found;
}

// A choice made as a person makes it: shown and told of.
void choose(QComboBox* combo, const QString& text) {
  const int index = combo->findText(text);
  if (index < 0) {
    std::fprintf(stderr, "plot_style_table_dialog.cpp: no choice %s\n", qPrintable(text));
    ++failures;
    return;
  }
  combo->setCurrentIndex(index);
  emit combo->activated(index);
}

void colorTableTests() {
  Drawing drawing;
  mitcad::drawings::PlotStyleTableDialog dialog(drawing.host(), QStringLiteral("monochrome.ctb"));
  auto* styles = find<QListWidget>(dialog, "plotStyleList");
  CHECK(dialog.tableName() == QStringLiteral("monochrome.ctb"));
  CHECK(styles->count() == 255 && styles->currentRow() == 0);
  CHECK(styles->item(0)->text() == QStringLiteral("Color 1 (Red)"));
  CHECK(styles->item(8)->text() == QStringLiteral("Color 9"));
  CHECK(!styles->item(0)->icon().isNull());
  // One of MitCad's own: said; its styles are its colors.
  CHECK(!find<QLabel>(dialog, "plotStyleTableNote")->isHidden());
  CHECK(!find<QPushButton>(dialog, "plotStyleAdd")->isEnabled());
  CHECK(!find<QPushButton>(dialog, "plotStyleRename")->isEnabled());
  CHECK(!find<QPushButton>(dialog, "plotStyleDelete")->isEnabled());
  auto* color = find<QComboBox>(dialog, "plotStyleColor");
  CHECK(color->currentText() == QStringLiteral("Black"));

  // One command for a choice, on the color's own style; none when the same
  // is chosen again.
  choose(color, QStringLiteral("Blue"));
  CHECK(drawing.asked.size() == 1);
  CHECK(drawing.asked.last().value(QStringLiteral("table")).toString() == QStringLiteral("monochrome.ctb"));
  CHECK(drawing.lastStyle() == (QJsonObject{{QStringLiteral("style"), 1},
                                            {QStringLiteral("color"), QStringLiteral("#0000ff")}}));
  CHECK(color->currentText() == QStringLiteral("Blue"));
  choose(color, QStringLiteral("Blue"));
  CHECK(drawing.asked.size() == 1);

  // A value typed and not taken yet goes to the style it was typed for as
  // another is chosen.
  auto* screening = find<QSpinBox>(dialog, "plotStyleScreening");
  screening->setValue(40);
  CHECK(drawing.asked.size() == 1);
  styles->setCurrentRow(4);
  CHECK(drawing.asked.size() == 2);
  CHECK(drawing.lastStyle() == (QJsonObject{{QStringLiteral("style"), 1}, {QStringLiteral("screening"), 40}}));
  CHECK(styles->currentRow() == 4 && screening->value() == 100);

  // Refused: said in words, the field as the table is.
  drawing.refusal = QStringLiteral("Finish the command first.");
  auto* dither = find<QCheckBox>(dialog, "plotStyleDither");
  dither->click();
  CHECK(drawing.asked.size() == 3 && dither->isChecked());
  auto* message = find<QLabel>(dialog, "plotStyleMessage");
  CHECK(!message->isHidden() && message->text() == drawing.refusal);
  drawing.refusal.clear();
  dither->click();
  CHECK(!dither->isChecked() && message->isHidden());

  // And as the dialog closes.
  screening->setValue(70);
  dialog.reject();
  CHECK(drawing.lastStyle() == (QJsonObject{{QStringLiteral("style"), 5}, {QStringLiteral("screening"), 70}}));
}

void namedTableTests() {
  Drawing drawing;
  mitcad::drawings::PlotStyleTableDialog dialog(drawing.host(), QStringLiteral("office.stb"));
  auto* styles = find<QListWidget>(dialog, "plotStyleList");
  auto* rename = find<QPushButton>(dialog, "plotStyleRename");
  auto* remove = find<QPushButton>(dialog, "plotStyleDelete");
  CHECK(styles->count() == 2 && styles->item(1)->text() == QStringLiteral("Thick"));
  CHECK(find<QLabel>(dialog, "plotStyleTableNote")->isHidden());
  CHECK(find<QLineEdit>(dialog, "plotStyleTableDescription")->text() == QStringLiteral("Office pens"));
  // Normal stays.
  CHECK(find<QPushButton>(dialog, "plotStyleAdd")->isEnabled() && !rename->isEnabled() && !remove->isEnabled());

  // Thick's settings, its own color among the choices.
  styles->setCurrentRow(1);
  CHECK(rename->isEnabled() && remove->isEnabled() && drawing.asked.isEmpty());
  CHECK(find<QComboBox>(dialog, "plotStyleColor")->currentText() == QStringLiteral("#123456"));
  CHECK(find<QComboBox>(dialog, "plotStyleLineweight")->currentText() == QStringLiteral("0.70\u00a0mm"));
  CHECK(find<QComboBox>(dialog, "plotStyleLinetype")->currentText() == QStringLiteral("Dash dot"));
  CHECK(mitcad::drawings::plotStyleLinetypeNames().size() == 31);
  choose(find<QComboBox>(dialog, "plotStyleLineweight"), QStringLiteral("0.50\u00a0mm"));
  CHECK(drawing.lastStyle() == (QJsonObject{{QStringLiteral("style"), QStringLiteral("Thick")},
                                            {QStringLiteral("lineweight"), 0.5}}));
  choose(find<QComboBox>(dialog, "plotStyleLinetype"), QStringLiteral("Object's line type"));
  CHECK(drawing.lastStyle().value(QStringLiteral("linetype")).toString() == QStringLiteral("object"));

  // Added, chosen, renamed and deleted.
  CHECK(dialog.addStyle(QStringLiteral("Thin")));
  CHECK(styles->count() == 3 && styles->currentRow() == 2);
  CHECK(dialog.renameStyle(QStringLiteral("Hairline")));
  CHECK(styles->item(2)->text() == QStringLiteral("Hairline") && styles->currentRow() == 2);
  remove->click();
  CHECK(styles->count() == 2 && styles->currentRow() == 1);
  CHECK(drawing.asked.size() == 5);

  // Another table: its styles.
  choose(find<QComboBox>(dialog, "plotStyleTables"), QStringLiteral("monochrome.ctb"));
  CHECK(styles->count() == 255 && styles->currentRow() == 0 && drawing.asked.size() == 5);
}

// A number and its unit stay on one line, a nonbreaking space between them
// (mitcad#6389): every line weight of the list, also one that is no whole
// number of hundredths of a millimeter, and the Screening tooltip.
void nonbreakingSpaceTests() {
  Drawing drawing;
  QJsonArray styles = drawing.named.value(QStringLiteral("styles")).toArray();
  QJsonObject thick = styles.at(1).toObject();
  thick.insert(QStringLiteral("lineweight"), 0.125);
  styles.replace(1, thick);
  drawing.named.insert(QStringLiteral("styles"), styles);
  mitcad::drawings::PlotStyleTableDialog dialog(drawing.host(), QStringLiteral("office.stb"));
  find<QListWidget>(dialog, "plotStyleList")->setCurrentRow(1);
  auto* lineweight = find<QComboBox>(dialog, "plotStyleLineweight");
  CHECK(lineweight->currentText() == QStringLiteral("0.125\u00a0mm"));
  int sizes = 0;
  for (int i = 0; i < lineweight->count(); ++i) {
    if (lineweight->itemData(i).toDouble() > 0.0) {
      ++sizes;
      CHECK(lineweight->itemText(i).endsWith(QStringLiteral("\u00a0mm")));
    }
  }
  CHECK(sizes > 1);
  const QString screening = find<QSpinBox>(dialog, "plotStyleScreening")->toolTip();
  CHECK(screening.contains(QStringLiteral("100\u00a0%")) && screening.contains(QStringLiteral(" 0\u00a0%")));
}

void narrowTests() {
  Drawing drawing;
  mitcad::drawings::PlotStyleTableDialog dialog(drawing.host(), QString());
  // The first table when none is asked for.
  CHECK(dialog.tableName() == QStringLiteral("monochrome.ctb"));
  auto* split = find<QSplitter>(dialog, "plotStyleSplit");
  dialog.resize(900, 560);
  dialog.show();
  QCoreApplication::processEvents();
  CHECK(split->orientation() == Qt::Horizontal);
  dialog.resize(420, 560);
  QCoreApplication::processEvents();
  CHECK(split->orientation() == Qt::Vertical);
  // Nothing in it keeps it much wider than that.
  CHECK(dialog.width() <= 440);
  dialog.resize(900, 560);
  QCoreApplication::processEvents();
  CHECK(split->orientation() == Qt::Horizontal);
  dialog.reject();
  CHECK(drawing.asked.isEmpty());
}

int plotStyleTableDialogTests() {
  colorTableTests();
  namedTableTests();
  nonbreakingSpaceTests();
  narrowTests();
  return failures;
}

} // namespace

MITCAD_UNIT_TEST(plotStyleTableDialogTests);
