// SPDX-License-Identifier: MIT
// A small JSON reader for the tests that look into the model's answers.
#pragma once

#include <cstddef>
#include <cstdio>
#include <exception>
#include <string>
#include <utility>
#include <vector>

namespace mitcad_test {

// A small JSON reader for the model's answers.
struct Json {
  enum class Kind { Null, Bool, Number, String, Array, Object };
  Kind kind = Kind::Null;
  double number = 0.0;
  std::string text;
  std::vector<Json> items;
  std::vector<std::pair<std::string, Json>> members;

  const Json* get(const std::string& key) const {
    for (const auto& member : members) {
      if (member.first == key) {
        return &member.second;
      }
    }
    return nullptr;
  }

  // The text of a member that is a string; empty otherwise.
  std::string text_of(const std::string& key) const {
    const Json* member = get(key);
    return member != nullptr && member->kind == Kind::String ? member->text : std::string();
  }
};

class JsonReader {
public:
  explicit JsonReader(const std::string& text) : m_text(text) {}

  // False, with the place, for a text that is no JSON value.
  bool read(Json& value) {
    const bool ok = parse(value);
    skip();
    if (!ok || m_at != m_text.size()) {
      std::fprintf(stderr, "no JSON at %zu: %.200s\n", m_at, m_text.c_str());
      return false;
    }
    return true;
  }

private:
  void skip() {
    while (m_at < m_text.size() &&
           (m_text[m_at] == ' ' || m_text[m_at] == '\n' || m_text[m_at] == '\r' || m_text[m_at] == '\t')) {
      ++m_at;
    }
  }

  bool take(char c) {
    skip();
    if (m_at < m_text.size() && m_text[m_at] == c) {
      ++m_at;
      return true;
    }
    return false;
  }

  bool word(const char* w, Json& value, Json::Kind kind) {
    const std::string text(w);
    if (m_text.compare(m_at, text.size(), text) != 0) {
      return false;
    }
    m_at += text.size();
    value.kind = kind;
    value.number = text == "true" ? 1.0 : 0.0;
    return true;
  }

  bool read_string(std::string& out) {
    if (!take('"')) {
      return false;
    }
    while (m_at < m_text.size()) {
      const char c = m_text[m_at++];
      if (c == '"') {
        return true;
      }
      if (c != '\\') {
        out += c;
        continue;
      }
      if (m_at >= m_text.size()) {
        return false;
      }
      const char e = m_text[m_at++];
      switch (e) {
      case 'n': out += '\n'; break;
      case 't': out += '\t'; break;
      case 'r': out += '\r'; break;
      case 'b': out += '\b'; break;
      case 'f': out += '\f'; break;
      case 'u':
        // Names and ids here are ASCII; another character stands as '?'.
        m_at += 4;
        out += '?';
        break;
      default: out += e; break;
      }
    }
    return false;
  }

  bool parse(Json& value) {
    skip();
    if (m_at >= m_text.size()) {
      return false;
    }
    const char c = m_text[m_at];
    if (c == '{') {
      ++m_at;
      value.kind = Json::Kind::Object;
      if (take('}')) {
        return true;
      }
      do {
        std::string key;
        Json member;
        if (!read_string(key) || !take(':') || !parse(member)) {
          return false;
        }
        value.members.emplace_back(std::move(key), std::move(member));
      } while (take(','));
      return take('}');
    }
    if (c == '[') {
      ++m_at;
      value.kind = Json::Kind::Array;
      if (take(']')) {
        return true;
      }
      do {
        Json item;
        if (!parse(item)) {
          return false;
        }
        value.items.push_back(std::move(item));
      } while (take(','));
      return take(']');
    }
    if (c == '"') {
      value.kind = Json::Kind::String;
      return read_string(value.text);
    }
    if (c == 't') {
      return word("true", value, Json::Kind::Bool);
    }
    if (c == 'f') {
      return word("false", value, Json::Kind::Bool);
    }
    if (c == 'n') {
      return word("null", value, Json::Kind::Null);
    }
    std::size_t used = 0;
    try {
      value.number = std::stod(m_text.substr(m_at), &used);
    } catch (const std::exception&) {
      return false;
    }
    m_at += used;
    value.kind = Json::Kind::Number;
    return true;
  }

  const std::string& m_text;
  std::size_t m_at = 0;
};

} // namespace mitcad_test
