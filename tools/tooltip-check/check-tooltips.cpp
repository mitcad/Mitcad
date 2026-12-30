// SPDX-License-Identifier: MIT
//
// Keeps the app's tooltips short (docs/development.md, code conventions):
// a command's tooltip (CommandDef::tooltip, the ribbon and the menus) has at
// most 80 characters, any other control's at most 100. The detail belongs in
// the user guide.
//
//   mitcad-check-tooltips DIR...   scans the .cpp, .hpp and .mm files under
//                                  each DIR; prints every tooltip over its
//                                  limit as file:line and fails if any
//   mitcad-check-tooltips --self-test
//                                  checks the scan on planted sources
//
// The scan reads the source text, not the compiled program. It tokenises
// each file (comments and preprocessor lines left out, adjacent string
// literals joined, escapes counted as one character, UTF-8 counted in
// characters) and takes the string literals of:
// - calls of withTooltip and withTooltipFor (the argument), setToolTip, setTabToolTip and
//   QToolTip::showText (the text), withButton (the button's tip), and
//   setData/setItemData with Qt::ToolTipRole;
// - assignments and initialisations of a name that is a tooltip (tooltip,
//   toolTip, tip, or ending in Tip, Tooltip or ToolTip): `def.tooltip = ...`,
//   `item.toolTip = @"..."`, `const QString tip = ...`, what is added to
//   one (`tip += tr("...")`) and the lines streamed into one
//   (`tip << tr("...")`);
// - the texts of a list named like tooltips (tips, tooltips, toolTips, or
//   ending in Tips, Tooltips or ToolTips: `const QString tips[] = {...}`);
// - calls of a helper of the same file (or its .hpp/.cpp/.mm sibling) that
//   takes a string parameter named like a tooltip: the argument in that
//   place (`def("id", tr("Name"), "icon", tr("Tooltip"), ...)`);
// - calls of such a helper that takes a struct with a string member named
//   like a tooltip, declared in these files too: the value in that member's
//   place of the braced list (`add({"id", tr("Name"), run, tr("Tooltip")})`);
// - the rows of an array (or vector, QVector, QList, std::array) of such a
//   struct, named or not: the value in that member's place of each row
//   (`const Style kStyles[] = {{"id", "Name", "Tooltip"}, ...}`), also in
//   QT_TRANSLATE_NOOP, in a list that a function or lambda returns as one
//   (`return {{...}, ...};`) and in a row appended to one;
// - return statements of a function named like a tooltip.
// Each run of adjacent literals in such an expression is one text, so the
// branches of `cond ? tr("a") : tr("b")` count separately. A command's
// limit applies to `x.tooltip` of a variable declared as a CommandDef in
// the file, to a helper whose definition makes a CommandDef, and to the
// arrays of a struct and the lists of texts when the file gives one of these
// a tooltip of theirs (`def.tooltip = tr(row.tooltip)`, `= tips[i]`); every other tooltip has the input
// limit, also one that reaches its command in another file. Texts built at
// run time are not seen.
//
// In the files of kKeptTogether a tooltip also keeps a number and its unit,
// and a number's groups of digits, together with a nonbreaking space
// (docs/ui/words.md, "Values and keys"; mitcad#6613).
//
// A tooltip has no aside in parentheses; the scan finds the one that is
// always one, a range of values: "(0 to 1)" (mitcad#7182).
//
// A key at a tooltip's end is formatted by the system's names
// (QKeySequence::NativeText; docs/ui/words.md, "Values and keys"): the scan
// finds a key's name written into the text, "(Home)" or "(Ctrl+F)"
// (mitcad#7256), also Enter's, "(Enter)", and a modifier's with a click,
// "(Shift+click places)" (mitcad#7257). A letter alone, "(X)", is a unit or
// a command's key, which the scan cannot tell apart.

#include <algorithm>
#include <atomic>
#include <cctype>
#include <cstddef>
#include <filesystem>
#include <fstream>
#include <future>
#include <iostream>
#include <iterator>
#include <map>
#include <set>
#include <sstream>
#include <string>
#include <utility>
#include <vector>

namespace {

constexpr int kCommandLimit = 80;
constexpr int kInputLimit = 100;

// The files whose tooltips are checked for an ordinary space in a value.
const char* const kKeptTogether[] = {
    "app/simulate/MainWindowSimulateContacts.cpp", "app/simulate/MainWindowSimulateFatigue.cpp",
    "app/simulate/MainWindowSimulateLoadCases.cpp", "app/simulate/MainWindowSimulatePump.cpp"};

// The keys a tooltip names, beside F1 to F35 and, after a modifier, a letter
// or a digit.
const char* const kKeys[] = {"Enter", "Return", "Esc",     "Escape",    "Space", "Tab",    "Home",      "End", "Left",
                             "Right", "Up",     "Down",    "Page Up",   "Page Down", "Del", "Delete", "Backspace",
                             "Ins",   "Insert"};

// The units a value may have in a tooltip, as written after the number.
const char* const kUnits[] = {
    "%", "°", "°C", "°F", "mm", "mm²", "mm³", "mm/s", "mm²/s", "cm", "cm²", "cm³", "m", "m²", "m³", "m/s", "m/s²",
    "µm", "in", "ft", "l", "g", "kg", "g/cm³", "kg/m³", "N", "kN", "Nm", "N·m", "N·mm", "Pa", "kPa", "MPa", "GPa",
    "bar", "W", "kW", "J", "K", "s", "ms", "min", "h", "Hz", "kHz", "rpm"};

enum class Kind { Ident, String, Number, Punct };

struct Token {
  Kind kind;
  std::string text; // a string literal's decoded content
  int line;
};

bool identStart(char c) {
  return (c >= 'A' && c <= 'Z') || (c >= 'a' && c <= 'z') || c == '_';
}
bool identChar(char c) {
  return identStart(c) || (c >= '0' && c <= '9');
}
bool digit(char c) {
  return c >= '0' && c <= '9';
}

// The characters of a UTF-8 text (continuation bytes not counted).
int characters(const std::string& text) {
  int count = 0;
  for (unsigned char c : text) {
    if ((c & 0xC0) != 0x80) {
      ++count;
    }
  }
  return count;
}

// Whether a file is one of kKeptTogether.
bool keepsTogether(const std::string& path) {
  return std::any_of(std::begin(kKeptTogether), std::end(kKeptTogether),
                     [&path](const char* file) { return path == file; });
}

// Whether an ordinary space stands between a number and its unit, or
// between two of a number's groups of digits ("210 000").
bool splitsValue(const std::string& text) {
  for (std::size_t i = 1; i + 1 < text.size(); ++i) {
    if (text[i] != ' ' || !digit(text[i - 1])) {
      continue;
    }
    std::string word = text.substr(i + 1, text.find_first_of(" \n\t", i + 1) - (i + 1));
    while (!word.empty() && std::string(",;:.)").find(word.back()) != std::string::npos) {
      word.pop_back();
    }
    if (word.empty()) {
      continue;
    }
    if (digit(word.front()) ||
        std::any_of(std::begin(kUnits), std::end(kUnits), [&word](const char* unit) { return word == unit; })) {
      return true;
    }
  }
  return false;
}

// Whether a range of values stands in parentheses: "(0.01 to 100)".
bool rangeAside(const std::string& text) {
  const auto number = [&text](std::size_t& i) {
    const std::size_t start = i;
    while (i < text.size() && (digit(text[i]) || text[i] == '.')) {
      ++i;
    }
    return i > start;
  };
  for (std::size_t open = text.find('('); open != std::string::npos; open = text.find('(', open + 1)) {
    std::size_t i = open + 1;
    if (number(i) && text.compare(i, 4, " to ") == 0 && number(i += 4) && i < text.size() && text[i] == ')') {
      return true;
    }
  }
  return false;
}

// Whether a key's name or a shortcut stands in parentheses, alone or in a
// list, or a modifier with a click: "(Home)", "(Ctrl+Shift+F)",
// "(Enter, Esc)", "(Enter; Shift-click: …)", "(Shift+click places)".
bool keyAside(const std::string& text) {
  const auto key = [](std::string name) {
    bool modified = false;
    for (bool more = true; more;) {
      more = false;
      for (const char* modifier : {"Ctrl+", "Shift+", "Alt+", "Meta+", "Cmd+", "Ctrl-", "Shift-", "Alt-"}) {
        const std::string prefix = modifier;
        if (name.compare(0, prefix.size(), prefix) == 0) {
          name.erase(0, prefix.size());
          modified = true;
          more = true;
        }
      }
    }
    if (std::any_of(std::begin(kKeys), std::end(kKeys), [&name](const char* known) { return name == known; })) {
      return true;
    }
    if (modified && name.compare(0, 5, "click") == 0) {
      return true;
    }
    if (name.size() == 1) {
      return modified && (digit(name[0]) || (name[0] >= 'A' && name[0] <= 'Z'));
    }
    return (name.size() == 2 || name.size() == 3) && name[0] == 'F' &&
           std::all_of(name.begin() + 1, name.end(), digit);
  };
  for (std::size_t open = text.find('('); open != std::string::npos; open = text.find('(', open + 1)) {
    const std::size_t close = text.find(')', open);
    if (close == std::string::npos) {
      return false;
    }
    for (std::size_t from = open + 1; from < close;) {
      const std::size_t to = std::min({close, text.find(", ", from), text.find("; ", from)});
      if (key(text.substr(from, to - from))) {
        return true;
      }
      from = to + 2;
    }
  }
  return false;
}

class Lexer {
public:
  explicit Lexer(const std::string& source) : m_s(source) {}

