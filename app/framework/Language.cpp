// SPDX-License-Identifier: MIT
#include "Language.hpp"
#include "ProgramFile.hpp"

#include <cstring>
#include <functional>
#include <memory>
#include <utility>

#include <QCoreApplication>
#include <QByteArray>
#include <QDir>
#include <QFile>
#include <QFileInfo>
#include <QHash>
#include <QLocale>
#include <QMutex>
#include <QMutexLocker>
#include <QRecursiveMutex>
#include <QRegularExpression>
#include <QSet>
#include <QSettings>
#include <QTranslator>
#include <QtLogging>

namespace mitcad {
namespace {

const QString kLanguageKey = QStringLiteral("interface/language");
const QString kEnglish = QStringLiteral("en");
// The message whose translation is the language's own name.
constexpr const char* kNameContext = "LanguageName";
//: The name of this language in itself, as Preferences › General › Language lists it ("Suomi", "Deutsch").
constexpr const char* kOwnName = QT_TRANSLATE_NOOP("LanguageName", "English");
// Qt's own texts whose translation in Qt's catalogue differs from MitCad's
// terms (Finnish: Qt's "Peru" for Cancel, MitCad's "Peruuta"). MitCad's
// catalogue is asked before Qt's (startInterfaceLanguage), so its entries
// in Qt's contexts win; marked here so that lupdate keeps them.
[[maybe_unused]] constexpr const char* kQtTextsInMitCadTerms[] = {
    QT_TRANSLATE_NOOP("QPlatformTheme", "Cancel"),  // the Cancel of every standard button box
    QT_TRANSLATE_NOOP("QProgressDialog", "Cancel"),
    QT_TRANSLATE_NOOP("QWizard", "Cancel"),
    // Qt's widget uses these mnemonic forms while some shipped qtbase
    // catalogues translate only the forms without ampersands.
    QT_TRANSLATE_NOOP("QFileDialog", "&Look in:"),
    QT_TRANSLATE_NOOP("QFileDialog", "Files of &type:"),
};
// The context-free copy of every translated message that the build adds to
// a catalogue (tools/translations, "prepare"): a text whose context at run
// time is not the one lupdate saw in the source (a class without Q_OBJECT
// whose tr() is its base class's, a file's own tr() helper) is still found.
constexpr const char* kAnyContext = "MitCad.AnyContext";

// The language in use and the English source of each text the catalogue
// translated (englishText).
struct LanguageState {
  QString code = kEnglish;
  QMutex mutex;
  QHash<QString, QString> sources;
  // The texts a catalogue translated as their English source (French
  // "Horizontal", "Distance"; mitcad#2651): translated all the same.
  QSet<QString> sameAsSource;
  QSet<QString> missed;
  bool logMisses = false;
  // While misses are logged: the translations with placeholders given, as
  // patterns (interfaceComposed).
  QSet<QString> patternTexts;
  QList<QRegularExpression> patterns;
};

LanguageState& state() {
  static LanguageState current;
  return current;
}

const QRegularExpression& placeholderExpression() {
  static const QRegularExpression expression(QStringLiteral("%(?:[1-9][0-9]?|n)"));
  return expression;
}

int lettersIn(const QString& text) {
  int letters = 0;
  for (const QChar c : text) {
    letters += c.isLetter() ? 1 : 0;
  }
  return letters;
}

// A translation with placeholders as a pattern of a whole text, its values
// any text; none (an empty pattern) for one with fewer than three letters
// of its own ("%1: %2", "%1 mm"), which nearly any text would match.
QRegularExpression patternOf(const QString& translation) {
  QString expression;
  int letters = 0;
  qsizetype from = 0;
  QRegularExpressionMatchIterator it = placeholderExpression().globalMatch(translation);
  while (it.hasNext()) {
    const QRegularExpressionMatch match = it.next();
    const QString fixed = translation.mid(from, match.capturedStart() - from);
    letters += lettersIn(fixed);
    expression += QRegularExpression::escape(fixed) + QStringLiteral("(.*?)");
    from = match.capturedEnd();
  }
  const QString rest = translation.mid(from);
  letters += lettersIn(rest);
  expression += QRegularExpression::escape(rest);
  if (letters < 3) {
    return QRegularExpression();
  }
  return QRegularExpression(QRegularExpression::anchoredPattern(expression),
                            QRegularExpression::DotMatchesEverythingOption);
}

// composedOfTexts with `known` telling a text the catalogues gave.
bool composedOf(const QString& text, const std::function<bool(const QString&)>& known, int depth) {
  const QString trimmed = text.trimmed();
  if (trimmed.isEmpty()) {
    return false;
  }
  if (known(trimmed)) {
    return true;
  }
  QString capital = trimmed;
  capital[0] = capital.at(0).toUpper();
  if (capital != trimmed && known(capital)) {
    return true;
  }
  if (depth >= 4) {
    return false;
  }
  const auto allComposed = [&known, depth](const QStringList& parts) {
    if (parts.size() < 2) {
      return false;
    }
    for (const QString& part : parts) {
      if (!composedOf(part, known, depth + 1)) {
        return false;
      }
    }
    return true;
  };
  if (allComposed(trimmed.split(QLatin1Char('\n'), Qt::SkipEmptyParts))) {
    return true;
  }
  const qsizetype colon = trimmed.indexOf(QStringLiteral(": "));
  if (colon > 0 && composedOf(trimmed.left(colon), known, depth + 1) &&
      composedOf(trimmed.mid(colon + 2), known, depth + 1)) {
    return true;
  }
  QStringList sentences;
  qsizetype start = 0;
  for (qsizetype end = trimmed.indexOf(QStringLiteral(". ")); end >= 0;
       end = trimmed.indexOf(QStringLiteral(". "), start)) {
    sentences << trimmed.mid(start, end + 1 - start);
    start = end + 2;
  }
  sentences << trimmed.mid(start);
  return allComposed(sentences);
}

// A catalogue of MitCad's: `primary` looks a text up in its own context;
// the other, installed before Qt's own catalogue so that Qt's texts take
// Qt's translation first, in the context-free part. Both note the English
// source of what they translate.
// English's plural forms (mitcad_en.qm, mitcad#1756) note no misses: every
// other text is English already.
class Catalogue : public QTranslator {
 public:
  explicit Catalogue(bool primary, bool notesMisses = true) : m_primary(primary), m_notesMisses(notesMisses) {}

