// SPDX-License-Identifier: MIT
//
// Keeps the user-facing texts to the UI conventions (docs/ui-conventions.md,
// "The check"; mitcad#852, mitcad#1045): no "..." for the ellipsis, the
// program's name MitCad and not Mitcad, "›" and not " > " between the
// levels of a menu path, none of the retired terms and no British spelling;
// short prepositions, articles and conjunctions in lower case inside Title
// Case ("Save as Mesh", not "Save As Mesh"); "×" in sizes and "°" in angles
// of the app's texts; no user-facing AppKit literal outside the system menu
// items; no '{x}' quoting in the Rust messages; and no
// SelectionItem::logDescription() (internal names and ids, mitcad#1741) in
// a text a person sees: inside a tr() text's .arg() chain or a text
// setter's arguments (kTextSinks); and no count put in with .arg() before a
// bracketed plural ("%1 face(s)", mitcad#1758) in the app's texts: %n.
//
//   mitcad-check-ui-strings DIR|FILE.md...
//                                  scans the .cpp, .hpp, .mm and .rs files
//                                  under each DIR (folders named tests, bin,
//                                  model-tests, model-testkit and fuzz left
//                                  out) and each Markdown file; prints every
//                                  text that breaks a rule as file:line and
//                                  fails if any
//   mitcad-check-ui-strings ... --spelling DIR|FILE.md...
//                                  scans the prose of each Markdown file after
//                                  --spelling, and of each one under a DIR
//                                  there, for the British spellings only
//                                  (a developer document, app/COMMANDS.md with
//                                  COMMANDS-2.md, COMMANDS-3.md and the folder
//                                  app/command-notes, mitcad#1478, mitcad#6632:
//                                  it names code, logs and keys
//                                  the other rules would read as UI texts);
//                                  under a DIR also the string literals of the
//                                  .cpp and .hpp files, for the same spellings
//                                  (the geometry's sources, mitcad#7228)
//   mitcad-check-ui-strings --self-test
//                                  checks the scan on planted sources
//
// The scan reads the source text, not the compiled program. In C++ and
// Objective-C++ it tokenises each file (comments and preprocessor lines left
// out, adjacent string literals joined) and takes the texts of tr("..."),
// QT_TR_NOOP("..."), translate("context", "...") and
// QT_TRANSLATE_NOOP("context", "..."), and the Objective-C literals @"..."
// except identifiers (a lower-case word without spaces, such as
// @"native.ribbon" or an SF Symbol's name). An Objective-C literal that reads
// as text (words with a space, or a capitalised word) is itself a finding
// (rule 10: the AppKit frontend takes its texts through tr()), unless it is
// one of kObjcAllowed: the system menu items and the titles code compares
// with. In Markdown it reads the prose: fenced code blocks, code spans, link
// targets, URLs and HTML tags left out. Texts built at run time and
// QStringLiteral texts are not seen. In Rust it reads the string literals of
// the sources (the item each #[cfg(test)] guards left out: a test module, a
// test helper, a field; the scan goes on after it) and finds a value quoted
// as '{x}' (rule 6: a name stands unquoted, a value that could be misread
// gets curly quotes).
//
// The spelling of the model's messages is read in their generated list
// (app/framework/ModelMessageTemplates.cpp, mitcad#7228), which has every
// message of the Rust sources and no log line, key or panic of theirs: a
// finding there is mended in the Rust source that has the text, and the list
// is written again (docs/translations.md, "The model's messages"). The
// geometry has no such list. All its literals are read, not only those of a
// throw statement, because a thrown text is often a constant or put together
// from pieces before the throw; only a single word in lower case is left out,
// as it is a role in a topological name or a key ("mitre").
//
// The descriptions of the MCP tools (core/mcp/src, mitcad#7233) are read for
// the spellings too: an assistant reads them, and its answers repeat their
// words. There all the literals are read as well (a description is often put
// together from pieces, and the instructions to the assistant stand beside
// them), but not a value or a key: a literal that is a single word in lower
// case, and a word in quotes inside a text ("\"corners\": \"mitre\"").
//
// A text that must keep a word the rules retire (a string of Qt's own
// translation context, a file format's own term) goes into kAllowed with
// its reason; a Rust string whose quotes belong to a syntax goes into
// kRustAllowed.

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstddef>
#include <cstring>
#include <filesystem>
#include <fstream>
#include <future>
#include <iostream>
#include <set>
#include <sstream>
#include <stdexcept>
#include <string>
#include <utility>
#include <vector>