  std::vector<Token> run() {
    std::vector<Token> tokens;
    bool lineStart = true;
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
      if (c == '@' && peek(1) == '"') { // an Objective-C string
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
            tokens.push_back(string());
            continue;
          }
        }
        if (m_i < m_s.size() && m_s[m_i] == '\'' &&
            (word == "u8" || word == "u" || word == "U" || word == "L")) {
          tokens.push_back(character());
          continue;
        }
        tokens.push_back({Kind::Ident, word, m_line});
        continue;
      }
      if (digit(c) || (c == '.' && digit(peek(1)))) {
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
        tokens.push_back({Kind::Number, m_s.substr(start, m_i - start), m_line});
        continue;
      }
      if (c == '"') {
        tokens.push_back(string());
        continue;
      }
      if (c == '\'') {
        tokens.push_back(character());
        continue;
      }
      static const char* const pairs[] = {"::", "->", "==", "!=", "<=", ">=", "+=", "-=", "*=", "/=", "%=",
                                          "&=", "|=", "^=", "&&", "||", "<<", ">>", "++", "--"};
      std::string op(1, c);
      for (const char* pair : pairs) {
        if (c == pair[0] && peek(1) == pair[1]) {
          op = pair;
          break;
        }
      }
      m_i += op.size();
      tokens.push_back({Kind::Punct, op, m_line});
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

  // An escape sequence after the backslash, as one character.
  std::string escape() {
    const char e = m_s[m_i++];
    switch (e) {
    case 'n': return "\n";
    case 't': return "\t";
    case 'r': return "\r";
    case '0': case '1': case '2': case '3': case '4': case '5': case '6': case '7': {
      for (int k = 0; k < 2 && m_i < m_s.size() && m_s[m_i] >= '0' && m_s[m_i] <= '7'; ++k) {
        ++m_i;
      }
      return "?";
    }
    case 'x':
      while (m_i < m_s.size() && std::isxdigit(static_cast<unsigned char>(m_s[m_i]))) {
        ++m_i;
      }
      return "?";
    case 'u': m_i += 4; return "?";
    case 'U': m_i += 8; return "?";
    default: return std::string(1, e);
    }
  }

  Token string() {
    const int line = m_line;
    std::string text;
    ++m_i; // the opening quote
    while (m_i < m_s.size() && m_s[m_i] != '"' && m_s[m_i] != '\n') {
      if (m_s[m_i] == '\\' && m_i + 1 < m_s.size()) {
        ++m_i;
        text += escape();
      } else {
        text += m_s[m_i++];
      }
    }
    ++m_i; // the closing quote
    return {Kind::String, text, line};
  }

  Token rawString() {
    const int line = m_line;
    ++m_i; // the quote
    const std::size_t open = m_s.find('(', m_i);
    if (open == std::string::npos) {
      m_i = m_s.size();
      return {Kind::String, "", line};
    }
    const std::string close = ")" + m_s.substr(m_i, open - m_i) + "\"";
    const std::size_t end = m_s.find(close, open + 1);
    const std::size_t stop = end == std::string::npos ? m_s.size() : end;
    const std::string text = m_s.substr(open + 1, stop - open - 1);
    m_line += static_cast<int>(std::count(text.begin(), text.end(), '\n'));
    m_i = end == std::string::npos ? m_s.size() : end + close.size();
    return {Kind::String, text, line};
  }

  Token character() {
    const int line = m_line;
    ++m_i;
    while (m_i < m_s.size() && m_s[m_i] != '\'' && m_s[m_i] != '\n') {
      m_i += m_s[m_i] == '\\' ? 2 : 1;
    }
    ++m_i;
    return {Kind::Number, "'c'", line};
  }

  const std::string& m_s;
  std::size_t m_i = 0;
  int m_line = 1;
};

struct Violation {
  std::string file;
  int line;
  int length;
  int limit;
  std::string text;
};

// A tooltip with another fault: an ordinary space inside a value
// (kKeptTogether), a range in parentheses (rangeAside).
struct Split {
  std::string file;
  int line;
  std::string text;
};

struct Source {
  std::string path; // as printed
  std::vector<Token> tokens;
};

// A helper that takes a tooltip: the place of that parameter and its limit.
struct Helper {
  std::size_t index;
  int limit;
  bool lambda; // a local lambda: `x.name(` is something else
  // The parameter is a struct: its tooltips' places in the braced list.
  std::vector<std::size_t> members;
};

bool isTipName(const std::string& name) {
  const auto endsWith = [&name](const std::string& tail) {
    return name.size() > tail.size() && name.compare(name.size() - tail.size(), tail.size(), tail) == 0;
  };
  return name == "tooltip" || name == "toolTip" || name == "tip" || endsWith("Tip") || endsWith("Tooltip") ||
         endsWith("ToolTip");
}

// Whether a name is that of a list of tooltips.
bool isTipListName(const std::string& name) {
  return name == "tips" || (name.size() > 1 && name.back() == 's' && isTipName(name.substr(0, name.size() - 1)));
}

bool opens(const Token& t) {
  return t.kind == Kind::Punct && (t.text == "(" || t.text == "[" || t.text == "{");
}
bool closes(const Token& t) {
  return t.kind == Kind::Punct && (t.text == ")" || t.text == "]" || t.text == "}");
}
bool punct(const Token& t, const char* text) {
  return t.kind == Kind::Punct && t.text == text;
}

// The index of the bracket that closes the one at `open` (or the end).
std::size_t matching(const std::vector<Token>& tokens, std::size_t open) {
  int depth = 0;
  for (std::size_t i = open; i < tokens.size(); ++i) {
    if (opens(tokens[i])) {
      ++depth;
    } else if (closes(tokens[i]) && --depth == 0) {
      return i;
    }
  }
  return tokens.size();
}

// The arguments of a call whose "(" is at `open`, as [begin, end) ranges.
std::vector<std::pair<std::size_t, std::size_t>> arguments(const std::vector<Token>& tokens, std::size_t open) {
  std::vector<std::pair<std::size_t, std::size_t>> args;
  const std::size_t close = matching(tokens, open);
  std::size_t begin = open + 1;
  int depth = 0;
  for (std::size_t i = open + 1; i < close; ++i) {
    if (opens(tokens[i])) {
      ++depth;
    } else if (closes(tokens[i])) {
      --depth;
    } else if (depth == 0 && punct(tokens[i], ",")) {
      args.emplace_back(begin, i);
      begin = i + 1;
    }
  }
  if (close > begin) {
    args.emplace_back(begin, close);
  }
  return args;
}