  QString translate(const char* context, const char* source, const char* disambiguation = nullptr,
                    int n = -1) const override {
    if (source == nullptr || *source == '\0') {
      return QString();
    }
    QString text;
    if (m_primary) {
      text = QTranslator::translate(context, source, disambiguation, n);
    } else if (context == nullptr ||
               (std::strcmp(context, "QShortcut") != 0 && std::strcmp(context, "QKeySequence") != 0 &&
                std::strcmp(context, kNameContext) != 0)) {
      // Not the names of keys: a shortcut's text is Qt's, never a word of
      // MitCad's that happens to be the same.
      text = QTranslator::translate(kAnyContext, source, disambiguation, n);
    }
    LanguageState& current = state();
    if (!m_primary && m_notesMisses && current.logMisses) {
      // Asked only when the catalogue in its contexts had no translation: a
      // text found here was found without its context (mitcad#1472).
      const QString key = QStringLiteral("%1: %2: %3")
                              .arg(text.isEmpty() ? QStringLiteral("Untranslated") : QStringLiteral("Fallback"),
                                   QString::fromUtf8(context ? context : ""), QString::fromUtf8(source));
      bool first = false;
      {
        QMutexLocker lock(&current.mutex);
        first = !current.missed.contains(key);
        current.missed.insert(key);
      }
      // Outside the lock: the log's handlers may translate texts too.
      if (first) {
        qDebug().noquote() << key;
      }
    }
    if (text.isEmpty()) {
      return text;
    }
    const QString english = QString::fromUtf8(source);
    QMutexLocker lock(&current.mutex);
    if (text != english) {
      current.sources.insert(text, english);
      if (current.logMisses && text.contains(placeholderExpression()) && !current.patternTexts.contains(text)) {
        current.patternTexts.insert(text);
        QRegularExpression pattern = patternOf(text);
        if (!pattern.pattern().isEmpty()) {
          current.patterns.append(std::move(pattern));
        }
      }
    } else {
      current.sameAsSource.insert(text);
    }
    return text;
  }