namespace {

// Texts that keep a retired form, and why: the rule's name and a fragment of
// the text.
struct Allowed {
  const char* rule;
  const char* fragment;
  const char* reason;
};
const Allowed kAllowed[] = {
    {"\"...\"", "Show Details...", "QMessageBox's own source text, looked up in Qt's translations"},
    {"\"...\"", "Hide Details...", "QMessageBox's own source text, looked up in Qt's translations"},
    {"deg", "The value to key, like 30 deg or 12 mm", "an example of the expression typed in the field"},
    {"modelling", "\"Surface modelling\"", "a heading of core's API reference, quoted by its name in app/COMMANDS.md"},
    {"centre", "\"Corners and centre lines on drawing views\"",
     "a heading of core's API reference, quoted by its name in app/COMMANDS.md"},
    {"licence", "MitCad Part Library Licence", "a licence's own name (mitcad#6093)"},
    {"licence", "Choose a licence for the project: everyone will be able to see",
     "a sentence of the MitCad Cloud service, translated as the service sends it"},
    {"licence", "and its licence (LICENSE) can be saved in a library's project",
     "a sentence of the MitCad Cloud service, translated as the service sends it"},
    {"cancelled", "received, opened, cancelled or failed", "the states of a hand-over, words of the service's API"},
    {"metre", "MILLI METRE", "a length unit's name in an IFC file"},
    {"metre", "CENTI METRE", "a length unit's name in an IFC file"},
    {"metre", "build.mass_per_metre", "a stored key of a library's component"},
    {"optimisation", "infill optimisation", "a part of a stored result's fingerprint, not a message"},
    {"mitre", "corners is mitre, butt or none", "a stored value of a line frame's corners"},
    {"cancelled", "Result: cancelled (whether an item hung)", "a key of the flex_hang_cancel command's result"},
    {"organisation", "organisation has disabled", "words of an assistant's own error, matched in either spelling"},
};

// Objective-C literals that read as text but are not the frontend's own
// texts, matched whole.
struct ObjcAllowed {
  const char* text;
  const char* reason;
};
const ObjcAllowed kObjcAllowed[] = {
    {"Main Menu", "the main menu's title, which the system does not show"},
    {"Services", "a system menu item"},
    {"Hide Others", "a system menu item"},
    {"Show All", "a system menu item"},
    {"Hide MitCad", "a system menu item"},
    {"Quit MitCad", "a system menu item"},
    {"About MitCad", "the application menu's About item, whose title the code compares with"},
    {"Minimize", "a system menu item"},
    {"Zoom", "a system menu item"},
    {"Show Tab Bar", "a system window-tab menu item"},
    {"Show All Tabs", "a system window-tab menu item"},
    {"Merge All Windows", "a system window-tab menu item"},
    {"Bring All to Front", "a system menu item"},
    {"Cut", "a system menu item"},
    {"Copy", "a system menu item"},
    {"Paste", "a system menu item"},
    {"Select All", "a system menu item"},
    {"Edit", "the Edit menu's title, compared with to find its items"},
    {"Create", "a menu's title, compared with by the native test input"},
    {"Sketch", "a menu's title, compared with by the native test input"},
    {"Ag", "a sample of a font's letters, measured and not shown"},
    {"The design has no preview.", "the Quick Look extension's error to the system, which logs it and shows no text"},
    {"The file has no MitCad preview.", "the Quick Look extension's error to the system, which logs it and shows no text"},
};

// Rust strings whose quotes belong to a syntax, not to a message: the end
// of the file's path and a fragment of the string.
struct RustAllowed {
  const char* file;
  const char* fragment;
  const char* reason;
};
const RustAllowed kRustAllowed[] = {
    {"expr/src/format.rs", "'{}'", "an expression's text literal"},
    {"ifc/src/step.rs", "'{}'", "a STEP file's string"},
    {"print-keys/src/lib.rs", "'{text}'", "a slicer key's text value as its file writes it"},
    {"import-ifc/src/report.rs", "'{}'", "the import report quotes the names as the IFC file stores them"},
    {"import-ifc/src/lib.rs", "#{id} {} '{}'", "a comparison line of the IFC import's log"},
};

// Short words that Title Case keeps in lower case inside a label.
const std::set<std::string> kSmallWords = {
    "a",  "an",   "the",  "and", "but", "or",   "nor",  "as",  "at",  "by",  "for",
    "from", "in", "into", "of",  "on",  "onto", "per",  "to",  "via", "with",
};

// Retired terms, matched as they are written (docs/ui-conventions.md).
const char* const kRetired[] = {
    "Library Parts",     "Part Picker",      "Part picker",     "part picker",    "Linear Part",
    "Derived Part",      "Parts List",       "Parts list",      "parts list",     "History marker",
    "history marker",    "Fully defined",    "fully defined",   "over-constrained", "datum plane",
    "Floating chrome",   "Search Commands",  "Change Parameters", "Save As DXF",
};

// Retired words, matched as whole words in any case: the British spellings,
// and "ribbon" (the toolbar), which the spelling-only scan leaves to the
// developer documents. A spelling of two words ("per cent", mitcad#7091) is
// found with white space between them, over two joined literals and over a
// line's end of a document too.
const std::set<std::string> kBritishSpellings = {
    "colour",     "colours",     "coloured",   "colouring",  "centre",     "centres",    "centred",
    "centreline", "analyse",     "analysed",   "analysing",  "optimise",   "optimised",  "optimisation",
    "recognised", "synchronises", "organisation", "ageing",
    "bevelled",   "bevelling",   "labelled",   "idealised",  "idealisation",
    "centring",   "metre",       "metres",     "millimetre", "millimetres", "centimetre", "centimetres",
    "kilometre",  "kilometres",  "licence",    "licences",   "cancelled",  "cancelling", "modelling",
    "modelled",   "favourite",   "favourites", "mitre",      "mitres",     "mitred",     "grey",
    "greys",      "greyed",      "behaviour",  "behaviours", "neighbour",  "neighbours", "catalogue",
    "catalogues", "aluminium",   "per cent",   "neighbouring",
};
const char* const kRetiredWord = "ribbon";
// What may stand between the two words of a spelling: white space, and the
// backslash that continues a literal on the next line.
const std::string kWordGap = " \t\r\n\\";

bool identStart(char c) {
  return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || c == '_';
}
bool identChar(char c) {
  return identStart(c) || (c >= '0' && c <= '9');
}
bool letter(char c) {
  return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z');
}

bool digit(char c) {
  return c >= '0' && c <= '9';
}
bool upperCase(char c) {
  return c >= 'A' && c <= 'Z';
}

// A Title Case label with a short word capitalised between two capitalised
// words: "Save As Mesh", "Pitch From Walls" (rule 1). A short word after
// another one ("With In Place") is a name's start, not a label's middle.
bool titleCaseSmallWord(const std::string& text) {
  struct Word {
    std::size_t start;
    std::size_t end;
  };
  std::vector<Word> words;
  for (std::size_t i = 0; i < text.size();) {
    if (!letter(text[i])) {
      ++i;
      continue;
    }
    std::size_t end = i;
    while (end < text.size() && letter(text[end])) {
      ++end;
    }
    words.push_back({i, end});
    i = end;
  }
  const auto lowered = [&text](const Word& w) {
    std::string out;
    for (std::size_t i = w.start; i < w.end; ++i) {
      out += static_cast<char>(std::tolower(static_cast<unsigned char>(text[i])));
    }
    return out;
  };
  for (std::size_t k = 1; k + 1 < words.size(); ++k) {
    const Word& previous = words[k - 1];
    const Word& middle = words[k];
    const Word& next = words[k + 1];
    if (middle.start != previous.end + 1 || text[previous.end] != ' ' || next.start != middle.end + 1 ||
        text[middle.end] != ' ') {
      continue;
    }
    if (!upperCase(text[middle.start]) || !kSmallWords.count(lowered(middle))) {
      continue;
    }
    bool rest = true; // "As", not "AS"
    for (std::size_t i = middle.start + 1; i < middle.end; ++i) {
      rest = rest && !upperCase(text[i]);
    }
    // Single letters around it are keys or letters ("W A S D"), not words.
    const bool words2 = previous.end - previous.start >= 2 && next.end - next.start >= 2;
    if (rest && words2 && upperCase(text[previous.start]) && !kSmallWords.count(lowered(previous)) &&
        upperCase(text[next.start])) {
      return true;
    }
  }
  return false;
}

// "deg" after a number: "between 0 and 90 deg" (rule 7: "°" for angles
// shown to the user; "deg" only in expressions).
bool degrees(const std::string& text) {
  for (std::size_t at = text.find("deg"); at != std::string::npos; at = text.find("deg", at + 1)) {
    const bool number = at > 0 && (digit(text[at - 1]) || (at > 1 && text[at - 1] == ' ' && digit(text[at - 2])));
    if (number && (at + 3 == text.size() || !letter(text[at + 3]))) {
      return true;
    }
  }
  return false;
}

// " x " between numbers or placeholders: "%1 x %2 mm" (rule 7: "×" in
// sizes). A designation without spaces ("M10x1.5") is not a size.
bool timesInSize(const std::string& text) {
  for (std::size_t at = text.find(" x "); at != std::string::npos; at = text.find(" x ", at + 1)) {
    if (at > 0 && digit(text[at - 1]) && at + 3 < text.size() && (digit(text[at + 3]) || text[at + 3] == '%')) {
      return true;
    }
  }
  return false;
}

// A count put into the text with .arg() before a word whose plural is in
// brackets: "%1 face(s)", "%2 thin region(s)" (rule 12, mitcad#1758). The
// brackets stay in every language; tr(text, comment, n) with %n gives the
// catalogues the count, and each language its own forms. Up to two words
// may stand between ("%1 hidden feature(s)"), none of them a short word:
// "%1 of the face(s)" is a name, not a count.
bool countedBracketedPlural(const std::string& text) {
  for (std::size_t at = text.find('%'); at != std::string::npos; at = text.find('%', at + 1)) {
    std::size_t i = at + 1;
    if (i < text.size() && text[i] == 'L') {
      ++i;
    }
    const std::size_t number = i;
    while (i < text.size() && digit(text[i])) {
      ++i;
    }
    if (i == number) {
      continue; // %n, %%, a percent sign
    }
    for (int between = 0; between < 3 && i < text.size() && text[i] == ' '; ++between) {
      const std::size_t start = ++i;
      while (i < text.size() && (letter(text[i]) || text[i] == '-')) {
        ++i;
      }
      if (i == start) {
        break;
      }
      for (const char* ending : {"(s)", "(es)", "(ies)"}) {
        if (text.compare(i, std::strlen(ending), ending) == 0 && letter(text[i - 1])) {
          return true;
        }
      }
      std::string lowered;
      for (std::size_t k = start; k < i; ++k) {
        lowered += static_cast<char>(std::tolower(static_cast<unsigned char>(text[k])));
      }
      if (kSmallWords.count(lowered)) {
        break;
      }
    }
  }
  return false;
}

// Whether kAllowed lets `text` keep what `rule` retires.
bool allowedText(const std::string& rule, const std::string& text) {
  for (const Allowed& allowed : kAllowed) {
    if (rule == allowed.rule && text.find(allowed.fragment) != std::string::npos) {
      return true;
    }
  }
  return false;
}

// The word a line ends with, in lower case: white space may follow it; empty
// when something else does.
std::string lastWord(const std::string& line) {
  std::string word;
  for (std::size_t i = line.size(); i > 0; --i) {
    const char c = line[i - 1];
    if (letter(c)) {
      word.insert(word.begin(), static_cast<char>(std::tolower(static_cast<unsigned char>(c))));
    } else if (!word.empty() || kWordGap.find(c) == std::string::npos) {
      break;
    }
  }
  return word;
}

// The rules a text breaks, each by its name ("\"...\"", "Mitcad", ...);
// `source` for a text of the app's sources, not of a document; `spelling`
// for the British spellings only; `before` the document's line before it,
// whose last word may start a spelling of two words.
std::vector<std::string> broken(const std::string& text, bool source, bool spelling = false,
                                const std::string& before = std::string()) {
  std::vector<std::string> rules;
  const auto add = [&rules, &text](const std::string& rule) {
    if (!allowedText(rule, text) && std::find(rules.begin(), rules.end(), rule) == rules.end()) {
      rules.push_back(rule);
    }
  };
  // The retired words, whole in any case; a word also with the one before it
  // when only a gap is between them (`adjacent`).
  const auto words = [&text, &add, &before, spelling] {
    std::string previous = lastWord(before);
    bool adjacent = true;
    std::string word;
    for (std::size_t i = 0; i <= text.size(); ++i) {
      const char c = i < text.size() ? text[i] : ' ';
      if (letter(c)) {
        word += static_cast<char>(std::tolower(static_cast<unsigned char>(c)));
        continue;
      }
      if (kBritishSpellings.count(word) || (!spelling && word == kRetiredWord)) {
        add(word);
      }
      if (!word.empty()) {
        const std::string pair = previous + " " + word;
        if (adjacent && kBritishSpellings.count(pair)) {
          add(pair);
        }
        previous = word;
        adjacent = true;
        word.clear();
      }
      adjacent = adjacent && kWordGap.find(c) != std::string::npos;
    }
  };
  if (spelling) {
    words();
    return rules;
  }
  for (std::size_t at = text.find("..."); at != std::string::npos; at = text.find("...", at + 1)) {
    const bool before = at > 0 && text[at - 1] == '.';
    const bool after = at + 3 < text.size() && text[at + 3] == '.';
    if (!before && !after) {
      add("\"...\"");
      break;
    }
  }
  for (std::size_t at = text.find("Mitcad"); at != std::string::npos; at = text.find("Mitcad", at + 1)) {
    const char before = at > 0 ? text[at - 1] : ' ';
    const char after = at + 6 < text.size() ? text[at + 6] : ' ';
    if (!identChar(before) && before != '/' && before != '.' && before != '-' && !identChar(after) &&
        after != '/' && after != '-') {
      add("Mitcad");
      break;
    }
  }
  for (std::size_t at = text.find(" > "); at != std::string::npos; at = text.find(" > ", at + 1)) {
    if (at > 0 && identChar(text[at - 1]) && at + 3 < text.size() && text[at + 3] >= 'A' && text[at + 3] <= 'Z') {
      add("\" > \"");
      break;
    }
  }
  for (const char* term : kRetired) {
    if (text.find(term) != std::string::npos) {
      add(term);
    }
  }
  words();
  if (titleCaseSmallWord(text)) {
    add("Title Case");
  }
  if (degrees(text)) {
    add("deg");
  }
  if (source && timesInSize(text)) {
    add("x in a size");
  }
  if (source && countedBracketedPlural(text)) {
    add("count before (s)");
  }
  return rules;
}

// An Objective-C literal that reads as text: words with a space between
// them, or one capitalised word ("Browser"), not an identifier in camel case
// ("NSObject", "MitCad"), in capitals ("MODIFY") or with dots or slashes.
bool objcText(const std::string& text) {
  std::size_t run = 0;
  std::size_t longest = 0;
  for (const char c : text) {
    run = letter(c) ? run + 1 : 0;
    longest = std::max(longest, run);
  }
  if (longest < 2) {
    return false; // "%@ %@", "\r", a single letter
  }
  if (text.find(' ') != std::string::npos) {
    return true;
  }
  if (!(text[0] >= 'A' && text[0] <= 'Z')) {
    return false;
  }
  for (std::size_t i = 1; i < text.size(); ++i) {
    if (!(text[i] >= 'a' && text[i] <= 'z')) {
      return false;
    }
  }
  return true;
}

bool objcAllowed(const std::string& text) {
  for (const ObjcAllowed& allowed : kObjcAllowed) {
    if (text == allowed.text) {
      return true;
    }
  }
  return false;
}

enum class Kind { Ident, String, Number, Punct };

struct Token {
  Kind kind;
  std::string text; // a string literal's content, escapes kept as written
  int line;
  bool objc; // an Objective-C literal @"..."
};

class Lexer {
public:
  explicit Lexer(const std::string& source) : m_s(source) {}

