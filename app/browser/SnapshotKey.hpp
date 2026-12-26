// SPDX-License-Identifier: MIT
#pragma once

// The snapshot's key from the answers' own bytes (mitcad#6624,
// DocumentSnapshot::key): parts of a JSON text found without parsing it into
// values and writing them again. The texts are the model's (compact, each
// object's keys in one order), so equal answers are equal bytes. A text that
// is no such JSON gives an empty part, never an error.

#include <initializer_list>
#include <utility>

#include <QByteArray>
#include <QByteArrayView>

namespace mitcad::snapshotkey {

// Past the string that begins (its quote) at `at`.
inline qsizetype stringEnd(QByteArrayView json, qsizetype at) {
  for (qsizetype i = at + 1; i < json.size(); ++i) {
    if (json[i] == '\\') {
      ++i; // the character it escapes
    } else if (json[i] == '"') {
      return i + 1;
    }
  }
  return json.size();
}

// Past the white space and commas from `at` on.
inline qsizetype nextItem(QByteArrayView json, qsizetype at) {
  while (at < json.size() &&
         (json[at] == ',' || json[at] == ' ' || json[at] == '\n' || json[at] == '\t' || json[at] == '\r')) {
    ++at;
  }
  return at;
}

// Past the value that begins at `at`.
inline qsizetype valueEnd(QByteArrayView json, qsizetype at) {
  int depth = 0;
  qsizetype i = at;
  while (i < json.size()) {
    const char c = json[i];
    if (c == '"') {
      i = stringEnd(json, i);
      if (depth == 0) {
        return i;
      }
    } else if (c == '{' || c == '[') {
      ++depth;
      ++i;
    } else if (c == '}' || c == ']') {
      if (depth == 0) {
        return i; // a number's or word's end, its object's or list's
      }
      ++i;
      if (--depth == 0) {
        return i;
      }
    } else if (depth == 0 && c == ',') {
      return i;
    } else {
      ++i;
    }
  }
  return json.size();
}

// Calls `use(name, start, valueStart, end)` for each member of an object,
// the places those of its name's quote, its value and past it.
template <typename Use>
void eachMember(QByteArrayView object, Use use) {
  qsizetype at = nextItem(object, 0);
  if (at >= object.size() || object[at] != '{') {
    return;
  }
  ++at;
  while (true) {
    at = nextItem(object, at);
    if (at >= object.size() || object[at] != '"') {
      return; // its end
    }
    const qsizetype start = at;
    const qsizetype nameEnd = stringEnd(object, start);
    qsizetype value = nextItem(object, nameEnd);
    if (value >= object.size() || object[value] != ':') {
      return;
    }
    value = nextItem(object, value + 1);
    const qsizetype end = valueEnd(object, value);
    use(object.sliced(start + 1, nameEnd - start - 2), start, value, end);
    at = end;
  }
}

// Calls `use(start, end)` for each value of a list.
template <typename Use>
void eachValue(QByteArrayView list, Use use) {
  qsizetype at = nextItem(list, 0);
  if (at >= list.size() || list[at] != '[') {
    return;
  }
  ++at;
  while (true) {
    at = nextItem(list, at);
    if (at >= list.size() || list[at] == ']') {
      return;
    }
    const qsizetype end = valueEnd(list, at);
    if (end <= at) {
      return;
    }
    use(at, end);
    at = end;
  }
}

// The text of an object's member; empty without it.
inline QByteArrayView member(QByteArrayView object, QByteArrayView name) {
  QByteArrayView found;
  eachMember(object, [&](QByteArrayView known, qsizetype, qsizetype value, qsizetype end) {
    if (known == name) {
      found = object.sliced(value, end - value);
    }
  });
  return found;
}

// A list of objects as its text is, without the member `name` of each: the
// same bytes as if they had none.
inline QByteArray withoutMember(QByteArrayView list, QByteArrayView name) {
  QByteArray kept;
  kept.reserve(list.size());
  qsizetype copied = 0;
  eachValue(list, [&](qsizetype start, qsizetype end) {
    eachMember(list.sliced(start, end - start),
               [&](QByteArrayView known, qsizetype from, qsizetype, qsizetype to) {
                 if (known != name) {
                   return;
                 }
                 // With one of the commas beside it.
                 qsizetype first = start + from;
                 qsizetype last = start + to;
                 if (last < list.size() && list[last] == ',') {
                   ++last;
                 } else if (first > copied && list[first - 1] == ',') {
                   --first;
                 }
                 kept.append(list.sliced(copied, first - copied));
                 copied = last;
               });
  });
  kept.append(list.sliced(copied));
  return kept;
}

// The parts in a row, each on a line of its own (a compact text has no line
// break inside), so that no two rows of parts read alike.
class Builder {
public:
  void add(QByteArrayView part) {
    m_key.append(part);
    m_key.append('\n');
  }
  // Of each object of a list only these members: what the Browser shows of
  // it, so that nothing else in it (a block's outline, a display state's
  // light bulbs) rebuilds it.
  void addMembers(QByteArrayView list, std::initializer_list<const char*> names) {
    eachValue(list, [&](qsizetype start, qsizetype end) {
      for (const char* name : names) {
        m_key.append(member(list.sliced(start, end - start), name));
        m_key.append('\t');
      }
    });
    m_key.append('\n');
  }
  QByteArray take() { return std::move(m_key); }

private:
  QByteArray m_key;
};

} // namespace mitcad::snapshotkey