 private:
  bool m_primary;
  bool m_notesMisses;
};

// A lookup's field as the recorded list writes it: a tab, a line end and a
// backslash escaped, so that each lookup is one line of tab-separated
// fields.
QByteArray recordedField(const char* text) {
  QByteArray field;
  for (const char* c = text; c != nullptr && *c != '\0'; ++c) {
    switch (*c) {
      case '\\':
        field += "\\\\";
        break;
      case '\t':
        field += "\\t";
        break;
      case '\n':
        field += "\\n";
        break;
      case '\r':
        field += "\\r";
        break;
      default:
        field += *c;
    }
  }
  return field;
}

// The main Enter key's name (enterKeyTranslator): Qt looks the keys' names
// up in the context QShortcut.
class EnterKeyName : public QTranslator {
 public:
  explicit EnterKeyName(QString name) : m_name(std::move(name)) {}

  // Never empty: Qt asks a translator however few messages it has.
  bool isEmpty() const override { return false; }

  QString translate(const char* context, const char* source, const char* /*disambiguation*/ = nullptr,
                    int /*n*/ = -1) const override {
    const bool enter = context != nullptr && source != nullptr && std::strcmp(context, "QShortcut") == 0 &&
                       std::strcmp(source, "Return") == 0;
    return enter ? m_name : QString();
  }

 private:
  QString m_name;
};

#ifdef Q_OS_MACOS
// Qt's Cocoa application menu still asks for its old English label, even
// when the Settings action has the current macOS name.
class MacSettingsMenuName : public QTranslator {
 public:
  bool isEmpty() const override { return false; }

  QString translate(const char* context, const char* source, const char*, int) const override {
    if (context != nullptr && source != nullptr && std::strcmp(context, "MAC_APPLICATION_MENU") == 0 &&
        std::strcmp(source, "Preferences...") == 0) {
      return QStringLiteral("Settings…");
    }
    return {};
  }
};
#endif

// The recorder of the translation lookups (MITCAD_RECORD_LOOKUPS,
// mitcad#2755): installed last, so asked first, it writes each lookup it has
// not seen before and gives no translation, so that the catalogues below it
// answer as without it. Whether the language's catalogue has the text it
// asks its own plain copy of that catalogue, which notes and logs nothing.
class LookupRecorder : public QTranslator {
 public:
  LookupRecorder(const QString& path, const QString& catalogue) : m_file(path) {
    m_open = m_file.open(QIODevice::WriteOnly | QIODevice::Truncate);
    m_haveCatalogue = !catalogue.isEmpty() && m_catalogue.load(catalogue);
  }

  bool isOpen() const { return m_open; }

  // Never empty: Qt asks a translator however few messages it has.
  bool isEmpty() const override { return false; }

  QString translate(const char* context, const char* source, const char* disambiguation = nullptr,
                    int n = -1) const override {
    if (!m_open || source == nullptr || *source == '\0') {
      return QString();
    }
    QByteArray line = recordedField(context);
    line += '\t';
    line += recordedField(source);
    line += '\t';
    line += recordedField(disambiguation);
    QMutexLocker lock(&m_mutex);
    if (m_seen.contains(line)) {
      return QString();
    }
    m_seen.insert(line);
    const char* found = "-";
    if (m_haveCatalogue) {
      found = "missing";
      if (!m_catalogue.translate(context, source, disambiguation, n).isEmpty()) {
        found = "found";
      } else if ((context == nullptr ||
                  (std::strcmp(context, "QShortcut") != 0 && std::strcmp(context, "QKeySequence") != 0 &&
                   std::strcmp(context, kNameContext) != 0)) &&
                 !m_catalogue.translate(kAnyContext, source, disambiguation, n).isEmpty()) {
        // As the context-free part of Catalogue would find it.
        found = "without-context";
      }
    }
    line += '\t';
    line += found;
    line += '\n';
    // Written at once, so that a walk that ends in a crash keeps what it
    // looked up until then.
    m_file.write(line);
    m_file.flush();
    return QString();
  }