  std::vector<Token> run() {
    std::vector<Token> tokens;
    bool lineStart = true;
    bool objc = false;
    while (m_i < m_s.size()) {
      const char c = m_s[m_i];
      if (c == '\n') {
        ++m_line;
        ++m_i;
        lineStart = true;
        continue;
      }
      if (c == ' ' || c == '\t' || c == '\r' || c == '\f' || c == '\v') {
        ++m_i;
        continue;
      }
      if (c == '/' && peek(1) == '/') {
        while (m_i < m_s.size() && m_s[m_i] != '\n') {
          ++m_i;
        }
        continue;
      }
      if (c == '/' && peek(1) == '*') {
        m_i += 2;
        while (m_i < m_s.size() && !(m_s[m_i] == '*' && peek(1) == '/')) {
          if (m_s[m_i] == '\n') {
            ++m_line;
          }
          ++m_i;
        }
        m_i += 2;
        continue;
      }
      if (c == '#' && lineStart) {
        skipDirective();
        continue;
      }
      lineStart = false;
      if (c == '@' && peek(1) == '"') {
        objc = true;
        ++m_i;
        continue;
      }
      if (identStart(c)) {
        const std::size_t start = m_i;
        while (m_i < m_s.size() && identChar(m_s[m_i])) {
          ++m_i;
        }
        const std::string word = m_s.substr(start, m_i - start);
        if (m_i < m_s.size() && m_s[m_i] == '"') {
          if (word == "R" || word == "u8R" || word == "uR" || word == "UR" || word == "LR") {
            tokens.push_back(rawString());
            continue;
          }
          if (word == "u8" || word == "u" || word == "U" || word == "L") {
            tokens.push_back(string(false));
            continue;
          }
        }
        if (m_i < m_s.size() && m_s[m_i] == '\'' && (word == "u8" || word == "u" || word == "U" || word == "L")) {
          character();
          tokens.push_back({Kind::Number, "'c'", m_line, false});
          continue;
        }
        tokens.push_back({Kind::Ident, word, m_line, false});
        continue;
      }
      if (std::isdigit(static_cast<unsigned char>(c)) ||
          (c == '.' && std::isdigit(static_cast<unsigned char>(peek(1))))) {
        const std::size_t start = m_i;
        while (m_i < m_s.size()) {
          const char d = m_s[m_i];
          if ((d == '+' || d == '-') && m_i > start &&
              (m_s[m_i - 1] == 'e' || m_s[m_i - 1] == 'E' || m_s[m_i - 1] == 'p' || m_s[m_i - 1] == 'P')) {
            ++m_i;
          } else if (identChar(d) || d == '.' || (d == '\'' && m_i + 1 < m_s.size() && identChar(m_s[m_i + 1]))) {
            ++m_i;
          } else {
            break;
          }
        }
        tokens.push_back({Kind::Number, m_s.substr(start, m_i - start), m_line, false});
        continue;
      }
      if (c == '"') {
        tokens.push_back(string(objc));
        objc = false;
        continue;
      }
      if (c == '\'') {
        character();
        tokens.push_back({Kind::Number, "'c'", m_line, false});
        continue;
      }
      tokens.push_back({Kind::Punct, std::string(1, c), m_line, false});
      ++m_i;
    }
    return tokens;
  }

private:
  char peek(std::size_t ahead) const {
    return m_i + ahead < m_s.size() ? m_s[m_i + ahead] : '\0';
  }

  void skipDirective() {
    while (m_i < m_s.size() && m_s[m_i] != '\n') {
      if (m_s[m_i] == '\\' && peek(1) == '\n') {
        ++m_line;
        m_i += 2;
        continue;
      }
      if (m_s[m_i] == '\\' && peek(1) == '\r' && peek(2) == '\n') {
        ++m_line;
        m_i += 3;
        continue;
      }
      ++m_i;
    }
  }

  Token string(bool objc) {
    const int line = m_line;
    std::string text;
    ++m_i; // the opening quote
    while (m_i < m_s.size() && m_s[m_i] != '"' && m_s[m_i] != '\n') {
      if (m_s[m_i] == '\\' && m_i + 1 < m_s.size()) {
        text += m_s[m_i++];
        // A backslash-newline continues the literal on the next line.
        if (m_s[m_i] == '\r' && peek(1) == '\n') {
          text += m_s[m_i++];
        }
        if (m_s[m_i] == '\n') {
          ++m_line;
        }
      }
      text += m_s[m_i++];
    }
    ++m_i; // the closing quote
    return {Kind::String, text, line, objc};
  }

  Token rawString() {
    const int line = m_line;
    ++m_i; // the quote
    const std::size_t open = m_s.find('(', m_i);
    if (open == std::string::npos) {
      m_i = m_s.size();
      return {Kind::String, "", line, false};
    }
    const std::string close = ")" + m_s.substr(m_i, open - m_i) + "\"";
    const std::size_t end = m_s.find(close, open + 1);
    const std::size_t stop = end == std::string::npos ? m_s.size() : end;
    const std::string text = m_s.substr(open + 1, stop - open - 1);
    m_line += static_cast<int>(std::count(text.begin(), text.end(), '\n'));
    m_i = end == std::string::npos ? m_s.size() : end + close.size();
    return {Kind::String, text, line, false};
  }

  void character() {
    ++m_i;
    while (m_i < m_s.size() && m_s[m_i] != '\'' && m_s[m_i] != '\n') {
      m_i += m_s[m_i] == '\\' ? 2 : 1;
    }
    ++m_i;
  }