// The end of the expression that starts at `begin`: the ";" or "," at its
// own depth, or the bracket that closes around it.
std::size_t expressionEnd(const std::vector<Token>& tokens, std::size_t begin) {
  int depth = 0;
  for (std::size_t i = begin; i < tokens.size(); ++i) {
    if (opens(tokens[i])) {
      ++depth;
    } else if (closes(tokens[i])) {
      if (--depth < 0) {
        return i;
      }
    } else if (depth == 0 && (punct(tokens[i], ";") || punct(tokens[i], ","))) {
      return i;
    }
  }
  return tokens.size();
}

// The "{" of the value [begin, end) when it is a braced list, `{...}` or
// `Spec{...}`; `end` for any other value.
std::size_t bracedList(const std::vector<Token>& tokens, std::size_t begin, std::size_t end) {
  while (begin < end && (tokens[begin].kind == Kind::Ident || punct(tokens[begin], "::"))) {
    ++begin;
  }
  return begin < end && punct(tokens[begin], "{") ? begin : end;
}

// Whether a type's word makes it a text.
bool isStringType(const std::string& word) {
  return word == "QString" || word == "char" || word == "NSString";
}

// The places of the tooltips among the data members of the struct `type`
// whose "{" is at `open`, as a braced list gives their values. None when it
// has a constructor: the list is then the constructor's arguments.
std::vector<std::size_t> tooltipMembers(const std::vector<Token>& tokens, std::size_t open, const std::string& type) {
  static const std::set<std::string> kNoMember = {"class",  "enum",    "friend", "operator", "static",
                                                  "struct", "typedef", "union",  "using"};
  const std::size_t close = matching(tokens, open);
  std::vector<std::size_t> tips;
  std::size_t place = 0;
  for (std::size_t i = open + 1; i < close; ++i) { // a declaration a round
    std::string name; // the last word before the default value
    bool member = true;
    bool text = false;
    bool value = false; // in the default value
    int angle = 0;      // in a type's template arguments
    const auto finish = [&] {
      if (member && !name.empty()) {
        if (text && isTipName(name)) {
          tips.push_back(place);
        }
        ++place;
      }
      name.clear();
      value = false;
    };
    for (; i < close && !punct(tokens[i], ";"); ++i) {
      const Token& token = tokens[i];
      if (opens(token)) {
        const std::size_t end = matching(tokens, i);
        if (token.text == "(" && !value && angle == 0) {
          if (name == type) {
            return {};
          }
          if (end + 1 < close && punct(tokens[end + 1], "(")) {
            value = true; // a pointer to a function: `void (*run)()`
          } else {
            member = false; // a function
          }
        }
        i = end;
        if (token.text == "{") {
          if (!member) {
            break; // a function's body: no ";" after it
          }
          value = true;
        }
      } else if (punct(token, "=")) {
        value = true;
      } else if (punct(token, ",") && angle == 0) {
        finish(); // `QString name, tooltip;`
      } else if (value) {
        continue;
      } else if (punct(token, "<")) {
        ++angle;
      } else if (punct(token, ">")) {
        --angle;
      } else if (punct(token, ">>")) {
        angle -= 2;
      } else if (token.kind == Kind::Ident && angle == 0) {
        member = member && kNoMember.count(token.text) == 0;
        text = text || isStringType(token.text);
        name = token.text;
      }
    }
    finish();
  }
  return tips;
}

// A struct: its tooltips' places (tooltipMembers) and its definition's first
// word, which tells two structs of one name apart (nullptr: no struct).
struct Struct {
  std::vector<std::size_t> tips;
  const Token* at = nullptr;
};

// The structs by name.
using Structs = std::map<std::string, Struct>;

bool ident(const std::vector<Token>& tokens, std::size_t i, const char* text = nullptr) {
  return i < tokens.size() && tokens[i].kind == Kind::Ident && (text == nullptr || tokens[i].text == text);
}

// The "{" of the struct whose definition starts at `i`, named or not; 0 when
// none does.
std::size_t structBody(const std::vector<Token>& tokens, std::size_t i) {
  if (!ident(tokens, i, "struct")) {
    return 0;
  }
  std::size_t open = i + 1;
  if (ident(tokens, open)) {
    ++open;
  }
  if (ident(tokens, open, "final")) {
    ++open;
  }
  return open < tokens.size() && punct(tokens[open], "{") ? open : 0;
}

// Takes the struct whose definition starts at `i`, if one with a name does.
void collectStruct(const std::vector<Token>& tokens, std::size_t i, Structs& structs) {
  const std::size_t open = structBody(tokens, i);
  if (open != 0 && ident(tokens, i + 1)) {
    const std::string& name = tokens[i + 1].text;
    structs[name] = {tooltipMembers(tokens, open, name), &tokens[i]};
  }
}

// The first place from `k` on that is no part of a reference or pointer
// (`const Spec& const`, `Spec*`).
std::size_t afterReference(const std::vector<Token>& tokens, std::size_t k) {
  while (k < tokens.size() &&
         (punct(tokens[k], "&") || punct(tokens[k], "&&") || punct(tokens[k], "*") || ident(tokens, k, "const"))) {
    ++k;
  }
  return k;
}

// An array of a struct with tooltips.
struct Table {
  std::string name; // "": a list without a name
  Struct of;        // its `at` nullptr: no array
  // Its rows as far as they stand here, as [begin, end) ranges.
  std::vector<std::pair<std::size_t, std::size_t>> rows;
};

// Adds the rows of the braced list at `list`. The rows of a std::array stand
// in a list of its own inside that one: `{{ {...}, {...} }}`.
void addRows(const std::vector<Token>& tokens, std::size_t list, bool stdArray, Table& table) {
  auto rows = arguments(tokens, list);
  if (stdArray && rows.size() == 1 && punct(tokens[rows[0].first], "{")) {
    const auto inner = arguments(tokens, rows[0].first);
    if (!inner.empty() && bracedList(tokens, inner[0].first, inner[0].second) != inner[0].second) {
      rows = inner;
    }
  }
  table.rows.insert(table.rows.end(), rows.begin(), rows.end());
}

// Adds the rows that the function whose body is at `body` returns
// (`return {...};`), without what a lambda in it returns.
void addReturned(const std::vector<Token>& tokens, std::size_t body, bool stdArray, Table& table) {
  const std::size_t end = matching(tokens, body);
  for (std::size_t k = body + 1; k + 1 < end; ++k) {
    if (ident(tokens, k, "return") && punct(tokens[k + 1], "{")) {
      addRows(tokens, k + 1, stdArray, table);
    }
    const bool index = punct(tokens[k - 1], "]") || punct(tokens[k - 1], ")") ||
                       (ident(tokens, k - 1) && !ident(tokens, k - 1, "return"));
    if (!punct(tokens[k], "[") || index) {
      continue;
    }
    std::size_t inner = matching(tokens, k) + 1; // of a lambda, `[...](...) -> T {`
    while (inner < end && !punct(tokens[inner], "{") && !punct(tokens[inner], ";") && !punct(tokens[inner], ",") &&
           !closes(tokens[inner])) {
      inner = punct(tokens[inner], "(") ? matching(tokens, inner) + 1 : inner + 1;
    }
    if (inner < end && punct(tokens[inner], "{")) {
      k = matching(tokens, inner);
    }
  }
}