 private:
  // Recursive: a text asked while a line is written (a message of the file's)
  // is recorded, not waited for.
  mutable QRecursiveMutex m_mutex;
  mutable QFile m_file;
  mutable QSet<QByteArray> m_seen;
  QTranslator m_catalogue;
  bool m_open = false;
  bool m_haveCatalogue = false;
};

// "fi", "fi_FI", "fi-FI" and the like as the codes to look for, the most
// specific first ("pt_BR", then "pt"). A tag with a script, as systems
// name Chinese ("zh-Hans-CN", "zh-Hans"), is also looked for as its
// language and region without the script ("zh_CN"; mitcad#2650), the
// region the script's usual one where the tag names none or a Chinese
// tag names a region that usually uses the other script. The region is
// matched in capitals, the script with its first letter ("zh_cn" is zh_CN).
QStringList codesFor(const QString& tag) {
  QString code = tag.trimmed();
  code.replace(QLatin1Char('-'), QLatin1Char('_'));
  QStringList parts = code.split(QLatin1Char('_'), Qt::SkipEmptyParts);
  QStringList codes;
  if (parts.isEmpty()) {
    return codes;
  }
  parts.front() = parts.front().toLower();
  for (qsizetype i = 1; i < parts.size(); ++i) {
    if (parts.at(i).size() == 2) {
      parts[i] = parts.at(i).toUpper();
    } else if (parts.at(i).size() == 4) {
      parts[i] = parts.at(i).left(1).toUpper() + parts.at(i).mid(1).toLower();
    }
  }
  const QString language = parts.front();
  codes << parts.join(QLatin1Char('_'));
  const bool script = parts.size() > 1 && parts.at(1).size() == 4;
  if (script) {
    const QLocale scriptLocale(parts.mid(0, 2).join(QLatin1Char('_')));
    if (parts.size() > 2) {
      const QString regionalCode = language + QLatin1Char('_') + parts.at(2);
      // Chinese catalogues use regions as codes. A user's explicit script
      // controls the choice when their region usually uses the other script.
      if (language != QLatin1String("zh") || QLocale(regionalCode).script() == scriptLocale.script()) {
        codes << regionalCode;
      }
    }
    if (parts.size() == 2 || language == QLatin1String("zh")) {
      codes << scriptLocale.name();
    }
  }
  if (parts.size() > 1) {
    codes << language;
  }
  codes.removeDuplicates();
  return codes;
}

// The available code a tag names, "en" for English, or empty.
QString matchCode(const QString& tag, const QStringList& available) {
  for (const QString& code : codesFor(tag)) {
    if (code == kEnglish) {
      return kEnglish;
    }
    if (available.contains(code)) {
      return code;
    }
  }
  return QString();
}

QString catalogueName(const QString& code) { return QStringLiteral("mitcad_%1.qm").arg(code); }

// The folders the catalogues may be in, in the order they are searched.
QStringList translationsFolders() {
  const QDir executable(runningProgramFolder());
  QStringList folders;
  // The macOS test bundle has only the shipped catalogues. Its pseudo-language
  // run uses the build's catalogue directory while the driver is active.
  const QString testFolder = qEnvironmentVariable("MITCAD_TEST_TRANSLATIONS_DIR");
  if (!testFolder.isEmpty() && !qEnvironmentVariableIsEmpty("MITCAD_TEST_INPUT")) {
    folders << testFolder;
  }
  // Beside the executable (a build tree, the Windows installer), in an
  // installed tree's share folder (the AppImage), in a macOS bundle's
  // resources: where the annotations' lettering is too.
  folders << executable.filePath(QStringLiteral("translations"))
          << executable.filePath(QStringLiteral("../share/mitcad/translations"))
          << executable.filePath(QStringLiteral("../Resources/translations"));
  for (QString& folder : folders) {
    folder = QDir::cleanPath(QDir(folder).absolutePath());
  }
  return folders;
}

} // namespace

QString languagePreference() { return QSettings().value(kLanguageKey).toString(); }

void setLanguagePreference(const QString& code) {
  if (code.isEmpty()) {
    QSettings().remove(kLanguageKey);
  } else {
    QSettings().setValue(kLanguageKey, code);
  }
}

QString translationsFolder() {
  for (const QString& folder : translationsFolders()) {
    const QDir dir(folder);
    if (dir.exists() && !dir.entryList({QStringLiteral("mitcad_*.qm")}, QDir::Files).isEmpty()) {
      return folder;
    }
  }
  return QString();
}

QList<InterfaceLanguage> availableLanguages() {
  QList<InterfaceLanguage> languages{{kEnglish, QString::fromLatin1(kOwnName)}};
  const QString folder = translationsFolder();
  if (folder.isEmpty()) {
    return languages;
  }
  const QStringList files = QDir(folder).entryList({QStringLiteral("mitcad_*.qm")}, QDir::Files, QDir::Name);
  for (const QString& file : files) {
    const QString code = file.mid(7, file.size() - 7 - 3);
    if (code.isEmpty() || code == kEnglish) {
      continue;
    }
    QTranslator catalogue;
    QString name;
    if (catalogue.load(QDir(folder).filePath(file))) {
      name = catalogue.translate(kNameContext, kOwnName);
    }
    if (name.isEmpty()) {
      // A catalogue without its own name: the system's name of the
      // language, else its code.
      const QLocale locale(code);
      name = locale.language() != QLocale::C ? locale.nativeLanguageName() : code;
      if (!name.isEmpty()) {
        name[0] = name.at(0).toUpper();
      }
    }
    languages.append({code, name});
  }
  return languages;
}

LanguageChoice chooseLanguage(const QString& option, const QString& environment, const QString& preference,
                              const QStringList& systemLanguages, const QStringList& available) {
  const auto given = [&available](const QString& tag, const QString& reason) {
    const QString code = matchCode(tag, available);
    if (code.isEmpty()) {
      return LanguageChoice{kEnglish, QStringLiteral("%1; no catalogue for %2").arg(reason, tag)};
    }
    return LanguageChoice{code, reason};
  };
  if (!option.trimmed().isEmpty()) {
    return given(option, QStringLiteral("--language"));
  }
  if (!environment.trimmed().isEmpty()) {
    return given(environment, QStringLiteral("MITCAD_LANGUAGE"));
  }
  const QString stored = preference.trimmed();
  QString note;
  if (!stored.isEmpty() && stored != QLatin1String("auto")) {
    const QString code = matchCode(stored, available);
    if (!code.isEmpty()) {
      return {code, QStringLiteral("preference")};
    }
    note = QStringLiteral("; no catalogue for the preference %1").arg(stored);
  }
  // Automatic: the system's first UI language when MitCad has it, else
  // English (not a later language of the list: a user who reads Swedish
  // first and Finnish second gets English, as the rest of the system
  // falls back to).
  const QString first = systemLanguages.isEmpty() ? QString() : systemLanguages.first();
  const QString code = matchCode(first, available);
  const QString reason = QStringLiteral("automatic: the system's first language is %1%2")
                             .arg(first.isEmpty() ? QStringLiteral("unknown") : first, note);
  return {code.isEmpty() ? kEnglish : code, reason};
}

std::unique_ptr<QTranslator> enterKeyTranslator() {
  return std::make_unique<EnterKeyName>(QCoreApplication::translate("QShortcut", "Enter"));
}

QString startInterfaceLanguage(const QString& option) {
  LanguageState& current = state();
  current.logMisses = qEnvironmentVariableIntValue("MITCAD_LOG_UNTRANSLATED") != 0;
  QStringList available;
  for (const InterfaceLanguage& language : availableLanguages()) {
    if (language.code != kEnglish) {
      available << language.code;
    }
  }
  const LanguageChoice choice = chooseLanguage(option, qEnvironmentVariable("MITCAD_LANGUAGE"), languagePreference(),
                                               QLocale::system().uiLanguages(), available);
  QString code = choice.code;
  QString reason = choice.reason;
  const QDir folder(translationsFolder());
  // English's plural forms (mitcad#1756) in every language, asked last:
  // "1 degree of freedom", "17 degrees of freedom" where the source says
  // "degree(s)", also for a text another language has not translated yet.
  {
    auto anyContext = std::make_unique<Catalogue>(false, false);
    auto primary = std::make_unique<Catalogue>(true, false);
    const QString file = folder.filePath(catalogueName(kEnglish));
    if (QFileInfo::exists(file) && anyContext->load(file) && primary->load(file)) {
      QCoreApplication::installTranslator(anyContext.release());
      QCoreApplication::installTranslator(primary.release());
    }
  }
  if (code != kEnglish) {
    // The context-free part first, then Qt's own catalogue, then the
    // catalogue in its contexts: the last installed is asked first.
    auto anyContext = std::make_unique<Catalogue>(false);
    auto primary = std::make_unique<Catalogue>(true);
    const QString file = folder.filePath(catalogueName(code));
    if (anyContext->load(file) && primary->load(file)) {
      QCoreApplication::installTranslator(anyContext.release());
      auto qt = std::make_unique<QTranslator>();
      const QString qtFile = folder.filePath(QStringLiteral("qtbase_%1.qm").arg(code));
      // Said in the log (mitcad#2753): without Qt's catalogue Qt's own
      // texts (its file dialog's labels) stay English, and the language
      // walks name that cause.
      if (QFileInfo::exists(qtFile) && qt->load(qtFile)) {
        QCoreApplication::installTranslator(qt.release());
        qInfo().noquote() << QStringLiteral("Language: Qt's catalogue %1 loaded").arg(QFileInfo(qtFile).fileName());
      } else {
        qInfo().noquote() << QStringLiteral("Language: Qt's catalogue %1 not loaded (%2)")
                                 .arg(QFileInfo(qtFile).fileName(),
                                      QFileInfo::exists(qtFile) ? QStringLiteral("it did not load")
                                                                : QStringLiteral("not in %1").arg(folder.path()));
      }
      QCoreApplication::installTranslator(primary.release());
    } else {
      reason = QStringLiteral("%1; %2 did not load").arg(reason, file);
      code = kEnglish;
    }
  }
  QCoreApplication::installTranslator(enterKeyTranslator().release());
#ifdef Q_OS_MACOS
  if (code == kEnglish) {
    auto* settingsMenuName = new MacSettingsMenuName;
    settingsMenuName->setParent(QCoreApplication::instance());
    QCoreApplication::installTranslator(settingsMenuName);
  }
#endif
  current.code = code;
  // Only English is there to choose then, whatever the preference: where
  // the catalogues were looked for (mitcad#7064).
  if (translationsFolder().isEmpty()) {
    reason += QStringLiteral("; no catalogue folder found, searched %1")
                  .arg(translationsFolders().join(QStringLiteral(", ")));
  }
  qInfo().noquote() << QStringLiteral("Language: %1 (%2)").arg(code, reason);
  // The command walk's record of every lookup (mitcad#2755): installed last,
  // so asked before every catalogue.
  const QString lookups = qEnvironmentVariable("MITCAD_RECORD_LOOKUPS");
  if (!lookups.isEmpty()) {
    auto recorder =
        std::make_unique<LookupRecorder>(lookups, code != kEnglish ? folder.filePath(catalogueName(code)) : QString());
    if (recorder->isOpen()) {
      QCoreApplication::installTranslator(recorder.release());
      qInfo().noquote() << QStringLiteral("Language: the translation lookups recorded in %1").arg(lookups);
    } else {
      qWarning().noquote() << QStringLiteral("Language: the translation lookups cannot be recorded in %1").arg(lookups);
    }
  }
  return code;
}

QString interfaceLanguage() { return state().code; }

bool logUntranslatedTexts() { return state().logMisses; }

QString englishText(const QString& shown) {
  LanguageState& current = state();
  QMutexLocker lock(&current.mutex);
  return current.sources.value(shown, shown);
}

bool translatedText(const QString& shown) {
  LanguageState& current = state();
  QMutexLocker lock(&current.mutex);
  return current.sources.contains(shown) || current.sameAsSource.contains(shown);
}

QString choiceText(const QString& label) {
  // A label the definition translated already is shown as it is, also one
  // translated as its English word (translatedText, mitcad#2651).
  if (translatedText(label)) {
    return label;
  }
  const QByteArray source = label.toUtf8();
  return QCoreApplication::translate(kChoiceContext, source.constData());
}

QString catalogueText(const QString& file, const char* context, const char* source) {
  Catalogue primary(true);
  Catalogue anyContext(false);
  if (!primary.load(file) || !anyContext.load(file)) {
    return QString();
  }
  const QString text = primary.translate(context, source);
  return text.isEmpty() ? anyContext.translate(context, source) : text;
}

bool interfaceComposed(const QString& text) {
  LanguageState& current = state();
  QMutexLocker lock(&current.mutex);
  if (current.code == kEnglish) {
    return false;
  }
  return composedOf(
      text,
      [&current](const QString& part) {
        if (current.sources.contains(part)) {
          return true;
        }
        for (const QRegularExpression& pattern : current.patterns) {
          if (pattern.match(part).hasMatch()) {
            return true;
          }
        }
        return false;
      },
      0);
}

bool composedOfTexts(const QString& text, const QSet<QString>& texts, const QStringList& patterns) {
  QList<QRegularExpression> expressions;
  for (const QString& translation : patterns) {
    QRegularExpression pattern = patternOf(translation);
    if (!pattern.pattern().isEmpty()) {
      expressions.append(std::move(pattern));
    }
  }
  return composedOf(
      text,
      [&texts, &expressions](const QString& part) {
        if (texts.contains(part)) {
          return true;
        }
        for (const QRegularExpression& pattern : expressions) {
          if (pattern.match(part).hasMatch()) {
            return true;
          }
        }
        return false;
      },
      0);
}

} // namespace mitcad
