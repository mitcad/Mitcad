# SPDX-License-Identifier: MIT
# The course of Generate Mesh's status line in a session log (mitcad#6941;
# tools/ui-simulate-meshing-reported-test.sh):
#   awk -v study=NAME -f tools/meshing-lines.awk SESSION_LOG
# Prints each line the status line showed with the second it came at and how
# long it stood, then one summary line: the meshing's time, its elements, its
# steps in their order and the longest time one line stood unchanged; and each
# count of elements the line showed, against the finished mesh's (mitcad#7085).
# Exits with 1 when the meshing did not start or end, a line shows a percent, a
# step from filling the volume to smoothing the elements was never shown or
# came before the one it follows, no line showed a count, the mesh has fewer
# elements than a "more than" line said, or an "about" line was more than 15 %
# off. POSIX awk; the log's lines begin with "<date> <time> <level> ".

function clock_seconds(clock, part) {
  split(clock, part, ":")
  return part[1] * 3600 + part[2] * 60 + part[3]
}

# The seconds since the meshing began; past midnight too.
function since_start(clock, at) {
  at = clock_seconds(clock) - began
  return at < 0 ? at + 86400 : at
}

function fail(why) {
  print "FAIL: " why
  failed = 1
}

# The line on show until `at` is over.
function close_line(at) {
  if (shown == "") return
  printf "line   %7.1f s  stood %6.1f s  %s\n", shown_at, at - shown_at, shown
  if (at - shown_at > longest) {
    longest = at - shown_at
    longest_line = shown
  }
  shown = ""
}

BEGIN {
  count = split("reading the surface|dividing the surface|filling the volume|sizing the elements|" \
                "refining the elements|improving the elements|fitting the elements to the surface|" \
                "smoothing the elements", words, "|")
  first_needed = 3
}

ended { next }

!started && index($0, " Simulation mesh of " study " started") {
  started = 1
  began = clock_seconds($2)
  next
}

!started { next }

index($0, " Simulation mesh of " study ": ") && / elements, (meshed|as it was)$/ {
  ended = 1
  took = since_start($2)
  close_line(took)
  elements = $0
  sub(/ elements, .*/, "", elements)
  sub(/.*: /, "", elements)
  next
}

/ Message log entry [0-9]+: progress / {
  text = $0
  sub(/.* Message log entry [0-9]+: progress /, "", text)
  if (index(text, "Meshing " study) != 1 || text == shown) next
  at = since_start($2)
  close_line(at)
  shown = text
  shown_at = at
  if (index(text, "%")) percent = text
  # "Meshing Bracket, about 780,000 elements: Body1, ...": the digits up to
  # the count's word, however they are grouped.
  said = substr(text, length("Meshing " study) + 1)
  if (match(said, /^, (more than|about) [^:]* element/)) {
    said = substr(said, 3, RLENGTH - 2)
    number = said
    gsub(/[^0-9]/, "", number)
    kind = index(said, "more than") == 1 ? "more than" : "about"
    if (!((kind, number) in told)) {
      told[kind, number] = 1
      kinds[++counts] = kind
      numbers[counts] = number + 0
    }
  }
  for (i = 1; i <= count; i++) {
    if (index(text, ", " words[i]) && !(i in seen)) {
      seen[i] = ++order
      steps = steps (steps == "" ? "" : ", ") words[i]
    }
  }
}

END {
  if (!started) fail("the meshing of " study " did not start")
  else if (!ended) fail("the meshing of " study " did not end; the last line: " shown)
  if (percent != "") fail("a percent of one body: " percent)
  for (i = first_needed; i <= count; i++) {
    if (!(i in seen)) fail("never on the status line: " words[i])
    else if (i > first_needed && ((i - 1) in seen) && seen[i] < seen[i - 1])
      fail(words[i] " came before " words[i - 1])
  }
  if (ended) {
    printf "meshing of %s: %.1f s, %s elements; steps: %s; one line stood unchanged for at most %.1f s: %s\n", \
           study, took, elements, steps, longest, longest_line
    made = elements + 0
    if (!counts) fail("no line showed how many elements the mesh will have")
    for (i = 1; i <= counts && made > 0; i++) {
      off = 100 * (numbers[i] - made) / made
      printf "count  %s %d elements, %+.1f %% of the %d made\n", kinds[i], numbers[i], off, made
      if (kinds[i] == "more than" && made < numbers[i])
        fail("the mesh has fewer elements than the line said it has more than: " made " and " numbers[i])
      if (kinds[i] == "about" && (off > 15 || off < -15))
        fail("the line said about " numbers[i] " elements and the mesh has " made)
    }
  }
  exit failed + 0
}