// The array whose type is at `i`: a struct's name (`Spec all[]`, the Spec of
// `std::vector<Spec> all`, of a function's `QVector<Spec> all()`) or the
// definition of a struct (`struct {...} all[]`).
Table tableAt(const std::vector<Token>& tokens, std::size_t i, const Structs& structs) {
  static const std::set<std::string> kContainers = {"array", "vector", "initializer_list", "QList", "QVector"};
  Table table;
  std::size_t k = i + 1; // where the name comes
  std::string container;
  bool result = false; // of a lambda: `-> QVector<Spec> {`
  if (const std::size_t open = structBody(tokens, i)) {
    const std::string type = ident(tokens, i + 1) ? tokens[i + 1].text : std::string();
    table.of = {tooltipMembers(tokens, open, type), &tokens[i]};
    k = matching(tokens, open) + 1;
  } else if (ident(tokens, i) && structs.count(tokens[i].text)) {
    table.of = structs.at(tokens[i].text);
    // The first word of a type with its namespaces.
    const auto start = [&tokens](std::size_t word) {
      while (word >= 2 && punct(tokens[word - 1], "::") && ident(tokens, word - 2)) {
        word -= 2;
      }
      return word;
    };
    std::size_t first = start(i);
    if (first >= 1 && ident(tokens, first - 1, "const")) {
      --first;
    }
    if (first >= 2 && punct(tokens[first - 1], "<") && kContainers.count(tokens[first - 2].text)) {
      container = tokens[first - 2].text;
      const std::size_t before = start(first - 2);
      result = before >= 1 && punct(tokens[before - 1], "->");
      while (k < tokens.size() && !punct(tokens[k], ">")) { // `std::array<Spec, 3>`
        if (opens(tokens[k]) || closes(tokens[k]) || punct(tokens[k], ";") || punct(tokens[k], "<") ||
            punct(tokens[k], ">>")) {
          return {};
        }
        ++k;
      }
      ++k;
    }
  }
  if (table.of.tips.empty()) {
    return {};
  }
  k = afterReference(tokens, k);
  while (ident(tokens, k)) { // `all`, or a member function's `Panel::all`
    table.name = tokens[k].text;
    ++k;
    if (k < tokens.size() && punct(tokens[k], "::")) {
      ++k;
    } else {
      break;
    }
  }
  const auto at = [&tokens, &k](const char* text) { return k < tokens.size() && punct(tokens[k], text); };
  const bool stdArray = container == "array";
  if (container.empty()) {
    if (table.name.empty() || !at("[")) {
      return {};
    }
    k = matching(tokens, k) + 1;
    if (at("[")) {
      return {}; // an array of arrays
    }
  } else if (!table.name.empty() && at("(")) { // a function
    k = matching(tokens, k) + 1;
    while (ident(tokens, k)) {
      ++k; // const, override, noexcept
    }
    result = true;
  }
  if (result) {
    if (at("{")) {
      addReturned(tokens, k, stdArray, table);
    }
    return table;
  }
  if (at("=")) {
    ++k;
  }
  if (at("{")) {
    addRows(tokens, k, stdArray, table);
  }
  return table;
}

// The tooltips' places of the struct that the parameter [begin, end) takes
// (`const Spec& spec`); none for any other parameter or a call's argument.
std::vector<std::size_t> structParameter(const std::vector<Token>& tokens, std::size_t begin, std::size_t end,
                                         const Structs& structs) {
  std::size_t k = begin;
  if (k < end && tokens[k].kind == Kind::Ident && tokens[k].text == "const") {
    ++k;
  }
  while (k + 1 < end && tokens[k].kind == Kind::Ident && punct(tokens[k + 1], "::")) {
    k += 2;
  }
  if (k >= end || tokens[k].kind != Kind::Ident) {
    return {};
  }
  const auto found = structs.find(tokens[k].text);
  ++k;
  while (k < end && (punct(tokens[k], "&") || punct(tokens[k], "&&") ||
                     (tokens[k].kind == Kind::Ident && tokens[k].text == "const"))) {
    ++k;
  }
  const bool named = k < end && tokens[k].kind == Kind::Ident && (k + 1 == end || punct(tokens[k + 1], "="));
  return found != structs.end() && named ? found->second.tips : std::vector<std::size_t>();
}

class Checker {
public:
  std::vector<Violation> violations;
  std::vector<Split> splits;
  std::vector<Split> ranges;
  std::vector<Split> keys;

  void check(const std::vector<Source>& sources) {
    // Siblings share their helpers, structs and CommandDef names (Foo.hpp,
    // Foo.cpp).
    std::map<std::string, std::vector<const Source*>> families;
    for (const Source& source : sources) {
      families[stem(source.path)].push_back(&source);
    }
    for (const auto& family : families) {
      std::map<std::string, Helper> helpers;
      std::set<std::string> commandDefs;
      std::set<std::pair<const Source*, std::size_t>> definitions;
      Structs structs;
      for (const Source* source : family.second) { // Foo.cpp comes before Foo.hpp
        for (std::size_t i = 0; i < source->tokens.size(); ++i) {
          collectStruct(source->tokens, i, structs);
        }
      }
      for (const Source* source : family.second) {
        collect(*source, helpers, commandDefs, definitions, structs);
      }
      m_tables.clear();
      m_commandStructs.clear();
      m_lists.clear();
      m_commandLists.clear();
      m_seen.clear();
      for (const Source* source : family.second) {
        scan(*source, helpers, commandDefs, definitions, structs);
      }
      for (const auto& table : m_tables) { // known only now: which are commands'
        measureTable(*table.first, table.second);
      }
      for (const List& list : m_lists) {
        measureTexts(*list.source, list.open, matching(list.source->tokens, list.open),
                     m_commandLists.count(list.name) ? kCommandLimit : kInputLimit);
      }
    }
  }

private:
  static std::string stem(const std::string& path) {
    const std::size_t dot = path.rfind('.');
    return dot == std::string::npos ? path : path.substr(0, dot);
  }

  // The helpers with a tooltip parameter and the names declared CommandDef.
  static void collect(const Source& source, std::map<std::string, Helper>& helpers,
                      std::set<std::string>& commandDefs,
                      std::set<std::pair<const Source*, std::size_t>>& definitions, Structs& structs) {
    const std::vector<Token>& t = source.tokens;
    for (std::size_t i = 0; i < t.size(); ++i) {
      collectStruct(t, i, structs); // of two with one name, the nearest above
      if (t[i].kind == Kind::Ident && t[i].text == "CommandDef") {
        std::size_t j = i + 1;
        while (j < t.size() && (punct(t[j], "&") || punct(t[j], "*") || punct(t[j], "&&") ||
                                (t[j].kind == Kind::Ident && t[j].text == "const"))) {
          ++j;
        }
        if (j < t.size() && t[j].kind == Kind::Ident) {
          commandDefs.insert(t[j].text);
        }
      }
      if (!punct(t[i], "(") || i == 0) {
        continue;
      }
      // The name of a function (`name(`) or a lambda (`name = [...](`).
      std::string name;
      std::size_t nameAt = 0;
      bool lambda = false;
      if (t[i - 1].kind == Kind::Ident) {
        name = t[i - 1].text;
        nameAt = i - 1;
      } else if (punct(t[i - 1], "]")) {
        std::size_t depth = 0;
        std::size_t k = i - 1;
        for (;; --k) {
          if (punct(t[k], "]")) {
            ++depth;
          } else if (punct(t[k], "[") && --depth == 0) {
            break;
          }
          if (k == 0) {
            break;
          }
        }
        if (k >= 2 && punct(t[k - 1], "=") && t[k - 2].kind == Kind::Ident) {
          name = t[k - 2].text;
          nameAt = k - 2;
          lambda = true;
        }
      }
      if (name.empty()) {
        continue;
      }
      const auto params = arguments(t, i);
      for (std::size_t p = 0; p < params.size(); ++p) {
        // A parameter: a string type and a tooltip's name (before a default),
        // or a struct with such a member.
        bool stringType = false;
        std::string last;
        for (std::size_t k = params[p].first; k < params[p].second; ++k) {
          if (punct(t[k], "=")) {
            break;
          }
          if (t[k].kind == Kind::Ident) {
            if (isStringType(t[k].text)) {
              stringType = true;
            }
            last = t[k].text;
          }
        }
        std::vector<std::size_t> members;
        if (!stringType || last == "QString" || !isTipName(last)) {
          members = structParameter(t, params[p].first, params[p].second, structs);
          if (members.empty()) {
            continue;
          }
        }
        // Its limit: a command's when its definition makes a CommandDef.
        int limit = kInputLimit;
        for (std::size_t k = nameAt; k > 0 && k + 8 > nameAt; --k) {
          if (t[k - 1].kind == Kind::Ident && t[k - 1].text == "CommandDef") {
            limit = kCommandLimit;
          }
          if (punct(t[k - 1], ";") || punct(t[k - 1], "}") || punct(t[k - 1], "{")) {
            break;
          }
        }
        std::size_t after = matching(t, i) + 1;
        while (after < t.size() && !punct(t[after], "{") && !punct(t[after], ";") && !punct(t[after], ",") &&
               !punct(t[after], ")")) {
          ++after;
        }
        if (after < t.size() && punct(t[after], "{")) {
          const std::size_t end = matching(t, after);
          for (std::size_t k = after; k < end; ++k) {
            if (t[k].kind == Kind::Ident && t[k].text == "CommandDef") {
              limit = kCommandLimit;
            }
          }
        }
        helpers[name] = {p, limit, lambda, members};
        definitions.insert({&source, nameAt});
      }
    }
  }

