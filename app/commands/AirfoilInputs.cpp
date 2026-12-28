// SPDX-License-Identifier: MIT
#include "AirfoilInputs.hpp"

#include <algorithm>
#include <cmath>
#include <cstddef>
#include <exception>
#include <limits>
#include <utility>

#include <QDebug>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QJsonArray>
#include <QObject>
#include <QPair>
#include <QStringList>
#include <QVariant>
#include <QtGlobal>

#include "AirfoilFamilies.hpp"
#include "../browser/DocumentHost.hpp"
#include "../framework/ModelMessages.hpp"
#include "../framework/UserText.hpp"
#include "../mcp/LogNames.hpp"

// The panel shows a choice's labels translated in the context Choice.
[[maybe_unused]] static const char* const kAirfoilChoices[] = {
    QT_TRANSLATE_NOOP("Choice", "NACA 4-Digit"),
    QT_TRANSLATE_NOOP("Choice", "Standard"),
    QT_TRANSLATE_NOOP("Choice", "Sharp"),
    QT_TRANSLATE_NOOP("Choice", "Custom Thickness"),
    QT_TRANSLATE_NOOP("Choice", "Airfoil File"),
};

namespace mitcad::cmd {
namespace {

using Shown = std::function<bool(const CommandState&)>;
using Choices = QVector<QPair<QString, QString>>;

// Why the model refused, as the panel shows it.
QString refusalText(const std::exception& error) {
  return modelMessage(userText(QString::fromUtf8(error.what())));
}

QString typeKey(const QString& prefix) { return prefix + QStringLiteral("profile_type"); }
QString designationKey(const QString& prefix) { return prefix + QStringLiteral("designation"); }
QString edgeKey(const QString& prefix) { return prefix + QStringLiteral("trailing_edge"); }
QString edgeThicknessKey(const QString& prefix) { return prefix + QStringLiteral("trailing_edge_thickness"); }
// What the last designation typed did: the model's answer (`kept`), or its
// `refusal`; empty once a value is changed after it. Of an airfoil file the
// formulas of the values it has no rows for (`left_out`).
QString presetKey(const QString& prefix) { return prefix + QStringLiteral("preset"); }
QString keptKey(const QString& prefix) { return prefix + QStringLiteral("kept_formulas"); }
// A coordinate file's rows (mitcad#6186): its path, the button that asks
// for one, and what was read from it.
QString fileKey(const QString& prefix) { return prefix + QStringLiteral("file"); }
QString chooseFileKey(const QString& prefix) { return prefix + QStringLiteral("choose_file"); }
QString fileNoteKey(const QString& prefix) { return prefix + QStringLiteral("file_section"); }
// The section the definition takes: `profile` as the model gave it, its
// `file` {name, points, deviation, warnings} and the design's `unit` and
// `unit_mm`; or the `refusal` of the file typed. Empty before a file.
QString sectionKey(const QString& prefix) { return prefix + QStringLiteral("section"); }
// The same of the airfoil an edit opened.
QString storedSectionKey(const QString& prefix) { return prefix + QStringLiteral("stored_section"); }

const AirfoilType& typeOf(const CommandState& state, const QString& prefix) {
  const std::vector<AirfoilType>& types = airfoilTypes();
  const QString id = state.choice(typeKey(prefix));
  const auto found = std::find_if(types.begin(), types.end(), [&id](const AirfoilType& t) { return t.id == id; });
  return found == types.end() ? types.front() : *found;
}

// ---- The families of profiles (mitcad#6187, AirfoilFamilies.hpp) ----

// The family the value rows are of and the formulas its rows have no place
// for: {"type": …, "left_out": {field: formula}}. The Profile Type's row
// has the new one already when its change is handled.
QString familyKey(const QString& prefix) { return prefix + QStringLiteral("profile_family"); }

QJsonObject familyOf(const CommandState& state, const QString& prefix) {
  QJsonObject family = state.object(familyKey(prefix));
  if (family.isEmpty()) {
    family.insert(QStringLiteral("type"), airfoilTypes().front().id);
  }
  return family;
}

// What a row has for the definition.
QJsonValue fieldValue(const CommandState& state, const QString& prefix, const AirfoilField& field) {
  const QString key = prefix + field.id;
  if (field.check) {
    return state.checked(key);
  }
  return field.options.empty() ? state.expression(key) : state.choice(key);
}

QJsonObject profileJson(const CommandState& state, const QString& prefix, const AirfoilType& type) {
  if (type.file) {
    return state.object(sectionKey(prefix)).value(QStringLiteral("profile")).toObject();
  }
  QJsonObject profile{{QStringLiteral("type"), type.id}};
  for (const AirfoilField& field : type.fields) {
    profile.insert(field.id, fieldValue(state, prefix, field));
  }
  return profile;
}

QJsonObject profileJson(const CommandState& state, const QString& prefix) {
  return profileJson(state, prefix, typeOf(state, prefix));
}

// A profile's inputs into the rows of its type, the values by their texts.
void setRows(CommandState& state, const QString& prefix, const QJsonObject& profile, const QJsonObject& texts) {
  for (const AirfoilField& field : typeOf(state, prefix).fields) {
    const QString key = prefix + field.id;
    if (field.check) {
      state.setChecked(key, profile.value(field.id).toBool());
    } else if (!field.options.empty()) {
      const QString option = profile.value(field.id).toString();
      state.setChoice(key, option.isEmpty() ? field.initial : option);
    } else if (const QString text = texts.value(field.id).toString(); !text.isEmpty() && text != state.text(key)) {
      state.setText(key, text);
      state.setExpression(key, text);
      state.setValue(key, std::numeric_limits<double>::quiet_NaN()); // evaluated again by the panel
    }
  }
}

// The rows changed to the family `type`, without their values yet.
AirfoilFamilyChange changeFamily(CommandState& state, const QString& prefix, const AirfoilType& type,
                                 const CommandContext& context) {
  const std::vector<AirfoilType>& types = airfoilTypes();
  const QJsonObject family = familyOf(state, prefix);
  const QString last = family.value(QStringLiteral("type")).toString();
  const auto from = std::find_if(types.begin(), types.end(), [&last](const AirfoilType& t) { return t.id == last; });
  const AirfoilFamilyChange change =
      changedFamily(from == types.end() ? QJsonObject() : profileJson(state, prefix, *from),
                    family.value(QStringLiteral("left_out")).toObject(), type, context);
  state.setChoice(typeKey(prefix), type.id);
  state.setObject(familyKey(prefix),
                  {{QStringLiteral("type"), type.id}, {QStringLiteral("left_out"), change.leftOut}});
  return change;
}

// The options of a choice row now: its type's, or while another type is
// chosen those of the first one with the field.
Choices fieldOptions(const CommandState& state, const QString& prefix, const QString& id) {
  Choices options;
  const auto add = [&options, &id](const AirfoilType& type) {
    for (const AirfoilField& field : type.fields) {
      if (field.id == id) {
        for (const QString& option : field.options) {
          options.append(qMakePair(option, option));
        }
      }
    }
    return !options.isEmpty();
  };
  if (!add(typeOf(state, prefix))) {
    const std::vector<AirfoilType>& types = airfoilTypes();
    [[maybe_unused]] const bool found = std::any_of(types.begin(), types.end(), add);
  }
  return options;
}

InputDef fieldInput(const QString& prefix, const AirfoilField& field) {
  const QString key = prefix + field.id;
  if (field.check) {
    return checkInput(key, QObject::tr(field.label));
  }
  if (!field.options.empty()) {
    return choiceInput(key, QObject::tr(field.label), {}, field.initial)
        .withChoices([prefix, id = field.id](const CommandState& state) { return fieldOptions(state, prefix, id); });
  }
  return valueInput(key, QObject::tr(field.label), field.kind, field.initial)
      .withoutMakeDefault() // the designation names the values it starts with
      .withStepMinimum(0.0);
}

// Every type's fields once, in an order that is each type's own.
std::vector<AirfoilField> allFields() {
  std::vector<AirfoilField> all;
  for (const AirfoilType& type : airfoilTypes()) {
    auto before = all.size();
    for (auto field = type.fields.rbegin(); field != type.fields.rend(); ++field) {
      const auto at =
          std::find_if(all.begin(), all.end(), [&field](const AirfoilField& f) { return f.id == field->id; });
      if (at != all.end()) {
        before = static_cast<std::size_t>(at - all.begin());
      } else {
        all.insert(all.begin() + static_cast<std::ptrdiff_t>(before), *field);
      }
    }
  }
  return all;
}

// ---- The rows' reactions ----

// The designation of the values as they are now, empty for a custom
// profile.
void nameProfile(CommandState& state, const QString& prefix, const CommandContext& context) {
  state.setObject(presetKey(prefix), {});
  if (!typeOf(state, prefix).designation) {
    return;
  }
  QString designation;
  try {
    designation = context
                      .queryObject({{QStringLiteral("query"), QStringLiteral("airfoil_profile")},
                                    {QStringLiteral("profile"), profileJson(state, prefix)}})
                      .value(QStringLiteral("designation"))
                      .toString();
  } catch (const std::exception&) {
    // Values that make no profile have no name.
  }
  state.setText(designationKey(prefix), designation);
}

// The typed designation set into the values, `replace` also over formulas.
void applyDesignation(CommandState& state, const QString& prefix, bool replace, const CommandContext& context) {
  const QString designation = state.text(designationKey(prefix)).trimmed();
  if (designation.isEmpty()) {
    state.setObject(presetKey(prefix), {});
    return;
  }
  const auto applied = [&](const QJsonObject& profile) {
    return context.queryObject({{QStringLiteral("query"), QStringLiteral("airfoil_profile")},
                                {QStringLiteral("profile"), profile},
                                {QStringLiteral("designation"), designation},
                                {QStringLiteral("replace_formulas"), replace}});
  };
  const auto profileOf = [](const QJsonObject& given) { return given.value(QStringLiteral("profile")).toObject(); };
  QJsonObject answer;
  try {
    answer = applied(profileJson(state, prefix));
    // A designation of another family: its rows first, so that a formula
    // left out before keeps its place too.
    const QString id = profileOf(answer).value(QStringLiteral("type")).toString();
    for (const AirfoilType& type : airfoilTypes()) {
      if (type.id == id && id != typeOf(state, prefix).id) {
        answer = applied(changeFamily(state, prefix, type, context).profile);
      }
    }
  } catch (const std::exception& e) {
    state.setObject(presetKey(prefix), {{QStringLiteral("refusal"), refusalText(e)}});
    return;
  }
  setRows(state, prefix, profileOf(answer), answer.value(QStringLiteral("texts")).toObject());
  state.setObject(presetKey(prefix), {{QStringLiteral("kept"), answer.value(QStringLiteral("kept"))},
                                      {QStringLiteral("designation"), designation}});
}

// An airfoil file chosen in place of values: their formulas, with those a
// change of family left out before, to be named as a family's are. The rows
// keep them for the way back.
void leaveFormulasOut(CommandState& state, const QString& prefix, const CommandContext& context) {
  const std::vector<AirfoilType>& types = airfoilTypes();
  const QJsonObject family = familyOf(state, prefix);
  const QString last = family.value(QStringLiteral("type")).toString();
  const auto from = std::find_if(types.begin(), types.end(), [&last](const AirfoilType& t) { return t.id == last; });
  if (from == types.end()) {
    return;
  }
  QJsonObject leftOut = family.value(QStringLiteral("left_out")).toObject();
  try {
    const QJsonObject answer = context.queryObject({{QStringLiteral("query"), QStringLiteral("airfoil_profile")},
                                                    {QStringLiteral("family"), typeOf(state, prefix).id},
                                                    {QStringLiteral("profile"), profileJson(state, prefix, *from)}});
    for (const QJsonValue& value : answer.value(QStringLiteral("dropped")).toArray()) {
      const QJsonObject dropped = value.toObject();
      leftOut.insert(dropped.value(QStringLiteral("field")).toString(), dropped.value(QStringLiteral("formula")));
    }
  } catch (const std::exception&) {
    // Values that are no profile have no formulas to name.
  }
  state.setObject(presetKey(prefix), {{QStringLiteral("left_out"), leftOut}});
}

// The Profile Type chosen: the values both families have stay.
void typeChanged(CommandState& state, const QString& prefix, const CommandContext& context) {
  const AirfoilType& type = typeOf(state, prefix);
  // A type without a designation is no family of values; its rows are left
  // as they are, for the way back.
  if (type.designation && type.id != familyOf(state, prefix).value(QStringLiteral("type")).toString()) {
    try {
      const AirfoilFamilyChange change = changeFamily(state, prefix, type, context);
      setRows(state, prefix, change.profile, change.texts);
    } catch (const std::exception& e) {
      state.setObject(presetKey(prefix), {{QStringLiteral("refusal"), refusalText(e)}});
      return;
    }
  }
  nameProfile(state, prefix, context);
  if (type.file) {
    leaveFormulasOut(state, prefix, context);
  }
}

bool keepsFormulas(const CommandState& state, const QString& prefix) {
  return !state.object(presetKey(prefix)).value(QStringLiteral("kept")).toArray().isEmpty();
}

// A percentage kept on one line with its sign.
QString unbroken(QString percentage) {
  return percentage.replace(QLatin1String(" %"), QStringLiteral("\u00a0%"));
}

// "Thickness keeps its formula Thick / 2: 10 %, not the 12 % of 2412." and
// the button that replaces it; the formulas a change of family or an
// airfoil file left out.
InputNote keptNote(const CommandState& state, const QString& prefix) {
  const QJsonObject preset = state.object(presetKey(prefix));
  const AirfoilType& type = typeOf(state, prefix);
  QStringList lines;
  for (const QJsonValue& value : preset.value(QStringLiteral("kept")).toArray()) {
    const QJsonObject kept = value.toObject();
    QString label = kept.value(QStringLiteral("field")).toString();
    for (const AirfoilField& field : type.fields) {
      if (field.id == label) {
        label = QObject::tr(field.label);
        break;
      }
    }
    const QString now = unbroken(kept.value(QStringLiteral("text")).toString());
    const QString formula = kept.value(QStringLiteral("formula")).toString();
    const QString wanted = unbroken(kept.value(QStringLiteral("preset_text")).toString());
    const QString designation = preset.value(QStringLiteral("designation")).toString();
    lines << (now.isEmpty() ? QObject::tr("%1 keeps its formula %2, not the %3 of %4.")
                                  .arg(label, formula, wanted, designation)
                            : QObject::tr("%1 keeps its formula %2: %3, not the %4 of %5.")
                                  .arg(label, formula, now, wanted, designation));
  }
  const bool kept = !lines.isEmpty();
  if (type.designation) {
    lines = leftOutLines(familyOf(state, prefix).value(QStringLiteral("left_out")).toObject(), type) + lines;
  } else {
    lines = leftOutLines(preset.value(QStringLiteral("left_out")).toObject(), type);
  }
  if (lines.isEmpty()) {
    return {};
  }
  InputNote note;
  note.text = lines.join(QLatin1Char('\n'));
  if (kept) {
    note.actions << QObject::tr("Replace Formulas");
  }
  return note;
}

// The largest file read: the longest that the model takes (2000 points),
// with wide columns, is far below it.
constexpr qint64 kLargestFile = 1 << 20;

// A section with what its note needs of the design.
QJsonObject sectionWith(const QJsonObject& profile, const QJsonObject& file, const CommandContext& context) {
  return {{QStringLiteral("profile"), profile},
          {QStringLiteral("file"), file},
          {QStringLiteral("unit"), context.lengthUnit()},
          {QStringLiteral("unit_mm"), context.unitMillimetres()}};
}

// The text of the file `path`, or why there is none.
QString readText(const QString& path, QString& refusal) {
  const QFileInfo info(QDir::fromNativeSeparators(path));
  if (!info.isFile()) {
    refusal = QObject::tr("There is no file %1.").arg(path);
    return {};
  }
  if (info.size() > kLargestFile) {
    refusal = QObject::tr("The file is too large to be an airfoil file.");
    return {};
  }
  QFile file(info.absoluteFilePath());
  if (!file.open(QIODevice::ReadOnly)) {
    refusal = QObject::tr("The file could not be opened: %1").arg(file.errorString());
    return {};
  }
  return QString::fromUtf8(file.readAll());
}

// The typed or chosen file read into the section; no path: the section the
// edited airfoil has.
void readFile(CommandState& state, const QString& prefix, const CommandContext& context) {
  const QString path = state.text(fileKey(prefix)).trimmed();
  if (path.isEmpty()) {
    state.setObject(sectionKey(prefix), state.object(storedSectionKey(prefix)));
    return;
  }
  QString refusal;
  const QString text = readText(path, refusal);
  if (refusal.isEmpty()) {
    try {
      const QJsonObject answer = context.queryObject(
          {{QStringLiteral("query"), QStringLiteral("airfoil_profile")}, {QStringLiteral("file"), text}});
      QJsonObject profile = answer.value(QStringLiteral("profile")).toObject();
      QJsonObject file = answer.value(QStringLiteral("file")).toObject();
      // Without a title line the file's own name tells the section.
      if (file.value(QStringLiteral("name")).toString().isEmpty()) {
        const QString name = QFileInfo(QDir::fromNativeSeparators(path)).completeBaseName();
        profile.insert(QStringLiteral("name"), name);
        file.insert(QStringLiteral("name"), name);
      }
      state.setObject(sectionKey(prefix), sectionWith(profile, file, context));
      qDebug().noquote() << QStringLiteral("Airfoil file read: %1, %2 points, deviation %3")
                                .arg(logname::file(file.value(QStringLiteral("name")).toString()),
                                     QString::number(file.value(QStringLiteral("points")).toInt()),
                                     QString::number(file.value(QStringLiteral("deviation")).toDouble(), 'f', 7));
      return;
    } catch (const std::exception& e) {
      refusal = refusalText(e);
    }
  }
  qDebug().noquote() << QStringLiteral("Airfoil file refused: %1").arg(logname::text(refusal));
  state.setObject(sectionKey(prefix), {{QStringLiteral("refusal"), refusal}});
}

// A small number in two significant digits without an exponent, "0.0035".
QString smallNumber(double value) {
  if (!std::isfinite(value) || value <= 0.0) {
    return QStringLiteral("0");
  }
  const int decimals = std::clamp(1 - static_cast<int>(std::floor(std::log10(value))), 0, 12);
  return QString::number(value, 'f', decimals);
}

// "ROOT SECTION: 61 points. The curves follow them within 0.0035 mm, 0.0012 %
// of the chord." and what the reader skipped, as a warning.
InputNote fileNote(const CommandState& state, const QString& prefix, const AirfoilChord& chord) {
  const QJsonObject section = state.object(sectionKey(prefix));
  const QJsonObject file = section.value(QStringLiteral("file")).toObject();
  if (file.isEmpty()) {
    return {};
  }
  const double deviation = file.value(QStringLiteral("deviation")).toDouble();
  const double length = deviation * chord(state) / section.value(QStringLiteral("unit_mm")).toDouble(1.0);
  const QString name = file.value(QStringLiteral("name")).toString();
  const int points = file.value(QStringLiteral("points")).toInt();
  const QString share = smallNumber(100.0 * deviation) + QStringLiteral("\u00a0%");
  const QString distance =
      smallNumber(length) + QChar(0x00a0) + section.value(QStringLiteral("unit")).toString();
  InputNote note;
  note.text = (name.isEmpty() ? QObject::tr("%n point(s).", nullptr, points)
                              : QObject::tr("%1: %n point(s).", nullptr, points).arg(name)) +
              QLatin1Char('\n') +
              // Without a chord yet there is no length.
              (std::isfinite(length) && length >= 0.0
                   ? QObject::tr("The curves follow them within %1, %2 of the chord.").arg(distance, share)
                   : QObject::tr("The curves follow them within %1 of the chord.").arg(share));
  QStringList warnings;
  for (const QJsonValue& warning : file.value(QStringLiteral("warnings")).toArray()) {
    warnings << modelMessage(warning.toString());
  }
  note.notice = warnings.join(QLatin1Char('\n'));
  note.noticeLevel = NoticeLevel::Warning;
  return note;
}

// The rows of a coordinate file, hidden for the types with values.
QVector<InputDef> fileInputs(const QString& prefix, const std::function<bool(const CommandState&)>& shown,
                             const AirfoilChord& chord) {
  const auto visible = [prefix, shown](const CommandState& state) {
    return typeOf(state, prefix).file && (!shown || shown(state));
  };
  return {textInput(fileKey(prefix), QObject::tr("File"))
              .withTooltip(QObject::tr("An airfoil's coordinates, Selig or Lednicer; the design keeps the section, "
                                       "not the file"))
              .withVisible(visible)
              .withOnChange([prefix](CommandState& state, const CommandContext& context) {
                readFile(state, prefix, context);
              }),
          noteInput(
              chooseFileKey(prefix),
              [](const CommandState&) { return InputNote{QString(), {QObject::tr("Choose File…")}, {}}; },
              [prefix](int, const CommandState&, const CommandContext& context) {
                if (auto* host = const_cast<DocumentHost*>(dynamic_cast<const DocumentHost*>(&context))) {
                  host->chooseFileInCommand(fileKey(prefix), QObject::tr("Choose Airfoil File"),
                                            QObject::tr("Airfoil files (*.dat *.txt *.csv);;All files (*)"));
                }
              })
              .withFieldColumn()
              .withVisible(visible),
          noteInput(fileNoteKey(prefix),
                    [prefix, chord](const CommandState& state) { return fileNote(state, prefix, chord); }, nullptr)
              .withFieldColumn()
              .withVisible(visible)};
}

// A stored value into its row: the owner's parameter by its expression,
// its name with the row, another's by name (as CommandSupport's loadValue).
void loadSlot(CommandState& state, const QString& key, const QJsonValue& slot, const QString& owner,
              const CommandContext& context) {
  if (slot.isNull() || slot.isUndefined()) {
    return;
  }
  const QString text = context.valueText(slot, owner);
  state.setText(key, text);
  if (slot.isString() && text != slot.toString()) {
    state.setParameterName(key, slot.toString());
  }
}

Shown both(const Shown& outer, Shown inner) {
  if (!outer) {
    return inner;
  }
  if (!inner) {
    return outer;
  }
  return [outer, inner = std::move(inner)](const CommandState& state) { return outer(state) && inner(state); };
}

} // namespace

const std::vector<AirfoilType>& airfoilTypes() {
  static const std::vector<AirfoilType> types = [] {
    std::vector<AirfoilType> all = {
      {QStringLiteral("naca_four_digit"),
       QStringLiteral("NACA 4-Digit"),
       {{QStringLiteral("camber_ratio"), QT_TRANSLATE_NOOP("QObject", "Camber"),
         QT_TRANSLATE_NOOP("QObject",
                           "The greatest height of the mean line, in percent of the chord; 0\u00a0% is symmetric"),
         QStringLiteral("2 %")},
        {QStringLiteral("camber_position_ratio"), QT_TRANSLATE_NOOP("QObject", "Camber Position"),
         QT_TRANSLATE_NOOP("QObject",
                           "Where the greatest camber is, in percent of the chord from the leading edge"),
         QStringLiteral("40 %")},
        {QStringLiteral("thickness_ratio"), QT_TRANSLATE_NOOP("QObject", "Thickness"),
         QT_TRANSLATE_NOOP("QObject",
                           "The greatest thickness in percent of the chord; 0.12 without the sign is 12\u00a0%"),
         QStringLiteral("12 %")}}},
    };
    for (AirfoilType& family : nacaFamilyTypes()) {
      all.push_back(std::move(family));
    }
    // A coordinate file's section (mitcad#6186): no values of its own.
    all.push_back({QStringLiteral("file"), QStringLiteral("Airfoil File"), {}, false, true});
    return all;
  }();
  return types;
}

QVector<InputDef> airfoilProfileInputs(const QString& prefix, const QString& heading, Shown shown,
                                       const QString& chord) {
  return airfoilProfileInputs(prefix, heading, std::move(shown),
                              AirfoilChord([chord](const CommandState& state) { return state.value(chord); }));
}

QVector<InputDef> airfoilProfileInputs(const QString& prefix, const QString& heading, Shown shown,
                                       const AirfoilChord& chord) {
  const std::vector<AirfoilType>& types = airfoilTypes();
  QVector<InputDef> rows;

  Choices names;
  for (const AirfoilType& type : types) {
    names.append(qMakePair(type.id, type.label));
  }
  rows << choiceInput(typeKey(prefix), QObject::tr("Profile Type"), names, types.front().id)
              .withTooltip(QObject::tr("The family of profiles the values below belong to, or an airfoil file"))
              .withVisible(both(shown, [several = types.size() > 1](const CommandState&) { return several; }))
              .withOnChange([prefix](CommandState& state, const CommandContext& context) {
                typeChanged(state, prefix, context);
              });

  rows << textInput(designationKey(prefix), QObject::tr("Designation"), QStringLiteral("NACA 2412"))
              .withPlaceholder(QObject::tr("Custom"))
              .withTooltip(QObject::tr("Such as NACA 2412, 23012, 0012-64 or 63A210: sets the values below, not "
                                       "their formulas"))
              .withVisible(both(shown, [prefix](const CommandState& state) {
                return typeOf(state, prefix).designation;
              }))
              .withOnChange([prefix](CommandState& state, const CommandContext& context) {
                applyDesignation(state, prefix, false, context);
              });
  rows << noteInput(keptKey(prefix), [prefix](const CommandState& state) { return keptNote(state, prefix); }, nullptr)
              .withFieldColumn()
              .withVisible(both(shown, [prefix](const CommandState& state) { return !keptNote(state, prefix).isEmpty(); }))
              .withNoteEdit([prefix](int, CommandState& state, const CommandContext& context) {
                applyDesignation(state, prefix, true, context);
              });

  rows += fileInputs(prefix, shown, chord);

  for (const AirfoilField& field : allFields()) {
    rows << fieldInput(prefix, field)
                .withTooltip(QObject::tr(field.tooltip))
                .withVisible(both(shown,
                                  [prefix, id = field.id](const CommandState& state) {
                                    const std::vector<AirfoilField>& fields = typeOf(state, prefix).fields;
                                    return std::any_of(fields.begin(), fields.end(),
                                                       [&id](const AirfoilField& f) { return f.id == id; });
                                  }))
                .withOnChange([prefix](CommandState& state, const CommandContext& context) {
                  nameProfile(state, prefix, context);
                });
  }

  if (!heading.isEmpty()) {
    // On the first row that is shown.
    rows[types.size() > 1 ? 0 : 1].withHeading(heading);
  }
  return rows;
}

QVector<InputDef> airfoilTrailingEdgeInputs(const QString& prefix, Shown shown) {
  QVector<InputDef> rows;
  const Choices edges = {{QStringLiteral("standard"), QStringLiteral("Standard")},
                         {QStringLiteral("sharp"), QStringLiteral("Sharp")},
                         {QStringLiteral("custom"), QStringLiteral("Custom Thickness")}};
  rows << choiceInput(edgeKey(prefix), QObject::tr("Trailing Edge"), edges, QStringLiteral("standard"))
              .withTooltip(QObject::tr("Standard: as the profile has it; Sharp: a point; Custom Thickness: the same "
                                       "at any chord"))
              .withVisible(both(shown, nullptr));
  rows << valueInput(edgeThicknessKey(prefix), QObject::tr("Edge Thickness"), ValueKind::Length,
                     QStringLiteral("1 mm"))
              .withTooltip(QObject::tr("The thickness of the trailing edge"))
              .withStepMinimum(0.0, true)
              .withVisible(both(shown, [prefix](const CommandState& state) {
                return state.choice(edgeKey(prefix)) == QLatin1String("custom");
              }));
  return rows;
}

bool addAirfoilProfile(QJsonObject& def, const CommandState& state, const QString& prefix, Built& result) {
  const AirfoilType& type = typeOf(state, prefix);
  const QString refusal = state.object(presetKey(prefix)).value(QStringLiteral("refusal")).toString();
  if (type.designation && !refusal.isEmpty()) {
    result = Built::failure(refusal, designationKey(prefix));
    return false;
  }
  if (type.file) {
    const QJsonObject section = state.object(sectionKey(prefix));
    const QString unread = section.value(QStringLiteral("refusal")).toString();
    if (!unread.isEmpty()) {
      result = Built::failure(unread, fileKey(prefix));
      return false;
    }
    if (section.isEmpty()) {
      result = Built::asking(QObject::tr("Choose an airfoil file."), fileKey(prefix));
      return false;
    }
  }
  for (const AirfoilField& field : type.fields) {
    if (field.options.empty() && !field.check && state.expression(prefix + field.id).trimmed().isEmpty()) {
      result = Built::failure(QObject::tr("Give the value of %1.").arg(QObject::tr(field.label)), prefix + field.id);
      return false;
    }
  }
  def.insert(QStringLiteral("profile"), profileJson(state, prefix));
  return true;
}

bool addAirfoilTrailingEdge(QJsonObject& def, const CommandState& state, const QString& prefix, Built& result) {
  const QString choice = state.choice(edgeKey(prefix));
  QJsonObject edge{{QStringLiteral("type"), choice.isEmpty() ? QStringLiteral("standard") : choice}};
  if (choice == QLatin1String("custom")) {
    const QString thickness = state.expression(edgeThicknessKey(prefix)).trimmed();
    if (thickness.isEmpty()) {
      result = Built::failure(QObject::tr("Give the thickness of the trailing edge."), edgeThicknessKey(prefix));
      return false;
    }
    edge.insert(QStringLiteral("thickness"), thickness);
  }
  def.insert(QStringLiteral("trailing_edge"), edge);
  return true;
}

void loadRatio(CommandState& state, const QString& key, const QJsonValue& slot, const QString& owner,
               const CommandContext& context) {
  loadSlot(state, key, slot, owner, context);
  try {
    const QString shown = context
                              .queryObject({{QStringLiteral("query"), QStringLiteral("evaluate")},
                                            {QStringLiteral("expression"), state.text(key)},
                                            {QStringLiteral("kind"), QStringLiteral("ratio")}})
                              .value(QStringLiteral("expression"))
                              .toString();
    if (!shown.isEmpty()) {
      state.setText(key, shown);
    }
  } catch (const std::exception&) {
    // As it is; the field says what is wrong with it.
  }
}

void loadAirfoilProfile(CommandState& state, const QString& prefix, const QJsonObject& stored, const QString& owner,
                        const CommandContext& context) {
  const QJsonObject profile = stored.value(QStringLiteral("profile")).toObject();
  if (profile.isEmpty()) {
    return;
  }
  state.setChoice(typeKey(prefix), profile.value(QStringLiteral("type")).toString());
  if (typeOf(state, prefix).designation) {
    state.setObject(familyKey(prefix), {{QStringLiteral("type"), typeOf(state, prefix).id}});
  }
  QJsonObject section;
  if (typeOf(state, prefix).file) {
    section = sectionWith(profile,
                          {{QStringLiteral("name"), profile.value(QStringLiteral("name"))},
                           {QStringLiteral("points"), profile.value(QStringLiteral("points"))},
                           {QStringLiteral("deviation"), profile.value(QStringLiteral("deviation"))}},
                          context);
  }
  state.setText(fileKey(prefix), QString());
  state.setObject(sectionKey(prefix), section);
  state.setObject(storedSectionKey(prefix), section);
  for (const AirfoilField& field : typeOf(state, prefix).fields) {
    const QJsonValue slot = profile.value(field.id);
    if (field.check) {
      state.setChecked(prefix + field.id, slot.toBool());
    } else if (!field.options.empty()) {
      state.setChoice(prefix + field.id, slot.toString());
    } else if (field.kind == ValueKind::Ratio) {
      loadRatio(state, prefix + field.id, slot, owner, context);
    } else {
      loadSlot(state, prefix + field.id, slot, owner, context);
    }
  }
  nameProfile(state, prefix, context);
}

void loadAirfoilTrailingEdge(CommandState& state, const QString& prefix, const QJsonObject& stored,
                             const QString& owner, const CommandContext& context) {
  const QJsonObject edge = stored.value(QStringLiteral("trailing_edge")).toObject();
  state.setChoice(edgeKey(prefix), edge.value(QStringLiteral("type")).toString(QStringLiteral("standard")));
  loadSlot(state, edgeThicknessKey(prefix), edge.value(QStringLiteral("thickness")), owner, context);
}

QString airfoilProfileText(const CommandState& state, const QString& prefix) {
  const AirfoilType& type = typeOf(state, prefix);
  if (type.file) {
    const QJsonObject file = state.object(sectionKey(prefix)).value(QStringLiteral("file")).toObject();
    return QStringLiteral("file %1").arg(file.value(QStringLiteral("name")).toString());
  }
  QStringList parts;
  const QString designation = type.designation ? state.text(designationKey(prefix)).trimmed() : QString();
  // Formulas a designation left make it another profile.
  if (!designation.isEmpty() && !keepsFormulas(state, prefix)) {
    parts << designation;
  } else {
    for (const AirfoilField& field : type.fields) {
      parts << QStringLiteral("%1 %2").arg(field.id, fieldValue(state, prefix, field).toVariant().toString());
    }
  }
  return parts.join(QStringLiteral(", "));
}

QString airfoilTrailingEdgeText(const CommandState& state, const QString& prefix) {
  const QString edge = state.choice(edgeKey(prefix));
  QString text = QStringLiteral("trailing edge %1").arg(edge.isEmpty() ? QStringLiteral("standard") : edge);
  if (edge == QLatin1String("custom")) {
    text += QLatin1Char(' ') + state.expression(edgeThicknessKey(prefix));
  }
  return text;
}

} // namespace mitcad::cmd