  const std::string& m_s;
  std::size_t m_i = 0;
  int m_line = 1;
};

struct Violation {
  std::string file;
  int line;
  std::vector<std::string> rules;
  std::string text;
};

bool punct(const Token& t, const char* text) {
  return t.kind == Kind::Punct && t.text == text;
}

// An Objective-C literal that is an identifier, not a text: a lower-case
// word without spaces ("native.ribbon", "sidebar.left").
bool identifier(const std::string& text) {
  if (text.empty() || !(text[0] >= 'a' && text[0] <= 'z')) {
    return text.empty();
  }
  return std::all_of(text.begin(), text.end(),
                     [](char c) { return identChar(c) || c == '.' || c == '-' || c == ':'; });
}

// `source` for a text of the app's sources, `objc` for an Objective-C
// literal (rule 10), `before` for the line before a document's line.
void checkText(const std::string& file, int line, const std::string& text, bool source, bool objc,
               std::vector<Violation>& out, const std::string& before = std::string()) {
  std::vector<std::string> rules = broken(text, source, false, before);
  if (objc && objcText(text) && !objcAllowed(text)) {
    rules.push_back("@\"text\"");
  }
  if (!rules.empty()) {
    out.push_back({file, line, rules, text});
  }
}

// The index of the ")" that closes the "(" at `open`, or t.size().
std::size_t closing(const std::vector<Token>& t, std::size_t open) {
  int depth = 0;
  for (std::size_t i = open; i < t.size(); ++i) {
    if (punct(t[i], "(")) {
      ++depth;
    } else if (punct(t[i], ")") && --depth == 0) {
      return i;
    }
  }
  return t.size();
}

// Calls whose arguments are text a person sees: the translated texts (with
// the .arg() chain after them) and the widgets' and the window's text
// setters.
const std::set<std::string> kTextSinks = {
    "tr",          "translate",  "QT_TR_NOOP",         "QT_TRANSLATE_NOOP", "setText",    "setToolTip",
    "setStatusTip", "setWhatsThis", "setWindowTitle",  "setPlaceholderText", "setTitle", "setLabelText",
    "showStatus",  "showError",  "showMessage",        "showText",           "addItem",    "information",
    "warning",     "critical",   "question",           "showNotice"};

// Rule 11 (mitcad#1741): SelectionItem::logDescription() (a kind, an
// internal name and an owner's id) goes to logs, keys and agents only,
// never into a text a person sees: a call of it inside the arguments of a
// text sink (kTextSinks), or in the .arg() chain after a tr() text.
void scanLogDescriptions(const std::string& file, const std::vector<Token>& t, std::vector<Violation>& out) {
  std::set<std::size_t> reported;
  for (std::size_t i = 0; i + 1 < t.size(); ++i) {
    if (t[i].kind != Kind::Ident || !punct(t[i + 1], "(") || !kTextSinks.count(t[i].text)) {
      continue;
    }
    std::size_t end = closing(t, i + 1);
    // A translated text's .arg(...) chain is its text too.
    const bool translated = t[i].text == "tr" || t[i].text == "translate";
    while (translated && end + 3 < t.size() && punct(t[end + 1], ".") && t[end + 2].kind == Kind::Ident &&
           t[end + 2].text == "arg" && punct(t[end + 3], "(")) {
      end = closing(t, end + 3);
    }
    for (std::size_t j = i + 2; j < end && j < t.size(); ++j) {
      if (t[j].kind == Kind::Ident && t[j].text == "logDescription" && reported.insert(j).second) {
        out.push_back({file, t[j].line, {"logDescription()"}, "a log description in a text a person sees"});
      }
    }
  }
}

// The texts of a C++ or Objective-C++ source.
void scanSource(const std::string& file, const std::string& source, std::vector<Violation>& out) {
  const std::vector<Token> t = Lexer(source).run();
  // The run of adjacent literals from `at`, joined; `end` after it.
  const auto literals = [&t](std::size_t at, std::size_t& end) {
    std::string text;
    end = at;
    while (end < t.size() && t[end].kind == Kind::String) {
      text += t[end].text;
      ++end;
    }
    return text;
  };
  for (std::size_t i = 0; i + 2 < t.size(); ++i) {
    if (t[i].kind != Kind::Ident || !punct(t[i + 1], "(")) {
      continue;
    }
    const std::string& name = t[i].text;
    std::size_t at = i + 2;
    if (name == "translate" || name == "QT_TRANSLATE_NOOP") {
      std::size_t end = at;
      literals(at, end);
      if (end == at || end >= t.size() || !punct(t[end], ",")) {
        continue;
      }
      at = end + 1;
    } else if (name != "tr" && name != "QT_TR_NOOP") {
      continue;
    }
    if (at < t.size() && t[at].kind == Kind::String) {
      std::size_t end = at;
      const std::string text = literals(at, end);
      checkText(file, t[at].line, text, true, false, out);
    }
  }
  for (const Token& token : t) {
    if (token.kind == Kind::String && token.objc && !identifier(token.text)) {
      checkText(file, token.line, token.text, true, true, out);
    }
  }
  scanLogDescriptions(file, t, out);
}

// A literal's text with a space for each escape, whose letter would else join
// the word after it ("\\ncentre").
std::string withoutEscapes(const std::string& text) {
  std::string out;
  for (std::size_t i = 0; i < text.size(); ++i) {
    if (text[i] == '\\' && i + 1 < text.size()) {
      out += ' ';
      ++i;
    } else {
      out += text[i];
    }
  }
  return out;
}

// A Rust literal's text without the words in quotes in it, which are stored
// values and keys (mitcad#7233): "corners is \"mitre\" or \"butt\"", or the
// JSON of an example. The quotes may be escaped, or plain in a raw string.
std::string withoutQuotedValues(const std::string& text) {
  std::string out;
  for (std::size_t i = 0; i < text.size();) {
    if (text[i] == '"') {
      const std::size_t close = text.find('"', i + 1);
      if (close != std::string::npos) {
        std::string word = text.substr(i + 1, close - i - 1);
        if (!word.empty() && word.back() == '\\') {
          word.pop_back(); // the closing quote's escape
        }
        if (!word.empty() && identifier(word)) {
          out += ' ';
          i = close + 1;
          continue;
        }
      }
    }
    out += text[i++];
  }
  return out;
}

// The British spellings in the message templates of a generated list
// (mitcad#1284, mitcad#7228): each text of its own line, the spellings only.
void scanTemplates(const std::string& file, const std::string& source, std::vector<Violation>& out) {
  const std::vector<Token> t = Lexer(source).run();
  for (std::size_t i = 0; i + 4 < t.size(); ++i) {
    if (t[i].kind != Kind::Ident || t[i].text != "QT_TRANSLATE_NOOP" || !punct(t[i + 1], "(") ||
        t[i + 2].kind != Kind::String || !punct(t[i + 3], ",") || t[i + 4].kind != Kind::String) {
      continue;
    }
    const std::vector<std::string> rules = broken(withoutEscapes(t[i + 4].text), false, true);
    if (!rules.empty()) {
      out.push_back({file, t[i + 4].line, rules, t[i + 4].text});
    }
  }
}

// The British spellings in the string literals of a C++ source whose thrown
// texts are messages (geometry/src, mitcad#7228): adjacent literals joined,
// one that is a single word in lower case (a key, a role) left out.
void scanLiterals(const std::string& file, const std::string& source, std::vector<Violation>& out) {
  const std::vector<Token> t = Lexer(source).run();
  for (std::size_t i = 0; i < t.size(); ++i) {
    if (t[i].kind != Kind::String) {
      continue;
    }
    const int line = t[i].line;
    std::string text = t[i].text;
    while (i + 1 < t.size() && t[i + 1].kind == Kind::String) {
      text += t[++i].text;
    }
    if (identifier(text)) {
      continue;
    }
    const std::vector<std::string> rules = broken(withoutEscapes(text), false, true);
    if (!rules.empty()) {
      out.push_back({file, line, rules, text});
    }
  }
}

// Markdown prose without its code, link targets, URLs and HTML tags. The
// text is a line or a block of lines: a code span may go on over the
// block's lines (its line breaks are kept, so the lines keep their
// numbers), a link target, a URL and a tag end on their own line.
std::string prose(const std::string& line) {
  std::string out;
  std::size_t i = 0;
  // `close` on the line `i` is on.
  const auto sameLine = [&line, &i](std::size_t close) {
    return close != std::string::npos && line.find('\n', i) > close;
  };
  while (i < line.size()) {
    if (line[i] == '`') {
      std::size_t run = 0;
      while (i + run < line.size() && line[i + run] == '`') {
        ++run;
      }
      const std::size_t close = line.find(std::string(run, '`'), i + run);
      if (close == std::string::npos) {
        out += line.substr(i, run);
        i += run;
        continue;
      }
      out += ' ';
      for (std::size_t k = i; k < close; ++k) {
        if (line[k] == '\n') {
          out += '\n';
        }
      }
      i = close + run;
      continue;
    }
    if (line[i] == ']' && i + 1 < line.size() && line[i + 1] == '(') {
      const std::size_t close = line.find(')', i + 2);
      if (sameLine(close)) {
        out += "] ";
        i = close + 1;
        continue;
      }
    }
    if (line.compare(i, 7, "http://") == 0 || line.compare(i, 8, "https://") == 0) {
      while (i < line.size() && line[i] != ' ' && line[i] != '\t' && line[i] != '\n') {
        ++i;
      }
      continue;
    }
    if (line[i] == '<') {
      const std::size_t close = line.find('>', i + 1);
      if (sameLine(close)) {
        out += ' ';
        i = close + 1;
        continue;
      }
    }
    out += line[i++];
  }
  return out;
}

void scanMarkdown(const std::string& file, const std::string& source, std::vector<Violation>& out) {
  std::istringstream in(source);
  std::string line;
  int number = 0;
  bool fence = false;
  std::string before; // the prose of the line before
  while (std::getline(in, line)) {
    ++number;
    const std::size_t first = line.find_first_not_of(" \t");
    if (first != std::string::npos && (line.compare(first, 3, "```") == 0 || line.compare(first, 3, "~~~") == 0)) {
      fence = !fence;
      before.clear();
      continue;
    }
    if (!fence) {
      const std::string text = prose(line);
      checkText(file, number, text, false, false, out, before);
      before = text;
    }
  }
}

// A Markdown heading: one to six '#' and a space ("#4b2d0b" is a color).
bool heading(const std::string& line) {
  const std::size_t first = line.find_first_not_of(" \t");
  if (first == std::string::npos) {
    return false;
  }
  std::size_t end = first;
  while (end < line.size() && line[end] == '#') {
    ++end;
  }
  return end > first && end - first <= 6 && (end == line.size() || line[end] == ' ' || line[end] == '\t');
}

// A Markdown line that starts a block of its own: a heading, a table row or
// a list item.
bool blockStart(const std::string& line) {
  const std::size_t first = line.find_first_not_of(" \t");
  if (first == std::string::npos) {
    return false;
  }
  const char c = line[first];
  if (heading(line) || c == '|') {
    return true;
  }
  if ((c == '-' || c == '*' || c == '+') && first + 1 < line.size() && line[first + 1] == ' ') {
    return true;
  }
  std::size_t end = first;
  while (end < line.size() && digit(line[end])) {
    ++end;
  }
  return end > first && end + 1 < line.size() && (line[end] == '.' || line[end] == ')') && line[end + 1] == ' ';
}

// The British spellings in the prose of a developer document (mitcad#1478):
// only those, as the document names code, logs and keys the other rules
// would read as UI texts. A code span may go on over the lines of its
// paragraph, list item or table row.
void scanMarkdownSpelling(const std::string& file, const std::string& source, std::vector<Violation>& out) {
  std::istringstream in(source);
  std::string line;
  int number = 0;
  bool fence = false;
  std::string block;
  int first = 0; // the block's first line
  const auto flush = [&file, &out, &block, &first] {
    std::istringstream lines(prose(block));
    std::string text;
    std::string before; // the block's line before
    for (int at = first; std::getline(lines, text); ++at) {
      const std::vector<std::string> rules = broken(text, false, true, before);
      if (!rules.empty()) {
        out.push_back({file, at, rules, text});
      }
      before = text;
    }
    block.clear();
  };
  while (std::getline(in, line)) {
    ++number;
    if (!line.empty() && line.back() == '\r') {
      line.pop_back();
    }
    const std::size_t start = line.find_first_not_of(" \t");
    const bool fenceLine =
        start != std::string::npos && (line.compare(start, 3, "```") == 0 || line.compare(start, 3, "~~~") == 0);
    if (fenceLine || start == std::string::npos || fence || blockStart(line)) {
      flush();
    }
    if (fenceLine) {
      fence = !fence;
      continue;
    }
    if (fence || start == std::string::npos) {
      continue;
    }
    if (block.empty()) {
      first = number;
    } else {
      block += '\n';
    }
    block += line;
    if (heading(line)) {
      flush(); // a heading is a block of one line
    }
  }
  flush();
}

// The words that start a Rust item or statement whose own commas (a where
// clause, a closure's parameters) do not end it, unlike a field's, a
// variant's or a match arm's.
const std::set<std::string> kRustItemWords = {
    "fn",  "impl", "struct", "enum", "union",  "trait", "type",       "const",
    "static", "let", "use",  "mod",  "extern", "unsafe", "macro_rules",
};

// The item a #[cfg(test)] guards, skipped up to its end: its `;` or its
// closing brace at its own level, its `,` as a field, variant, field value
// or match arm, or the end of the braces around it. `depth` counts the
// brackets, parentheses and braces open in the item, `angle` the generic
// arguments open at its own level ("HashMap<K, V>,").
struct RustSkip {
  bool on = false;
  int depth = 0;
  int angle = 0;
  bool item = false; // started with one of kRustItemWords
};

// The string literals of a Rust source with their lines: plain, byte and
// raw strings; comments, characters, lifetimes and the items #[cfg(test)]
// guards (a file's test module, a test helper, a field) left out.
std::vector<std::pair<int, std::string>> rustStrings(const std::string& s) {
  std::vector<std::pair<int, std::string>> strings;
  int line = 1;
  std::size_t i = 0;
  RustSkip skip;
  const auto peek = [&s](std::size_t at) { return at < s.size() ? s[at] : '\0'; };
  // A punctuation character at `at`: the brackets and the item's end while
  // an item is skipped.
  const auto punctuation = [&s, &skip, &peek](std::size_t at) {
    const char c = s[at];
    if (!skip.on) {
      return;
    }
    if (c == '(' || c == '[' || c == '{') {
      ++skip.depth;
    } else if (c == ')' || c == ']' || c == '}') {
      --skip.depth;
      // Its balanced braces end the item; a closing bracket below its level
      // closes what holds it ("S { #[cfg(test)] a: u8 }").
      skip.on = skip.depth > 0 || (skip.depth == 0 && c != '}');
    } else if (skip.depth == 0 && c == ';') {
      skip.on = false;
    } else if (skip.depth == 0 && c == ',' && skip.angle == 0 && !skip.item) {
      skip.on = false;
    } else if (skip.depth == 0 && c == '<' && peek(at + 1) != '=' && peek(at + 1) != '<' &&
               (at == 0 || s[at - 1] != '<')) {
      ++skip.angle;
    } else if (skip.depth == 0 && c == '>' && skip.angle > 0 && at > 0 && s[at - 1] != '-' && s[at - 1] != '=' &&
               peek(at + 1) != '=') {
      --skip.angle;
    }
  };
  while (i < s.size()) {
    const char c = s[i];
    if (c == '\n') {
      ++line;
      ++i;
      continue;
    }
    if (c == '/' && peek(i + 1) == '/') {
      while (i < s.size() && s[i] != '\n') {
        ++i;
      }
      continue;
    }
    if (c == '/' && peek(i + 1) == '*') {
      int depth = 1;
      i += 2;
      while (i < s.size() && depth > 0) {
        if (s[i] == '/' && peek(i + 1) == '*') {
          ++depth;
          i += 2;
        } else if (s[i] == '*' && peek(i + 1) == '/') {
          --depth;
          i += 2;
        } else {
          line += s[i] == '\n' ? 1 : 0;
          ++i;
        }
      }
      continue;
    }
    if (!skip.on && c == '#' && s.compare(i, 12, "#[cfg(test)]") == 0) {
      skip = RustSkip();
      skip.on = true;
      i += 12;
      continue;
    }
    if (identStart(c)) {
      const std::size_t start = i;
      while (i < s.size() && identChar(s[i])) {
        ++i;
      }
      const std::string word = s.substr(start, i - start);
      if (skip.on && skip.depth == 0 && kRustItemWords.count(word)) {
        skip.item = true;
      }
      if ((word == "r" || word == "br" || word == "cr") && (peek(i) == '"' || peek(i) == '#')) {
        std::size_t hashes = 0;
        while (peek(i + hashes) == '#') {
          ++hashes;
        }
        if (peek(i + hashes) != '"') {
          continue;
        }
        const std::string close = "\"" + std::string(hashes, '#');
        const std::size_t from = i + hashes + 1;
        const std::size_t end = s.find(close, from);
        const std::size_t stop = end == std::string::npos ? s.size() : end;
        const std::string text = s.substr(from, stop - from);
        if (!skip.on) {
          strings.emplace_back(line, text);
        }
        line += static_cast<int>(std::count(text.begin(), text.end(), '\n'));
        i = end == std::string::npos ? s.size() : end + close.size();
      }
      continue;
    }
    if (c == '"') {
      const int first = line;
      std::string text;
      ++i;
      while (i < s.size() && s[i] != '"') {
        if (s[i] == '\\' && i + 1 < s.size()) {
          text += s[i++];
        }
        line += s[i] == '\n' ? 1 : 0;
        text += s[i++];
      }
      ++i;
      if (!skip.on) {
        strings.emplace_back(first, text);
      }
      continue;
    }
    if (c == '\'') {
      // A character ('a', '\'', '\u{2026}', 'ä') or a lifetime ('a).
      if (peek(i + 1) == '\\') {
        std::size_t end = i + 3;
        while (end < s.size() && s[end] != '\'' && s[end] != '\n') {
          ++end;
        }
        i = end + 1;
        continue;
      }
      std::size_t width = 1;
      const unsigned char lead = static_cast<unsigned char>(peek(i + 1));
      if (lead >= 0xF0) {
        width = 4;
      } else if (lead >= 0xE0) {
        width = 3;
      } else if (lead >= 0xC0) {
        width = 2;
      }
      i += peek(i + 1 + width) == '\'' ? width + 2 : 1;
      continue;
    }
    punctuation(i);
    ++i;
  }
  return strings;
}

// A value quoted as '{x}' in a Rust string (rule 6).
bool rustQuoted(const std::string& text) {
  for (std::size_t at = text.find("'{"); at != std::string::npos; at = text.find("'{", at + 1)) {
    const std::size_t close = text.find('}', at + 2);
    if (close == std::string::npos) {
      return false;
    }
    const std::string inner = text.substr(at + 2, close - at - 2);
    if (inner.find_first_of("{'") == std::string::npos && close + 1 < text.size() && text[close + 1] == '\'') {
      return true;
    }
  }
  return false;
}

void scanRust(const std::string& file, const std::string& source, std::vector<Violation>& out) {
  for (const auto& [line, text] : rustStrings(source)) {
    if (!rustQuoted(text)) {
      continue;
    }
    bool allowed = false;
    for (const RustAllowed& rule : kRustAllowed) {
      const std::string end = rule.file;
      allowed = allowed || (file.size() >= end.size() && file.compare(file.size() - end.size(), end.size(), end) == 0 &&
                            text.find(rule.fragment) != std::string::npos);
    }
    if (!allowed) {
      out.push_back({file, line, {"'{x}'"}, text});
    }
  }
}

// The British spellings in the string literals of a Rust source whose texts an
// assistant reads (the MCP tools' descriptions, mitcad#7233): only those, the
// values and keys left out.
void scanRustSpelling(const std::string& file, const std::string& source, std::vector<Violation>& out) {
  for (const auto& [line, text] : rustStrings(source)) {
    if (identifier(text)) {
      continue;
    }
    const std::vector<std::string> rules = broken(withoutEscapes(withoutQuotedValues(text)), false, true);
    if (!rules.empty()) {
      out.push_back({file, line, rules, text});
    }
  }
}

std::string readFile(const std::filesystem::path& path) {
  std::ifstream in(path, std::ios::binary);
  std::stringstream text;
  text << in.rdbuf();
  return text.str();
}

// How many files or folders are read at a time. The scan opens some 7000
// files, on the check nodes over a network file system: one after another,
// each waited for the one before, 5 to 35 s at 2 s of processor time
// (mitcad#7684).
constexpr std::size_t kReaders = 12;

// `work` of each item, in the items' order, on kReaders threads.
template <typename Item, typename Work>
auto sideBySide(const std::vector<Item>& items, const Work& work) -> std::vector<decltype(work(items.front()))> {
  std::vector<decltype(work(items.front()))> results(items.size());
  std::atomic<std::size_t> next{0};
  const auto reader = [&items, &work, &results, &next] {
    for (std::size_t at = next++; at < items.size(); at = next++) {
      results[at] = work(items[at]);
    }
  };
  std::vector<std::future<void>> readers;
  for (std::size_t i = 0; i < std::min(kReaders, items.size()); ++i) {
    readers.push_back(std::async(std::launch::async, reader));
  }
  for (std::future<void>& running : readers) {
    running.get(); // throws what the reader threw
  }
  return results;
}

// The wanted files under a folder, sorted, without the folders named in
// `skipped`. An entry's kind comes with the listing, without a look at each.
std::vector<std::filesystem::path> filesUnder(const std::filesystem::path& root, const std::set<std::string>& skipped,
                                              bool (*wanted)(const std::filesystem::path&)) {
  namespace fs = std::filesystem;
  struct Listed {
    std::vector<fs::path> folders;
    std::vector<fs::path> files;
  };
  const auto list = [&skipped, wanted](const fs::path& folder) {
    Listed listed;
    for (const fs::directory_entry& entry : fs::directory_iterator(folder)) {
      if (entry.is_directory()) {
        // A symbolic link to a folder is not followed.
        if (!entry.is_symlink() && !skipped.count(entry.path().filename().string())) {
          listed.folders.push_back(entry.path());
        }
      } else if (wanted(entry.path()) && entry.is_regular_file()) {
        listed.files.push_back(entry.path());
      }
    }
    return listed;
  };
  std::vector<fs::path> files;
  std::vector<fs::path> level = {root};
  while (!level.empty()) {
    std::vector<fs::path> below;
    for (const Listed& listed : sideBySide(level, list)) {
      below.insert(below.end(), listed.folders.begin(), listed.folders.end());
      files.insert(files.end(), listed.files.begin(), listed.files.end());
    }
    level = std::move(below);
  }
  std::sort(files.begin(), files.end());
  return files;
}

// A source of the app or the core, not a file of tests.
bool uiSource(const std::filesystem::path& path) {
  const std::string ext = path.extension().string();
  const std::string stem = path.stem().string();
  const bool test = stem == "tests" || stem == "testdata" ||
                    (stem.size() > 6 && stem.compare(stem.size() - 6, 6, "_tests") == 0);
  return ext == ".cpp" || ext == ".hpp" || ext == ".mm" || (ext == ".rs" && !test);
}

// A file read for the British spellings only.
bool spellingSource(const std::filesystem::path& path) {
  const std::string ext = path.extension().string();
  return ext == ".md" || ext == ".cpp" || ext == ".hpp";
}

void scanRustFile(const std::string& file, const std::string& source, std::vector<Violation>& out) {
  scanRust(file, source, out);
  if (file.compare(0, 13, "core/mcp/src/") == 0) {
    scanRustSpelling(file, source, out);
  }
}

// A file to read, the name its findings have and the scan of its text.
struct FileScan {
  std::filesystem::path path;
  std::string name;
  void (*scanText)(const std::string&, const std::string&, std::vector<Violation>&);
};

// `spelling`: the Markdown files, and the folders of them and of C++ sources,
// scanned for the British spellings only.
std::vector<Violation> scan(const std::vector<std::string>& paths, const std::vector<std::string>& spelling) {
  namespace fs = std::filesystem;
  std::vector<FileScan> scans;
  for (const std::string& given : paths) {
    const fs::path path = fs::path(given).lexically_normal();
    const fs::path base = path.has_parent_path() ? path.parent_path() : fs::path();
    if (fs::is_regular_file(path)) {
      scans.push_back({path, path.lexically_relative(base).generic_string(), scanMarkdown});
      continue;
    }
    // Tests, developer tools and test support are not the user's texts.
    static const std::set<std::string> skipped = {"tests", "bin", "model-tests", "model-testkit", "fuzz"};
    for (const fs::path& file : filesUnder(path, skipped, uiSource)) {
      const std::string name = file.lexically_relative(base).generic_string();
      if (file.extension() == ".rs") {
        scans.push_back({file, name, scanRustFile});
      } else if (file.filename() == "ModelMessageTemplates.cpp") {
        // The generated list of the model's message templates (mitcad#1284,
        // `mitcad-translations messages`) copies the Rust sources' texts:
        // their quoting is checked where they are written, their spelling
        // here, where they stand without the sources' other strings.
        scans.push_back({file, name, scanTemplates});
      } else {
        scans.push_back({file, name, scanSource});
      }
    }
  }
  for (const std::string& given : spelling) {
    const fs::path path = fs::path(given).lexically_normal();
    const fs::path base = path.has_parent_path() ? path.parent_path() : fs::path();
    std::vector<fs::path> files;
    if (fs::is_directory(path)) {
      files = filesUnder(path, {}, spellingSource);
    } else if (fs::is_regular_file(path)) {
      files.push_back(path);
    } else {
      throw std::runtime_error("not a file or a folder: " + given);
    }
    for (const fs::path& file : files) {
      const std::string name = file.lexically_relative(base).generic_string();
      scans.push_back({file, name, file.extension() == ".md" ? scanMarkdownSpelling : scanLiterals});
    }
  }
  const auto scanned = sideBySide(scans, [](const FileScan& file) {
    std::vector<Violation> found;
    file.scanText(file.name, readFile(file.path), found);
    return found;
  });
  std::vector<Violation> out;
  for (const std::vector<Violation>& found : scanned) {
    out.insert(out.end(), found.begin(), found.end());
  }
  return out;
}

std::string joined(const std::vector<std::string>& rules) {
  std::string text;
  for (const std::string& rule : rules) {
    text += (text.empty() ? "" : ", ") + rule;
  }
  return text;
}

// A folder of developer notes, as app/command-notes (mitcad#6632), planted in
// the working folder and scanned as `--spelling DIR` is: every Markdown file
// in it is read, no other file.
void scanPlantedNotes(std::vector<Violation>& out) {
  namespace fs = std::filesystem;
  const fs::path root = fs::current_path() / "mitcad-check-ui-strings-self-test";
  const fs::path notes = root / "command-notes";
  fs::create_directories(notes);
  const auto plant = [&notes](const char* name, const char* text) {
    std::ofstream file(notes / name, std::ios::binary);
    file << text;
    if (!file.flush()) {
      throw std::runtime_error(std::string("cannot write the planted note ") + name);
    }
  };
  plant("first-panel.md", "# First panel\n\nIts `colour` is a key; the colour is not.\n");
  plant("second-panel.md", "# Second panel\n\nIts color.\n\nThe centre of its Mitcad...\n");
  plant("notes.txt", "The colour.\n");
  // More files than are read at a time (mitcad#7684): the last one counts too.
  for (std::size_t i = 0; i < 2 * kReaders; ++i) {
    plant(("plain-" + std::to_string(i) + ".md").c_str(), "Its color.\n");
  }
  plant("the-last.md", "Its grey.\n");
  const std::vector<Violation> found = scan({}, {notes.string()});
  out.insert(out.end(), found.begin(), found.end());
  fs::remove_all(root);
}

// An app/ with a generated list of message templates and a geometry/src with a
// thrown text (mitcad#7228), planted in the working folder and scanned as the
// ctest scans the real ones, so that the choice of the files is tested too.
void scanPlantedMessages(std::vector<Violation>& out) {
  namespace fs = std::filesystem;
  const fs::path root = fs::current_path() / "mitcad-check-ui-strings-messages-self-test";
  const fs::path app = root / "app";
  const fs::path geometry = root / "geometry" / "src";
  fs::create_directories(app / "framework");
  fs::create_directories(geometry);
  const auto plant = [](const fs::path& path, const char* text) {
    std::ofstream file(path, std::ios::binary);
    file << text;
    if (!file.flush()) {
      throw std::runtime_error("cannot write the planted source " + path.generic_string());
    }
  };
  plant(app / "framework" / "ModelMessageTemplates.cpp",
        "// the colour\n"                                                          // 1: a comment
        "const char* const kModelMessageTemplates[] = {\n"                         // 2
        "    QT_TRANSLATE_NOOP(\"ModelMessage\", \"%1:\\ncentre\"),\n"              // 3: centre
        "    QT_TRANSLATE_NOOP(\"ModelMessage\", \"%1 has no center...\"),\n"      // 4: spellings only
        "    QT_TRANSLATE_NOOP(\"ModelMessage\", \"MILLI METRE\"),\n"              // 5: allowed
        "    QT_TRANSLATE_NOOP(\"ModelMessage\", \"it was \\\"Cancelled\\\"\"),\n" // 6: cancelled
        "    QT_TRANSLATE_NOOP(\"ModelMessage\", \"an optimised shape\"),\n"       // 7: optimised
        "    QT_TRANSLATE_NOOP(\"ModelMessage\", \"no bevelled edges meet\"),\n"   // 8: bevelled
        "};\n");
  plant(geometry / "planted.cpp",
        "#include \"colour in a path.hpp\"\n"                                     // 1: no text
        "// \"the centre line\"\n"                                                // 2: a comment
        "const char* const kSplit = \"the mitred roundings split the body\";\n"   // 3: a constant
        "void f() {\n"                                                            // 4
        "  throw std::runtime_error(\"the sections could not be \"\n"             // 5: joined
        "                           \"lofted along the centre line\");\n"         // 6
        "  throw std::runtime_error(\"the center line of \" + face(\"mitre\"));\n" // 7: a role
        "  const char* const same = \"bevelling that face's far edges\";\n"      // 8: bevelling
        "}\n");
  plant(geometry / "planted.hpp", "inline Stopped() : Error(\"the check was cancelled\") {}\n"); // 1
  const std::vector<Violation> found = scan({app.string()}, {geometry.string()});
  out.insert(out.end(), found.begin(), found.end());
  fs::remove_all(root);
}

// A core/ with an MCP tool's description, its values and its test, and with
// another crate's source (mitcad#7233), planted in the working folder and
// scanned as the ctest scans the real one.
void scanPlantedDescriptions(std::vector<Violation>& out) {
  namespace fs = std::filesystem;
  const fs::path root = fs::current_path() / "mitcad-check-ui-strings-descriptions-self-test";
  const fs::path mcp = root / "core" / "mcp" / "src";
  const fs::path other = root / "core" / "other" / "src";
  fs::create_directories(mcp / "schemas");
  fs::create_directories(other);
  const auto plant = [](const fs::path& path, const char* text) {
    std::ofstream file(path, std::ios::binary);
    file << text;
    if (!file.flush()) {
      throw std::runtime_error("cannot write the planted source " + path.generic_string());
    }
  };
  plant(mcp / "schemas" / "planted.rs",
        "// \"the centre\"\n"                                                       // 1: a comment
        "fn f() -> Value { json!({\n"                                              // 2
        "    \"description\": \"Turns about the centre.\",\n"                      // 3: centre
        "    \"units\": choice(&[\"millimetres\", \"inches\"], \"Its units\"),\n"  // 4: a value
        "    \"corners\": text(\"\\\"mitre\\\" (default) or \\\"butt\\\"\"),\n"      // 5: quoted values
        "    \"mitre\": text(\"A \\\"cut\\\" mitre\"),\n"                              // 6: mitre
        "    \"example\": r#\"{\"units\": \"millimetres\"}\"#,\n"                    // 7: a value
        "    \"note\": format!(\"in the \\\n"                                     // 8: colour, continued
        "        colours of {name}\"),\n"                                          // 9
        "    \"ended\": text(\"Result: cancelled (whether an item hung).\"),\n"   // 10: allowed
        "}) }\n"                                                                   // 11
        "#[cfg(test)]\n"                                                           // 12
        "mod tests { const T: &str = \"the centre line\"; }\n");                   // 13: a test
  plant(mcp / "catalog.rs", "const C: &str = \"A labelled, bevelled edge; bevelling it\";\n"); // 1: three
  plant(mcp / "planted_tests.rs", "const C: &str = \"the centre line\";\n");  // a test's file
  plant(other / "lib.rs", "const C: &str = \"the centre line\";\n");          // no description
  fs::create_directories(mcp / "tests");
  plant(mcp / "tests" / "planted.rs", "const C: &str = \"the centre line\";\n"); // a folder of tests
  const std::vector<Violation> found = scan({(root / "core").string()}, {});
  out.insert(out.end(), found.begin(), found.end());
  fs::remove_all(root);
}

// Planted sources: what the scan must find, and what it must not.
int selfTest() {
  const std::string source =
      "// SPDX-License-Identifier: MIT\n"                                      // 1
      "void f() {\n"                                                           // 2
      "  a->setText(tr(\"Open...\"));\n"                                       // 3: "..."
      "  b->setText(tr(\"Open\xE2\x80\xA6\"));\n"                              // 4: fine (an ellipsis)
      "  c->setText(QObject::tr(\"Mitcad is \"\n"                              // 5: Mitcad, joined
      "                         \"open\"));\n"                                 // 6
      "  d->setText(tr(\"MitCad's mitcad-cli and Mitcad/Mitcad\"));\n"         // 7: fine
      "  e->setText(tr(\"In Tools > Preferences\"));\n"                        // 8: " > "
      "  f->setText(tr(\"x > 0 and a > b\"));\n"                               // 9: fine
      "  g->setText(tr(\"The Parts List and the colour\"));\n"                 // 10: two rules
      "  h->setText(QStringLiteral(\"Parts List colour...\"));\n"              // 11: not a tr text
      "  // tr(\"Mitcad colour\")\n"                                           // 12: a comment
      "  i = QCoreApplication::translate(\"ctx colour\", \"the centre\");\n"   // 13: the text only
      "  j.title = @\"Show Inspector\";\n"                                     // 14: fine
      "  k.identifier = @\"native.ribbon\";\n"                                 // 15: an identifier
      "  l.label = @\"Scroll the ribbon\";\n"                                  // 16: ribbon
      "  m = QMessageBox::tr(\"Show Details...\");\n"                          // 17: allowed
      "  n = tr(\"Recolouring and centrepieces\");\n"                           // 18: not whole words
      "  o = tr(\"Grey\");\n"                                                   // 19: any case
      "  p = tr(\"Save As Mesh and Save as Copy\");\n"                          // 20: Title Case
      "  q = tr(\"%1 x %2 mm, M10x1.5, at 30 deg; 30 degrees\");\n"             // 21: x, deg
      "  r = tr(\"With In Place, Zoom In\");\n"                                 // 22: fine
      "  s.title = @\"Hide Others\";\n"                                         // 23: allowed
      "  t = NSClassFromString(@\"MitcadNativeTile\");\n"                       // 24: an identifier
      "  u = @\"%@ %@\";\n"                                                     // 25: a format
      "  v = tr(\"Open the \\\n"                                                // 26: continued
      "and save\");\n"                                                          // 27
      "  w = tr(\"Mitcad again\");\n"                                           // 28: Mitcad
      "  x->setToolTip(item.logDescription());\n"                              // 29: a log text
      "  y = tr(\"%1 is not one\").arg(name).arg(item.logDescription());\n"    // 30: a log text
      "  qDebug() << QStringLiteral(\"Picked %1\").arg(item.logDescription());\n" // 31: a log
      "  z->setText(tr(\"Open\")); key(item.logDescription());\n"              // 32: a key
      "  aa = tr(\"Exported %1 (%2 body(ies), %3)\").arg(a).arg(n).arg(b);\n"  // 33: a count
      "  ab = tr(\"%L1 hidden feature(s) and %n face(s)\", nullptr, n);\n"    // 34: a count
      "  ac = tr(\"%n edge(s) of %1; %1 of the face(s), %1 (s)\", nullptr, n);\n" // 35: fine
      "  ad = QStringLiteral(\"%1 face(s)\").arg(n);\n"                       // 36: a log
      "  ae = tr(\"How much of the inside is filled, in per cent\");\n"      // 37: per cent
      "  af = tr(\"How much of it is filled, in per \"\n"                     // 38: per cent, joined
      "          \"cent\");\n"                                                // 39
      "  ag = tr(\"Filled, in Per  \\\n"                                      // 40: per cent, continued
      "cent\");\n"                                                            // 41
      "  ah = tr(\"15 percent, per 10 cent, a super cent, per (cent)\");\n" // 42: fine
      "  ai = tr(\"Neighbouring faces beside the neighboring ones\");\n"       // 43: neighbouring
      "}\n";
  const std::string markdown =
      "# Title\n"                                                              // 1
      "Open `Mitcad...` and [the guide](a/Mitcad.md).\n"                       // 2: fine
      "Choose Tools > Preferences...\n"                                        // 3: two rules
      "```\n"                                                                  // 4
      "Mitcad colour...\n"                                                     // 5: code
      "```\n"                                                                  // 6
      "See https://example.invalid/colour and <a href=\"centre\">x</a>.\n"     // 7: fine
      "The licence of Mitcad.\n"                                               // 8: two rules
      "Use **Save As Mesh** at 30 deg on 2 x 3 mm.\n"                          // 9: no x rule here
      "Its share in per\n"                                                    // 10: goes on
      "cent of the whole, in percent.\n"                                      // 11: per cent
      "Its price is per\n"                                                    // 12: fine
      "\n"                                                                    // 13
      "cent, a coin.\n"                                                       // 14: a new paragraph
      "The share is in per cent.\n";                                          // 15: per cent
  std::vector<Violation> found;
  const std::string rust =
      "// SPDX-License-Identifier: MIT\n"                                      // 1
      "#[cfg(test)]\n"                                                         // 2: tests in
      "mod tests;\n"                                                           // 3: their own file
      "fn f<'a>(x: &'a str) -> String {\n"                                     // 4: lifetimes
      "    let (c, d, e) = ('\\'', '\"', '\xC3\xA4');\n"                         // 5: characters
      "    format!(\"unknown parameter '{x}'\")\n"                              // 6: '{x}'
      "}\n"                                                                    // 7
      "// format!(\"'{x}'\")\n"                                                // 8: a comment
      "const R: &str = r#\"a \"raw\" '{y}' string\"#;\n"                       // 9: '{x}'
      "const S: &str = \"the {name} and \xE2\x80\x9C{text}\xE2\x80\x9D\";\n"   // 10: fine
      "const T: &str = \"'{{' and '{}'\";\n"                                   // 11: '{x}'
      "#[cfg(test)]\n"                                                         // 12
      "mod tests { const U: &str = \"'{z}'\"; }\n"                             // 13: a test
      "#[cfg(test)]\n"                                                         // 14: a helper
      "fn h<A, B>(a: A) -> String where A: Into<String>, B: Copy "              // 15
      "{ format!(\"'{z}' {}\", '}') }\n"                                       //
      "const W: &str = \"'{w}'\";\n"                                           // 16: '{x}'
      "fn g() -> E { E { #[cfg(test)] hook: \"'{z}'\".into(), "                // 17: a field
      "name: \"'{v}'\".into() } }\n"                                           //     then '{x}'
      "#[cfg(test)]\n"                                                         // 18
      "const X: [&str; 2] = [\"'{z}'\", \"b\"];\n"                             // 19: a test value
      "fn k() -> E { E { #[cfg(test)] hook: M::<String, u8>::new(), "          // 20: a field
      "name: \"the '{t}'\" } }\n"                                              //     then '{x}'
      "const Y: &str = \"the value '{u}'\";\n";                                // 21: '{x}'
  scanSource("planted.cpp", source, found);
  scanMarkdown("planted.md", markdown, found);
  scanRust("core/planted/src/lib.rs", rust, found);
  scanRust("core/expr/src/format.rs", "fn q(t: &str) -> String { format!(\"'{}'\", t) }\n", found);
  // A developer document, for the spellings only (mitcad#1478).
  const std::string spelling =
      "# The colour `of\n"                                                     // 1: colour
      "The colour of the `log's\n"                                             // 2: colour, a span
      "centre` is grey... in Tools > Preferences\n"                            // 3: grey only
      "at 30 deg on the ribbon, and Mitcad.\n"                                 // 4: fine
      "\n"                                                                     // 5
      "A stray ` backtick and the licence.\n"                                  // 6: licence
      "\n"                                                                     // 7
      "Then `the mitre\n"                                                      // 8: no closer in
      "- A list` item and the centre,\r\n"                                     // 9: its block
      "  then centre` and [the guide](a.md#the-colour).\n"                     // 10: a span
      "```\n"                                                                  // 11
      "the colour\n"                                                           // 12: code
      "```\n"                                                                  // 13
      "| Colour | `centre |\n"                                                 // 14: two
      "| x | centre` |\n"                                                      // 15: centre
      "\n"                                                                     // 16
      "In commands.md, \"Corners and centre lines on drawing views\".\n"       // 17: allowed
      "\n"                                                                     // 18
      "Logs `Section caps: 3 colour(s) [a\n"                                   // 19: a span
      "#4b2d0b hatch], colours` (the caps).\n"                                 // 20: no heading
      "\n"                                                                     // 21
      "The difference (mm\xC2\xB3 and per cent), its largest in per\n"         // 22: per cent
      "cent; `in per cent` is a key.\n"                                       // 23: per cent
      "- A price per\n"                                                       // 24: fine
      "- cent.\n"                                                             // 25: a new item
      "- Two neighbouring faces.\n";                                          // 26: neighbouring
  scanMarkdownSpelling("spelling.md", spelling, found);
  scanPlantedNotes(found);
  scanPlantedMessages(found);
  scanPlantedDescriptions(found);
  const std::set<std::string> expected = {
      "planted.cpp:3 \"...\"",          "planted.cpp:5 Mitcad",
      "planted.cpp:8 \" > \"",          "planted.cpp:10 Parts List, colour",
      "planted.cpp:13 centre",
      "planted.cpp:19 grey",            "planted.md:3 \"...\", \" > \"",
      "planted.md:8 Mitcad, licence",
      "planted.cpp:14 @\"text\"",       "planted.cpp:16 ribbon, @\"text\"",
      "planted.cpp:20 Title Case",      "planted.cpp:21 deg, x in a size",
      "planted.md:9 Title Case, deg",   "planted.cpp:28 Mitcad",
      "planted.cpp:29 logDescription()", "planted.cpp:30 logDescription()",
      "planted.cpp:33 count before (s)", "planted.cpp:34 count before (s)",
      "planted.cpp:37 per cent",        "planted.cpp:38 per cent",
      "planted.cpp:40 per cent",        "planted.md:11 per cent",
      "planted.md:15 per cent",         "planted.cpp:43 neighbouring",
      "core/planted/src/lib.rs:6 '{x}'",  "core/planted/src/lib.rs:9 '{x}'",
      "core/planted/src/lib.rs:11 '{x}'", "core/planted/src/lib.rs:16 '{x}'",
      "core/planted/src/lib.rs:17 '{x}'", "core/planted/src/lib.rs:20 '{x}'",
      "core/planted/src/lib.rs:21 '{x}'",
      "spelling.md:1 colour",           "spelling.md:2 colour",
      "spelling.md:3 grey",             "spelling.md:6 licence",
      "spelling.md:8 mitre",            "spelling.md:14 colour, centre",
      "spelling.md:15 centre",          "spelling.md:22 per cent",
      "spelling.md:23 per cent",        "spelling.md:26 neighbouring",
      "command-notes/first-panel.md:3 colour",
      "command-notes/second-panel.md:5 centre",
      "command-notes/the-last.md:1 grey",
      "app/framework/ModelMessageTemplates.cpp:3 centre",
      "app/framework/ModelMessageTemplates.cpp:6 cancelled",
      "app/framework/ModelMessageTemplates.cpp:7 optimised",
      "app/framework/ModelMessageTemplates.cpp:8 bevelled",
      "src/planted.cpp:3 mitred",
      "src/planted.cpp:5 centre",
      "src/planted.hpp:1 cancelled",
      "src/planted.cpp:8 bevelling",
      "core/mcp/src/schemas/planted.rs:3 centre",
      "core/mcp/src/schemas/planted.rs:6 mitre",
      "core/mcp/src/schemas/planted.rs:8 colours",
      "core/mcp/src/catalog.rs:1 labelled, bevelled, bevelling",
  };
  std::set<std::string> got;
  for (const Violation& v : found) {
    got.insert(v.file + ":" + std::to_string(v.line) + " " + joined(v.rules));
  }
  int failures = 0;
  for (const std::string& e : expected) {
    if (!got.count(e)) {
      std::cout << "self-test: not found: " << e << "\n";
      ++failures;
    }
  }
  for (const std::string& g : got) {
    if (!expected.count(g)) {
      std::cout << "self-test: found, not planted: " << g << "\n";
      ++failures;
    }
  }
  std::cout << "self-test: " << got.size() << " planted texts found, " << failures << " failures\n";
  return failures == 0 ? 0 : 1;
}

} // namespace