  // The texts of the expression [begin, end), each once.
  void measureTexts(const Source& source, std::size_t begin, std::size_t end, int limit) {
    const std::vector<Token>& t = source.tokens;
    std::set<std::size_t>& seen = m_seen[&source];
    for (std::size_t k = begin; k < end; ++k) {
      if (t[k].kind != Kind::String || seen.count(k)) {
        continue;
      }
      std::string text;
      const std::size_t first = k;
      while (k < end && t[k].kind == Kind::String) {
        seen.insert(k);
        text += t[k].text;
        ++k;
      }
      const int length = characters(text);
      if (length > limit) {
        violations.push_back({source.path, t[first].line, length, limit, text});
      }
      if (keepsTogether(source.path) && splitsValue(text)) {
        splits.push_back({source.path, t[first].line, text});
      }
      if (rangeAside(text)) {
        ranges.push_back({source.path, t[first].line, text});
      }
      if (keyAside(text)) {
        keys.push_back({source.path, t[first].line, text});
      }
    }
  }

  // The tooltips of an array's rows; a row that ends before its tooltip has
  // none.
  void measureTable(const Source& source, const Table& table) {
    const std::vector<Token>& t = source.tokens;
    const int limit = m_commandStructs.count(table.of.at) ? kCommandLimit : kInputLimit;
    for (const auto& row : table.rows) {
      const std::size_t list = bracedList(t, row.first, row.second);
      if (list == row.second) {
        continue;
      }
      const auto values = arguments(t, list);
      for (const std::size_t tip : table.of.tips) {
        if (tip < values.size()) {
          measureTexts(source, values[tip].first, values[tip].second, limit);
        }
      }
    }
  }

  void scan(const Source& source, const std::map<std::string, Helper>& helpers,
            const std::set<std::string>& commandDefs,
            const std::set<std::pair<const Source*, std::size_t>>& definitions, Structs& structs) {
    const std::vector<Token>& t = source.tokens;
    // By name, the struct of an array's rows and of one row (`Spec& spec`).
    std::map<std::string, Struct> tables;
    std::map<std::string, const Token*> rows;
    const auto declared = [&](std::size_t i) {
      collectStruct(t, i, structs); // of two with one name, the nearest above
      const Table table = tableAt(t, i, structs);
      if (table.of.at != nullptr) {
        tables[table.name] = table.of;
        if (!table.rows.empty()) {
          m_tables.emplace_back(&source, table);
        }
      }
      if ((t[i].text == "append" || t[i].text == "push_back") && i >= 2 && punct(t[i + 1], "(") &&
          (punct(t[i - 1], ".") || punct(t[i - 1], "->")) && ident(t, i - 2) && tables.count(t[i - 2].text)) {
        m_tables.emplace_back(&source, Table{t[i - 2].text, tables[t[i - 2].text], arguments(t, i + 1)});
      }
      const auto type = structs.find(t[i].text);
      const std::size_t k = afterReference(t, i + 1);
      if (!ident(t, k) || k + 1 >= t.size()) {
        return;
      }
      if (type != structs.end()) {
        rows[t[k].text] = type->second.at;
      } else if (t[i].text == "auto") {
        rows.erase(t[k].text);
        if (punct(t[k + 1], ":")) { // `for (const auto& spec : specs())`
          const std::size_t end = expressionEnd(t, k + 2);
          for (std::size_t j = k + 2; j < end; ++j) {
            if (ident(t, j) && tables.count(t[j].text)) {
              rows[t[k].text] = tables[t[j].text].at;
            }
          }
        }
      }
    };
    const auto measure = [&](std::size_t begin, std::size_t end, int limit) {
      for (std::size_t k = begin + 2; limit == kCommandLimit && k < end; ++k) {
        // A row's tooltip given to a command: `spec.tooltip`.
        if (ident(t, k) && isTipName(t[k].text) && (punct(t[k - 1], ".") || punct(t[k - 1], "->")) &&
            ident(t, k - 2) && rows.count(t[k - 2].text)) {
          m_commandStructs.insert(rows[t[k - 2].text]);
        }
      }
      for (std::size_t k = begin; limit == kCommandLimit && k + 1 < end; ++k) {
        if (ident(t, k) && isTipListName(t[k].text) && punct(t[k + 1], "[")) { // `tips[i]`
          m_commandLists.insert(t[k].text);
        }
      }
      measureTexts(source, begin, end, limit);
    };
    const auto argument = [&](std::size_t open, std::size_t index, int limit) {
      const auto args = arguments(t, open);
      if (index < args.size()) {
        measure(args[index].first, args[index].second, limit);
      }
    };
    // A struct given as a braced list, `add({...})` or `add(Spec{...})`; a
    // list that ends before its tooltip has none.
    const auto listed = [&](std::size_t open, const Helper& helper) {
      const auto args = arguments(t, open);
      if (helper.index >= args.size()) {
        return;
      }
      const std::size_t list = bracedList(t, args[helper.index].first, args[helper.index].second);
      if (list != args[helper.index].second) {
        for (const std::size_t member : helper.members) {
          argument(list, member, helper.limit);
        }
      }
    };
    for (std::size_t i = 0; i + 1 < t.size(); ++i) {
      if (t[i].kind != Kind::Ident) {
        continue;
      }
      declared(i);
      const std::string& name = t[i].text;
      if (punct(t[i + 1], "(")) {
        if (name == "withTooltip" || name == "withTooltipFor" || name == "setToolTip") {
          argument(i + 1, 0, kInputLimit);
        } else if (name == "setTabToolTip" || name == "showText" || name == "withButton") {
          argument(i + 1, 1, kInputLimit);
        } else if (name == "setData" || name == "setItemData") {
          const std::size_t close = matching(t, i + 1);
          bool role = false;
          for (std::size_t k = i + 1; k < close; ++k) {
            role = role || (t[k].kind == Kind::Ident && t[k].text == "ToolTipRole");
          }
          if (role) {
            measure(i + 2, close, kInputLimit);
          }
        } else if (helpers.count(name) && !definitions.count({&source, i})) {
          const Helper& helper = helpers.at(name);
          const bool member = i > 0 && (punct(t[i - 1], ".") || punct(t[i - 1], "->"));
          if (helper.lambda && member) {
            // something else's function
          } else if (helper.members.empty()) {
            argument(i + 1, helper.index, helper.limit);
          } else {
            listed(i + 1, helper);
          }
        }
        if (isTipName(name)) {
          // A function named like a tooltip: what it returns.
          std::size_t after = matching(t, i + 1) + 1;
          while (after < t.size() && t[after].kind == Kind::Ident) {
            ++after; // const, override, noexcept
          }
          if (after < t.size() && punct(t[after], "{")) {
            const std::size_t end = matching(t, after);
            for (std::size_t k = after; k < end; ++k) {
              if (t[k].kind == Kind::Ident && t[k].text == "return") {
                measure(k + 1, expressionEnd(t, k + 1), kInputLimit);
              }
            }
          }
        }
        continue;
      }
      if (isTipName(name) && punct(t[i + 1], "<<")) { // a list of lines: each one
        std::size_t end = i + 2;
        while (end < t.size() && !punct(t[end], ";")) {
          ++end;
        }
        measure(i + 2, end, kInputLimit);
      }
      if (isTipListName(name) && !(i > 0 && (ident(t, i - 1, "struct") || ident(t, i - 1, "class")))) {
        std::size_t open = punct(t[i + 1], "[") ? matching(t, i + 1) + 1 : i + 1;
        if (open < t.size() && punct(t[open], "=")) {
          ++open;
        }
        if (open < t.size() && punct(t[open], "{")) {
          m_lists.push_back({&source, name, open});
        }
      }
      if (isTipName(name) && (punct(t[i + 1], "=") || punct(t[i + 1], "+="))) {
        int limit = kInputLimit;
        if (name == "tooltip" && i >= 2 && (punct(t[i - 1], ".") || punct(t[i - 1], "->")) &&
            t[i - 2].kind == Kind::Ident && commandDefs.count(t[i - 2].text)) {
          limit = kCommandLimit;
        }
        measure(i + 2, expressionEnd(t, i + 2), limit);
      }
    }
  }

