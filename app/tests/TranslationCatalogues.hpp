// SPDX-License-Identifier: MIT
// What the tests of the build's compiled catalogues share (the
// translation_*.cpp of app.unit): a catalogue loaded once in the run, the
// languages of languages.txt, a check that names its file and line, and a
// table of names each checked in every context that shows it. A test file
// keeps its tables and its own rules:
//
//   namespace {
//   mitcad::tests::CatalogueChecks checks("translation_my_subject.cpp");
//   void mySubject() {
//     if (const QTranslator* catalogue = CATALOGUE(QStringLiteral("sk"))) {
//       CHECK(catalogue->translate("Choice", "Fine") == QStringLiteral("Jemné"),
//             QStringLiteral("sk: Fine is Jemné"));
//     }
//   }
//   } // namespace
//   int translationMySubjectTests() {
//     return checks.run([] { mySubject(); });
//   }
//   MITCAD_UNIT_TEST(translationMySubjectTests);
//
// The catalogues are in MITCAD_TEST_TRANSLATIONS_DIR; a build without them
// has nothing to check and says so. A file that uses languageCodes() sets
// MITCAD_TEST_LANGUAGES_LIST in its unit/<file>.cmake.
#pragma once

#include <cstddef>
#include <cstdio>
#include <map>
#include <memory>
#include <utility>

#include <QDir>
#include <QFile>
#include <QIODevice>
#include <QString>
#include <QStringList>
#include <QTranslator>

namespace mitcad::tests {

// The folder of the compiled catalogues; empty in a build without them.
inline QString cataloguesFolder() {
#ifdef MITCAD_TEST_TRANSLATIONS_DIR
  return QStringLiteral(MITCAD_TEST_TRANSLATIONS_DIR);
#else
  return {};
#endif
}

// The languages of languages.txt, without English's plural forms (en).
inline QStringList languageCodes() {
  QStringList codes;
#ifdef MITCAD_TEST_LANGUAGES_LIST
  QFile list(QStringLiteral(MITCAD_TEST_LANGUAGES_LIST));
  if (list.open(QIODevice::ReadOnly)) {
    const QStringList lines = QString::fromUtf8(list.readAll()).split(QLatin1Char('\n'));
    for (const QString& line : lines) {
      // "de 120  # note": the code, its count, a comment.
      const QString code = line.section(QLatin1Char('#'), 0, 0).simplified().section(QLatin1Char(' '), 0, 0);
      if (!code.isEmpty() && code != QLatin1String("en")) {
        codes << code;
      }
    }
  }
#endif
  return codes;
}

// A name in a language: the contexts that show it (the first one's
// translation is the one the others must equal) and the words, in lower
// case, of the sense it had.
struct CatalogueName {
  const char* code;
  const char* source;
  const char* contexts[3];
  const char* wrong[3];
};

// The checks of one test file.
class CatalogueChecks {
public:
  explicit CatalogueChecks(const char* file) : m_file(file) {}

  // The file's entry point: its number of failed checks.
  template <typename Tests>
  int run(Tests tests) {
    if (cataloguesFolder().isEmpty()) {
      std::fprintf(stderr, "%s: note: the build has no catalogues; nothing to check\n", m_file);
      return 0;
    }
    m_failures = 0;
    tests();
    return m_failures;
  }

  void check(int line, bool condition, const QString& what) {
    if (!condition) {
      std::fprintf(stderr, "%s:%d: check failed: %s\n", m_file, line, what.toUtf8().constData());
      ++m_failures;
    }
  }

  // The catalogue of the language `code`, loaded once in the run; null,
  // with a failed check, when it does not load.
  QTranslator* catalogue(int line, const QString& code) {
    static std::map<QString, std::unique_ptr<QTranslator>> loaded;
    std::unique_ptr<QTranslator>& kept = loaded[code];
    if (kept == nullptr) {
      auto translator = std::make_unique<QTranslator>();
      if (translator->load(QDir(cataloguesFolder()).filePath(QStringLiteral("mitcad_%1.qm").arg(code)))) {
        kept = std::move(translator);
      }
    }
    check(line, kept != nullptr, QStringLiteral("%1: the catalogue loads").arg(code));
    return kept.get();
  }

  // Each name translated in every context, the same in all of them and
  // without the words of its old sense; named for what it `verb` ("does" or
  // "is"), for the message.
  template <std::size_t N>
  void names(int line, const CatalogueName (&table)[N], const char* verb) {
    for (const CatalogueName& name : table) {
      const QString code = QString::fromLatin1(name.code);
      const QString source = QString::fromUtf8(name.source);
      const QTranslator* translator = catalogue(line, code);
      if (translator == nullptr) {
        continue;
      }
      const QString first = translator->translate(name.contexts[0], name.source);
      for (const char* context : name.contexts) {
        if (context == nullptr) {
          break;
        }
        const QString shown = translator->translate(context, name.source);
        check(line, !shown.isEmpty() && shown != source,
              QStringLiteral("%1: %2 is translated in %3").arg(code, source, QString::fromLatin1(context)));
        check(line, shown == first,
              QStringLiteral("%1: %2 reads the same in %3 (\"%4\") as in %5 (\"%6\")")
                  .arg(code, source, QString::fromLatin1(context), shown, QString::fromLatin1(name.contexts[0]),
                       first));
        for (const char* wrong : name.wrong) {
          if (wrong == nullptr) {
            break;
          }
          check(line, !shown.toLower().contains(QString::fromUtf8(wrong)),
                QStringLiteral("%1: %2 is named for what it %3, not \"%4\"")
                    .arg(code, source, QString::fromLatin1(verb), shown));
        }
      }
    }
  }

private:
  const char* m_file;
  int m_failures = 0;
};

} // namespace mitcad::tests

// For the test file's `checks`: a condition and what it says, a language's
// catalogue, and a table of names, each with the line it stands on.
#define CHECK(...) checks.check(__LINE__, __VA_ARGS__)
#define CATALOGUE(code) checks.catalogue(__LINE__, code)
#define CHECK_NAMES(table, verb) checks.names(__LINE__, table, verb)