int main(int argc, char** argv) {
  if (argc == 2 && std::string(argv[1]) == "--self-test") {
    try {
      return selfTest();
    } catch (const std::exception& error) {
      std::cerr << "mitcad-check-ui-strings: " << error.what() << "\n";
      return 2;
    }
  }
  std::vector<std::string> paths;
  std::vector<std::string> spelling;
  bool spellingOnly = false;
  for (int i = 1; i < argc; ++i) {
    const std::string arg = argv[i];
    if (arg == "--spelling") {
      spellingOnly = true;
    } else {
      (spellingOnly ? spelling : paths).push_back(arg);
    }
  }
  if (paths.empty() && spelling.empty()) {
    std::cerr << "usage: mitcad-check-ui-strings [DIR|FILE.md...] [--spelling DIR|FILE.md...] | --self-test\n";
    return 2;
  }
  std::vector<Violation> found;
  try {
    found = scan(paths, spelling);
  } catch (const std::exception& error) {
    std::cerr << "mitcad-check-ui-strings: " << error.what() << "\n";
    return 2;
  }
  for (const Violation& v : found) {
    std::string shown = v.text.substr(0, 70);
    while (!shown.empty() && (static_cast<unsigned char>(shown.back()) & 0xC0) == 0x80) {
      shown.pop_back(); // not in the middle of a character
    }
    if (!shown.empty() && (static_cast<unsigned char>(shown.back()) & 0x80)) {
      shown.pop_back();
    }
    std::cout << v.file << ":" << v.line << ": " << joined(v.rules) << ": \"" << shown << "\"\n";
  }
  std::cout << found.size() << " texts break the UI conventions (docs/ui-conventions.md, \"The check\")\n";
  return found.empty() ? 0 : 1;
}