  // A list of tooltips: its name and its "{".
  struct List {
    const Source* source;
    std::string name;
    std::size_t open;
  };

  // Of the sources of one name (check): the arrays' rows, the structs
  // whose tooltips a command gets, the same of the lists of texts, and the
  // literals already measured.
  std::vector<std::pair<const Source*, Table>> m_tables;
  std::set<const Token*> m_commandStructs;
  std::vector<List> m_lists;
  std::set<std::string> m_commandLists;
  std::map<const Source*, std::set<std::size_t>> m_seen;
};

bool isSource(const std::filesystem::path& path) {
  const std::string ext = path.extension().string();
  return ext == ".cpp" || ext == ".hpp" || ext == ".mm";
}

// How many files or folders are read at a time. On the check nodes app/ is on
// a network file system: one after another, each file waited for the one
// before, up to 20 s at 2 s of processor time (mitcad#7692).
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

// The sources under a folder, sorted. An entry's kind comes with the listing,
// without a look at each.
std::vector<std::filesystem::path> filesUnder(const std::filesystem::path& root) {
  namespace fs = std::filesystem;
  struct Listed {
    std::vector<fs::path> folders;
    std::vector<fs::path> files;
  };
  const auto list = [](const fs::path& folder) {
    Listed listed;
    for (const fs::directory_entry& entry : fs::directory_iterator(folder)) {
      if (entry.is_directory()) {
        // A symbolic link to a folder is not followed.
        if (!entry.is_symlink()) {
          listed.folders.push_back(entry.path());
        }
      } else if (isSource(entry.path()) && entry.is_regular_file()) {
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

std::vector<Source> read(const std::vector<std::string>& dirs) {
  namespace fs = std::filesystem;
  std::vector<Source> sources;
  for (const std::string& dir : dirs) {
    const fs::path root = fs::path(dir).lexically_normal();
    const fs::path base = root.has_parent_path() ? root.parent_path() : fs::path();
    std::vector<Source> under = sideBySide(filesUnder(root), [&base](const fs::path& file) {
      std::ifstream in(file, std::ios::binary);
      std::stringstream text;
      text << in.rdbuf();
      const std::string content = text.str();
      return Source{file.lexically_relative(base).generic_string(), Lexer(content).run()};
    });
    std::move(under.begin(), under.end(), std::back_inserter(sources));
  }
  return sources;
}

// A folder planted in the working folder with more files than are read at a
// time (mitcad#7692): each source is read once, in the paths' order, and no
// other file. Returns whether it was.
bool readsPlantedFolder() {
  namespace fs = std::filesystem;
  const fs::path root = fs::current_path() / "mitcad-check-tooltips-self-test";
  const fs::path app = root / "app";
  fs::create_directories(app / "nested" / "deeper");
  // Each holds its own path as its one string.
  const auto plant = [&root](const std::string& path) {
    std::ofstream(root / path, std::ios::binary) << '"' << path << "\"\n";
  };
  std::vector<std::string> expected;
  for (std::size_t i = 0; i < 2 * kReaders; ++i) {
    expected.push_back("app/file-" + std::to_string(10 + i) + ".cpp");
  }
  expected.push_back("app/nested/deeper/last.mm");
  expected.push_back("app/nested/first.hpp");
  for (const std::string& path : expected) {
    plant(path);
  }
  plant("app/notes.txt");
  const std::vector<Source> sources = read({app.string()});
  fs::remove_all(root);
  return std::equal(sources.begin(), sources.end(), expected.begin(), expected.end(),
                    [](const Source& source, const std::string& path) {
                      return source.path == path && source.tokens.size() == 1 && source.tokens.front().text == path;
                    });
}

// Planted sources: what the scan must find, and what it must not.
int selfTest() {
  const std::string long81(81, 'c');
  const std::string long101(101, 'i');
  const std::string half(60, 'h');
  std::string umlauts; // 99 characters in 198 bytes
  for (int k = 0; k < 99; ++k) {
    umlauts += "\xC3\xA4";
  }
  struct Planted {
    std::string path;
    std::string text;
  };
  const std::vector<Planted> planted = {
      {"app/planted/Commands.cpp",
       "// SPDX-License-Identifier: MIT\n"                                              // 1
       "CommandDef command() {\n"                                                       // 2
       "  CommandDef def;\n"                                                            // 3
       "  def.tooltip = QObject::tr(\"Short: what the command does\");\n"               // 4
       "  def.tooltip = QObject::tr(\"" + half + "\"\n"                                  // 5: 120, joined
       "                            \"" + half + "\");\n"                               // 6
       "  def.tooltip = cond ? QObject::tr(\"" + long81 + "\") : QObject::tr(\"b\");\n"   // 7: 81
       "  InputDef input = InputDef::value(\"d\", QObject::tr(\"" + long101 + "\"));\n"  // 8: a label
       "  input.withTooltip(QObject::tr(\"" + long81 + "\"));\n"                         // 9: 81 < 100
       "  input.withTooltip(QObject::tr(\"" + long101 + "\"));\n"                        // 10: 101
       "  // setToolTip(tr(\"" + long101 + "\"));\n"                                     // 11: a comment
       "  const QString text = tr(\"" + long101 + "\");\n"                              // 12: not a tooltip
       "  const QString tip = tr(\"" + long101 + "\").arg(1);\n"                         // 13: 101
       "  input.withButton(tr(\"" + long101 + "\"), tr(\"Pick\"), {});\n"               // 14: a label
       "  return def;\n"
       "}\n"
       "const auto make = [](const char* id, const QString& name, const QString& tooltip) {\n" // 17
       "  CommandDef d;\n"
       "  d.tooltip = tooltip;\n"
       "  return d;\n"
       "};\n"
       "CommandDef a = make(\"a\", tr(\"" + long101 + "\"), tr(\"Fits\"));\n"           // 22: a name
       "CommandDef b = make(\"b\", tr(\"B\"), tr(\"" + long81 + "\"));\n"               // 23: 81
       "QString panelTooltip() {\n"
       "  return tr(\"" + long101 + "\");\n"                                             // 25: 101
       "}\n"},
      {"app/planted/Native.mm",
       "// SPDX-License-Identifier: MIT\n"
       "void show() {\n"
       "  button.toolTip = @\"" + long101 + "\";\n"                                     // 3: 101
       "  button.toolTip = ns(QObject::tr(\"" + umlauts + "\\\"\"));\n"                 // 4: 100 characters
       "  label.setToolTip(QStringLiteral(\"" + std::string(50, 'u') + "\" \"" + std::string(25, 'v') +
           "\" R\"(" + std::string(26, 'w') + ")\"));\n"                                 // 5: 101
       "  m_tabs->setTabToolTip(0, tr(\"" + long101 + "\"));\n"                          // 6: 101
       "  combo->setItemData(0, tr(\"" + long101 + "\"), Qt::ToolTipRole);\n"            // 7: 101
       "  combo->setItemData(0, tr(\"" + long101 + "\"), Qt::UserRole);\n"               // 8: not a tip
       "  tip << tr(\"Fits\") << tr(\"" + long101 + "\");\n"                             // 9: 101
       "}\n"},
      // A value's ordinary space: found in a file of kKeptTogether...
      {kKeptTogether[0],
       "void inputs() {\n"
       "  a.withTooltip(tr(\"Bolt steel: 210\\u00a0000 MPa\"));\n"                      // 2: the unit
       "  a.withTooltip(tr(\"Bolt steel: 210 000\\u00a0MPa\"));\n"                      // 3: the digits
       "  a.withTooltip(tr(\"Smooth 0.05 mm, raw 0.25\\u00a0mm\"));\n"                  // 4: before a comma
       "  def.tooltip = tr(\"At 20 % \" \"more speed\");\n"                            // 5: joined
       "  a.withTooltip(tr(\"At most 255 mm²/s\"));\n"                                  // 6: not ASCII
       "  a.withTooltip(tr(\"Bolt steel: 210\\u00a0000\\u00a0MPa, 20\\u00a0% more\"));\n" // 7: kept together
       "  a.withTooltip(tr(\"Empty: 1, or 4 with friction, 0 from zero\"));\n"          // 8: no unit
       "  valueInput(tr(\"Diameter\"), QStringLiteral(\"8 mm\"));\n"                    // 9: a field's value
       "}\n"},
      // A command's tooltip as a member of a struct (mitcad#7176).
      {"app/planted/Specs.cpp",
       "void registerCommands(Registry& registry) {\n"                                 // 1
       "  struct Spec {\n"                                                             // 2
       "    const char* id;\n"
       "    QString name;\n"
       "    std::function<void(int, int)> run;\n"                                      // 5: a comma in a type
       "    void (*done)();\n"
       "    int columns = 1, rows{1};\n"                                               // 7: two members
       "    static int count() { return 0; }\n"                                        // 8: none
       "    QString tooltip;\n"                                                        // 9: the seventh
       "    bool quiet = false;\n"
       "  };\n"
       "  const auto add = [&registry](const Spec& spec, CommandDef::Kind kind = {}) {\n" // 12
       "    CommandDef def;\n"
       "    def.tooltip = spec.tooltip;\n"
       "    registry.add(def);\n"
       "  };\n"
       "  add({\"a\", tr(\"A\"), [&] { run(1, 2); }, nullptr, 1, 1, tr(\"" + long81 + "\")});\n" // 17: 81
       "  add({\"b\", tr(\"B, {b}\"), {}, nullptr, 1, 1,\n"
       "       tr(\"" + half + "\"\n"                                                  // 19: 120, joined
       "          \"" + half + "\"), true}, CommandDef::Kind::Action);\n"
       "  add(Spec{\"c\", tr(\"C\"), {}, nullptr, 1, 1, tr(\"" + long81 + "\")});\n" // 21: 81
       "  add({\"d\", tr(\"" + long101 + "\"), {}, nullptr, 1, 1, tr(\"Fits\")});\n" // 22: a name
       "  add({\"e\", tr(\"" + long101 + "\")});\n"                                  // 23: no tooltip
       "  add({\"f\", tr(\"F\"), {}, nullptr, 1, 1, tr(\"" + long81.substr(1) + "\")});\n" // 24: 80
       "}\n"},
      // The rows of arrays of structs (mitcad#7182).
      {"app/planted/Tables.cpp",
       "struct Style {\n"                                                              // 1
       "  int style;\n"
       "  const char* name;\n"
       "  const char* tooltip = nullptr;\n"
       "};\n"
       "const Style kStyles[] = {\n"                                                   // 6: commands'
       "    {1, QT_TRANSLATE_NOOP(\"View\", \"" + long101 + "\")},\n"                 // 7: a name, no tooltip
       "    {2, \"B\", QT_TRANSLATE_NOOP(\"View\", \"" + long81 + "\")},\n"           // 8: 81
       "    {3, \"C\", QT_TRANSLATE_NOOP(\"View\", \"" + long81.substr(1) + "\")},\n" // 9: 80
       "};\n"
       "struct Row { QString label; QString tip; };\n"                                 // 11
       "const std::array<Row, 2> kRows{{\n"                                            // 12: other controls'
       "    {tr(\"" + long101 + "\"), tr(\"" + long81 + "\")},\n"                     // 13: 81 < 100
       "    Row{tr(\"B\"), tr(\"" + long101 + "\")},\n"                               // 14: 101
       "}};\n"
       "struct Tool { const char* id; const char* tooltip; };\n"                       // 16
       "const QVector<Tool>& tools() {\n"
       "  static const QVector<Tool> all{{\"a\", \"Fits\"},\n"
       "                                 {\"b\", \"" + long81 + "\"}};\n"             // 19: 81
       "  return all;\n"
       "}\n"
       "void registerAll() {\n"                                                        // 22
       "  const auto add = [](const QString& name, const QString& tooltip = QString()) {\n"
       "    CommandDef def;\n"
       "    def.tooltip = tooltip;\n"
       "  };\n"
       "  for (const Style& entry : kStyles) {\n"                                      // 27
       "    add(tr(entry.name), entry.tooltip != nullptr ? tr(entry.tooltip) : QString());\n"
       "  }\n"
       "  for (const auto& tool : tools()) {\n"                                        // 30
       "    CommandDef def;\n"
       "    def.tooltip = tr(tool.tooltip);\n"
       "  }\n"
       "  const struct { QString label; QString tip; } choices[] = {\n"                // 34: without a name
       "      {tr(\"" + long101 + "\"), tr(\"Fits\")},\n"
       "      {tr(\"D\"), tr(\"" + long101 + "\")},\n"                                // 36: 101
       "  };\n"
       "  const auto made = []() -> QVector<Row> {\n"                                  // 38: a lambda's
       "    return {{tr(\"E\"), tr(\"Fits\")}, {tr(\"" + long101 + "\"), tr(\"Fits\")},\n"
       "            {tr(\"F\"), tr(\"" + long101 + "\")}};\n"                         // 40: 101
       "  };\n"
       "}\n"
       "QVector<Row> Panel::list() const {\n"                                          // 43: a function's
       "  const auto words = [] { return {{\"x\", \"" + long101 + "\"}}; };\n"         // 44: no rows
       "  if (!words().empty()) {\n"
       "    return {};\n"
       "  }\n"
       "  return {{tr(\"G\"), tr(\"" + long101 + "\")}};\n"                           // 48: 101
       "}\n"
       "void addRows(QVector<Row>& all, QStringList& names) {\n"                       // 50
       "  all.append({tr(\"H\"), tr(\"" + long101 + "\")});\n"                        // 51: 101
       "  names.append({tr(\"I\"), tr(\"" + long101 + "\")});\n"                      // 52: no rows
       "}\n"},
      // Lists of texts, a tooltip by the state, and what is added to one.
      {"app/planted/Lists.cpp",
       "void inputs() {\n"
       "  const QString tips[] = {tr(\"Fits\"),\n"
       "                          tr(\"" + long81 + "\")};\n"                           // 3: 81, a command's
       "  CommandDef def;\n"
       "  def.tooltip = tips[1];\n"
       "  const QStringList rowTips = {tr(\"" + long81 + "\"), tr(\"" + long101 + "\")};\n" // 6: 101
       "  a.withTooltipFor([](const State& s) { return s.on ? tr(\"Fits\") : tr(\"" + long101 + "\"); });\n" // 7
       "  tip += QLatin1Char('\\n') + tr(\"" + long101 + "\");\n"                     // 8: 101
       "  const QStringList names = {tr(\"" + long101 + "\")};\n"                      // 9: no tooltips
       "}\n"},
      // A range in parentheses.
      {"app/planted/Ranges.cpp",
       "void inputs() {\n"
       "  a.withTooltip(tr(\"Reached evenly \" \"(0.01 to 100)\"));\n"                // 2
       "  a.withTooltip(tr(\"From 0 to 10 (mm), (1) to (2), (3 to no end)\"));\n"     // 3: none
       "  valueInput(tr(\"Damping (0 to 1)\"));\n"                                    // 4: a label
       "}\n"},
      // A key's name in parentheses.
      {"app/planted/Keys.cpp",
       "void inputs() {\n"
       "  a.withTooltip(tr(\"To the start (Home)\"));\n"                              // 2
       "  a.setToolTip(on ? tr(\"Finds a tool (Ctrl+F)\") : tr(\"Fits\"));\n"         // 3
       "  a.setToolTip(tr(\"Close (Enter, Esc)\"));\n"                               // 4
       "  a.setToolTip(tr(\"Next (Ctrl+Shift+\" \"F12)\"));\n"                       // 5
       "  a.setToolTip(tr(\"To the start (%1)\").arg(name));\n"                      // 6: none
       "  a.setToolTip(tr(\"The force (N), a click (or Enter) opens it\"));\n"      // 7: none
       "  label(tr(\"To the start (Home)\"));\n"                                     // 8: a label
       "  a.setToolTip(tr(\"The end (Shift+click places)\"));\n"                     // 9
       "  a.setToolTip(tr(\"Create it (Enter; Shift-click: and go on)\"));\n"        // 10
       "  a.setToolTip(tr(\"The end (%1+click places)\").arg(name));\n"              // 11: none
       "}\n"},
      // An ordinary space in a value, in a file not of kKeptTogether.
      {"app/planted/Other.cpp", "void inputs() { a.withTooltip(tr(\"Smooth 0.05 mm\")); }\n"},
  };
  std::vector<Source> sources;
  for (const Planted& p : planted) {
    sources.push_back({p.path, Lexer(p.text).run()});
  }
  Checker checker;
  checker.check(sources);
  const std::set<std::string> expected = {
      "app/planted/Commands.cpp:5 120/80", "app/planted/Commands.cpp:7 81/80",
      "app/planted/Commands.cpp:10 101/100", "app/planted/Commands.cpp:13 101/100",
      "app/planted/Commands.cpp:23 81/80", "app/planted/Commands.cpp:25 101/100",
      "app/planted/Native.mm:3 101/100", "app/planted/Native.mm:5 101/100",
      "app/planted/Native.mm:6 101/100", "app/planted/Native.mm:7 101/100",
      "app/planted/Native.mm:9 101/100",   "app/planted/Specs.cpp:17 81/80",
      "app/planted/Specs.cpp:19 120/80",   "app/planted/Specs.cpp:21 81/80",
      "app/planted/Tables.cpp:8 81/80",    "app/planted/Tables.cpp:14 101/100",
      "app/planted/Tables.cpp:19 81/80",   "app/planted/Tables.cpp:36 101/100",
      "app/planted/Tables.cpp:40 101/100", "app/planted/Tables.cpp:48 101/100",
      "app/planted/Tables.cpp:51 101/100", "app/planted/Lists.cpp:3 81/80",
      "app/planted/Lists.cpp:6 101/100",   "app/planted/Lists.cpp:7 101/100",
      "app/planted/Lists.cpp:8 101/100"};
  std::set<std::string> found;
  for (const Violation& v : checker.violations) {
    found.insert(v.file + ":" + std::to_string(v.line) + " " + std::to_string(v.length) + "/" +
                 std::to_string(v.limit));
  }
  int failures = 0;
  std::set<int> splitLines;
  for (const Split& split : checker.splits) {
    if (split.file != kKeptTogether[0]) {
      std::cout << "self-test: a split value found, not planted: " << split.file << ":" << split.line << "\n";
      ++failures;
    } else {
      splitLines.insert(split.line);
    }
  }
  if (splitLines != std::set<int>{2, 3, 4, 5, 6}) {
    std::cout << "self-test: the split values planted on lines 2 to 6 were found on:";
    for (const int line : splitLines) {
      std::cout << " " << line;
    }
    std::cout << "\n";
    ++failures;
  }
  if (checker.ranges.size() != 1 || checker.ranges.front().file != "app/planted/Ranges.cpp" ||
      checker.ranges.front().line != 2) {
    std::cout << "self-test: the range planted on line 2 of Ranges.cpp was found on:";
    for (const Split& range : checker.ranges) {
      std::cout << " " << range.file << ":" << range.line;
    }
    std::cout << "\n";
    ++failures;
  }
  std::set<std::string> keyLines;
  for (const Split& key : checker.keys) {
    keyLines.insert(key.file + ":" + std::to_string(key.line));
  }
  if (keyLines != std::set<std::string>{"app/planted/Keys.cpp:2", "app/planted/Keys.cpp:3", "app/planted/Keys.cpp:4",
                                        "app/planted/Keys.cpp:5", "app/planted/Keys.cpp:9",
                                        "app/planted/Keys.cpp:10"}) {
    std::cout << "self-test: the keys planted on lines 2 to 5, 9 and 10 of Keys.cpp were found on:";
    for (const std::string& line : keyLines) {
      std::cout << " " << line;
    }
    std::cout << "\n";
    ++failures;
  }
  if (!readsPlantedFolder()) {
    std::cout << "self-test: the sources of a planted folder were not each read once, in order\n";
    ++failures;
  }
  for (const std::string& e : expected) {
    if (!found.count(e)) {
      std::cout << "self-test: not found: " << e << "\n";
      ++failures;
    }
  }
  for (const std::string& f : found) {
    if (!expected.count(f)) {
      std::cout << "self-test: found, not planted: " << f << "\n";
      ++failures;
    }
  }
  std::cout << "self-test: " << found.size() << " planted long tooltips found, " << failures << " failures\n";
  return failures == 0 ? 0 : 1;
}

} // namespace

int main(int argc, char** argv) {
  if (argc == 2 && std::string(argv[1]) == "--self-test") {
    return selfTest();
  }
  if (argc < 2) {
    std::cerr << "usage: mitcad-check-tooltips DIR... | --self-test\n";
    return 2;
  }
  std::vector<std::string> dirs(argv + 1, argv + argc);
  std::vector<Source> sources;
  try {
    sources = read(dirs);
  } catch (const std::exception& error) {
    std::cerr << "mitcad-check-tooltips: " << error.what() << "\n";
    return 2;
  }
  Checker checker;
  checker.check(sources);
  for (const Violation& v : checker.violations) {
    std::string shown = v.text.substr(0, 60);
    while (!shown.empty() && (static_cast<unsigned char>(shown.back()) & 0xC0) == 0x80) {
      shown.pop_back(); // not in the middle of a character
    }
    if (!shown.empty() && (static_cast<unsigned char>(shown.back()) & 0x80)) {
      shown.pop_back();
    }
    std::cout << v.file << ":" << v.line << ": tooltip of " << v.length << " characters, over the "
              << (v.limit == kCommandLimit ? "command" : "input") << " limit of " << v.limit << ": \"" << shown
              << "...\"\n";
  }
  for (const Split& split : checker.splits) {
    std::cout << split.file << ":" << split.line
              << ": tooltip with an ordinary space inside a value, where \\u00a0 keeps it on one line: \""
              << split.text << "\"\n";
  }
  for (const Split& range : checker.ranges) {
    std::cout << range.file << ":" << range.line
              << ": tooltip with a range in parentheses, where the sentence says it (\"from 0 inside to 1 outside\"): \""
              << range.text << "\"\n";
  }
  for (const Split& key : checker.keys) {
    std::cout << key.file << ":" << key.line
              << ": tooltip with a key's name written into it, where %1 takes the system's "
                 "(QKeySequence::NativeText): \""
              << key.text << "\"\n";
  }
  std::cout << sources.size() << " files, " << checker.violations.size() << " tooltips over their limit"
            << " (commands " << kCommandLimit << ", other controls " << kInputLimit
            << " characters: one short line, the detail in the user guide)\n";
  return checker.violations.empty() && checker.splits.empty() && checker.ranges.empty() && checker.keys.empty() ? 0 : 1;
}
