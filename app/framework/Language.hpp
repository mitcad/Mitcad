// SPDX-License-Identifier: MIT
#pragma once

#include <QList>
#include <QSet>
#include <QString>
#include <QStringList>
#include <QTranslator>

#include <memory>

namespace mitcad {

// The interface language (mitcad#1460, mitcad#1284; docs/translations.md).
// English is the source language of every text; its own catalogue
// mitcad_en.qm has only its plural forms (mitcad#1756: "1 degree of
// freedom", "17 degrees of freedom" for the source's "degree(s)"), and is
// no language to choose. Another language is the Qt Linguist catalogue
// mitcad_<code>.qm in the
// translations folder (beside the executable in a build tree and the
// Windows installer, share/mitcad/translations in the AppImage,
// Resources/translations in a macOS bundle), with Qt's own qtbase_<code>.qm
// for its standard dialogs and buttons where Qt has one. Adding a language
// is data: its .ts file and its line in app/translations/languages.txt; the
// code lists what was built.

// A language that can be chosen: its code ("fi") and its name in itself
// ("Suomi"), which its catalogue carries (the message "English" of the
// context "LanguageName").
struct InterfaceLanguage {
  QString code;
  QString nativeName;
};

// The setting interface/language: "" (Automatic, also when absent), "en"
// or a language's code.
QString languagePreference();
void setLanguagePreference(const QString& code);

// The folder whose mitcad_<code>.qm files are the languages there are; empty
// when there is none (the start-up's Language: line then names the folders
// searched). From the running program's own folder (framework/ProgramFile.hpp).
QString translationsFolder();

// English first, then every language whose catalogue is in the
// translations folder, by code.
QList<InterfaceLanguage> availableLanguages();

// The language to start in, and why (the start-up's Language: line):
// `option` (--language, "" when not given), else `environment`
// (MITCAD_LANGUAGE), else the preference, else Automatic: the system's
// first UI language (`systemLanguages`, as QLocale::uiLanguages gives them)
// when it is one of `available`, otherwise English. A code that is not
// available is English, with the reason saying so.
struct LanguageChoice {
  QString code;   // "en" or an available language's code
  QString reason; // "--language", "MITCAD_LANGUAGE", "preference", "automatic: ..."
};
LanguageChoice chooseLanguage(const QString& option, const QString& environment, const QString& preference,
                              const QStringList& systemLanguages, const QStringList& available);

// At start, after the QApplication exists and before any window: the
// catalogues of the chosen language installed (English only its plural
// forms, which every language has below its own) and
// "Language: <code> (<reason>)" logged, after "Language: Qt's catalogue
// qtbase_<code>.qm loaded" (or "not loaded" and why) for a language other
// than English. `option` is --language's value.
// With MITCAD_RECORD_LOOKUPS naming a file (the command walk, mitcad#2755,
// docs/translations.md "The lookup check"), every text the application then
// asks the catalogues for is written there once, in any language, English
// too: "<context>\t<source>\t<disambiguation>\t<found>", tabs, line ends
// and backslashes in a field written \t, \n, \r and \\, <found> one of
// `found` (the language's catalogue has it in its context),
// `without-context` (only its context-free copy has it), `missing` and `-`
// (no catalogue of the language: English).
// Returns the code in use.
QString startInterfaceLanguage(const QString& option);

// Gives the main Enter key the one name the interface has for it, "Enter"
// (mitcad#7257), as every hint, the Keyboard and Mouse Overview and the
// numeric keypad's key write it: Qt names it "Return" where the system has
// no sign for it, so a menu said Ctrl+Return where a hint said Ctrl+Enter.
// Installed by startInterfaceLanguage over the catalogues, it answers for
// that one name with the word the language in use has for Enter when it is
// made. macOS shows the key's sign, which is no word and stays.
std::unique_ptr<QTranslator> enterKeyTranslator();

// The code of the language in use ("en" before startInterfaceLanguage).
QString interfaceLanguage();

// Whether texts left untranslated are logged (MITCAD_LOG_UNTRANSLATED=1,
// read by startInterfaceLanguage): the catalogues' `Untranslated:` lines
// and the model's messages' (ModelMessages.hpp).
bool logUntranslatedTexts();

// The English source of a text the installed catalogue translated (a
// command's name in the command search, which also finds the English
// names); the text itself when it was not translated.
QString englishText(const QString& shown);

// Whether the installed catalogue translated `shown`, also as the very
// text of its English source (French "Horizontal", mitcad#2651), which
// englishText cannot tell from a text left English.
bool translatedText(const QString& shown);

// Loads a catalogue as startInterfaceLanguage does and gives its
// translation of the message `source` of `context` (empty when it has none),
// for tests; also through its context-free part, as the application looks
// a text up.
QString catalogueText(const QString& file, const char* context, const char* source);

// The context a fixed choice's label is translated in (mitcad#1460,
// docs/translations.md "Fixed choices"): its definition gives it in English
// and marks it QT_TRANSLATE_NOOP("Choice", "…").
inline constexpr const char* kChoiceContext = "Choice";

// A fixed choice's label as the command panels show it (mitcad#2737): a
// label given in English translated in the context Choice; one its
// definition translated already (a run-time text, such as a design's name
// or a text made with arg()) as it is. Also for the label shown outside the
// panel (a note naming the choice made).
QString choiceText(const QString& label);
// Whether `text` is already in the interface language, made of texts the
// installed catalogues gave (mitcad#2753): a status line composed by the
// application ("Let Hang: select item." as "<command>: <prompt>", a
// translation with its %1 filled in), which is no model message left
// English. Known only while untranslated texts are logged
// (logUntranslatedTexts): the catalogues note their translations with
// placeholders then.
bool interfaceComposed(const QString& text);

// The rule of interfaceComposed with what the catalogues gave as arguments,
// for tests: `texts` are translations as they are shown, `patterns`
// translations with placeholders (%1 to %99, %n) whose values may be any
// text. A text is composed when it is one of them (also with its first
// letter in capitals: a prompt after "<command>: " starts in small
// letters), or its parts are: the parts before and after its first ": ",
// its lines, or its sentences (". " ends one).
bool composedOfTexts(const QString& text, const QSet<QString>& texts, const QStringList& patterns);

} // namespace mitcad
