// SPDX-License-Identifier: CC0-1.0
// A lesson of parts, each of guide steps and checkpoints (docs/tutorials.md
// of MitCad). The page gives the lesson as `LESSON` before this script:
//
//   LESSON = {id, parts: [{id, title, place, html, figure, items}], end, resume}
//
// An item is one of:
//   {guide: <step>}             MitCad outlines the target and says what to do
//                               (docs/tutorials.md, "Guide steps"); a step
//                               without `done` only points, and the page's
//                               Done button goes on.
//   {todo: <html>, check}       work done freely, no step shown (no input held
//                               back), then Done; `check(api)` may read the
//                               design and answer a problem in words, or null.
//   {open: <path>, html, check} a starting design of the lesson opened in its
//                               window (mitcad.openDesign), then checked.
//   {read: <html>}              a text with a button that goes on.
// A guide step MitCad refuses (an older MitCad, a layout without the target,
// a command that another source than MitCad's public repository may not
// show) becomes a checkpoint with the step's text: the lesson goes on.
// Each copy of this file in a lesson's folder is the same; a lesson holds
// only its own files.
(function () {
  "use strict";
  const lesson = window.LESSON;
  const parts = lesson.parts;
  const root = document.getElementById("lesson");
  const outline = document.createElement("ol");
  outline.className = "outline";
  const stage = document.createElement("section");
  stage.className = "stage";
  const offer = document.createElement("p");
  offer.className = "offer";
  offer.hidden = true;
  root.append(offer, stage, outline);
  const shared = {};
  let partIndex = -1;
  let itemIndex = -1;
  // The guide step shown by this page, by its id, while it is shown.
  let shownStep = null;

  function say(text) {
    console.log("mitcad:tutorial:" + text);
  }
  function bridge() {
    return window.mitcad;
  }
  function progress(value) {
    if (bridge()) {
      bridge().call("set_progress", value).catch(() => {});
    }
  }
  function place(side) {
    if (!bridge()) {
      return Promise.resolve();
    }
    const moved = typeof bridge().place === "function" ? bridge().place(side)
                                                         : bridge().call("place", {side: side});
    return moved.catch(() => {});
  }
  function matchTheme() {
    if (!bridge()) {
      return Promise.resolve();
    }
    return bridge().state().then(state => {
      document.body.classList.toggle("dark", state.theme === "dark");
    }, () => {});
  }
  // A query of the design (docs/tutorials.md, "Reading the design"), asked
  // again for a few seconds while the design computes.
  async function ask(request) {
    for (let attempt = 0; ; attempt += 1) {
      try {
        return await bridge().call("query", request);
      } catch (error) {
        if (attempt >= 10 || !/comput/.test(String(error && error.message))) {
          throw error;
        }
        await new Promise(resolve => setTimeout(resolve, 500));
      }
    }
  }
  function state() {
    return bridge().state();
  }
  // The solids of the design with their volumes (mm³), or null when the
  // bridge cannot read them.
  async function solids() {
    try {
      const answer = await ask({query: "bodies"});
      return (answer.bodies || []).filter(body => body.solid !== false && body.kind !== "sheet");
    } catch (error) {
      return null;
    }
  }
  function near(a, b, tolerance) {
    return Math.abs(a - b) <= (tolerance === undefined ? Math.max(1, Math.abs(b) * 0.005) : tolerance);
  }
  const api = {ask, state, say, solids, near, data: shared};
  window.lessonApi = api;

  function endShownStep() {
    if (shownStep !== null && bridge()) {
      shownStep = null;
      return bridge().call("end_step").catch(() => {});
    }
    shownStep = null;
    return Promise.resolve();
  }

  function renderOutline() {
    outline.textContent = "";
    parts.forEach((part, index) => {
      const item = document.createElement("li");
      item.textContent = part.title;
      item.classList.toggle("done", index < partIndex);
      item.classList.toggle("now", index === partIndex);
      outline.appendChild(item);
    });
  }

  function button(text, action, primary) {
    const element = document.createElement("button");
    element.textContent = text;
    if (primary) {
      element.className = "primary";
    }
    element.onclick = action;
    return element;
  }

  function figure(spec) {
    const box = document.createElement("figure");
    const picture = document.createElement("img");
    picture.src = spec.src;
    picture.alt = spec.alt || "";
    box.appendChild(picture);
    if (spec.caption) {
      const caption = document.createElement("figcaption");
      caption.innerHTML = spec.caption;
      box.appendChild(caption);
    }
    return box;
  }

  function showPart(index) {
    partIndex = index;
    itemIndex = -1;
    renderOutline();
    if (index >= parts.length) {
      finish();
      return;
    }
    const part = parts[index];
    stage.textContent = "";
    const heading = document.createElement("h2");
    heading.textContent = (index + 1) + ". " + part.title;
    stage.appendChild(heading);
    if (part.html) {
      const text = document.createElement("div");
      text.innerHTML = part.html;
      stage.appendChild(text);
    }
    if (part.figure) {
      stage.appendChild(figure(part.figure));
    }
    const items = document.createElement("div");
    items.className = "items";
    stage.appendChild(items);
    progress({step: index + 1, steps: parts.length});
    say("part " + (index + 1) + " of " + parts.length + " " + part.id);
    matchTheme();
    place(part.place || "left").then(() => nextItem());
  }

  function itemsBox() {
    return stage.querySelector(".items");
  }

  function nextItem() {
    const part = parts[partIndex];
    itemIndex += 1;
    if (itemIndex >= (part.items || []).length) {
      endShownStep().then(() => showPart(partIndex + 1));
      return;
    }
    const item = part.items[itemIndex];
    // Said once the item's card and its buttons are in the page. The part's
    // own line comes before them: its items wait for the pane's place.
    const name = part.id + "." + (itemIndex + 1);
    const shown = () => say("item " + name + " shown");
    if (item.guide) {
      showGuide(item);
      shown();
    } else if (item.open) {
      showOpen(item);
      shown();
    } else if (item.todo) {
      endShownStep().then(() => showTodo(item.todo, item.check, item.button)).then(shown);
    } else {
      endShownStep().then(() => showRead(item)).then(shown);
    }
  }

  function card(kind) {
    const box = document.createElement("div");
    box.className = "card " + kind;
    itemsBox().appendChild(box);
    box.scrollIntoView({block: "nearest"});
    return box;
  }

  function closeCard(box) {
    box.classList.add("past");
    box.querySelectorAll("button").forEach(element => element.remove());
  }

  function showRead(item) {
    const box = card("read");
    box.innerHTML = item.read;
    const actions = document.createElement("p");
    actions.appendChild(button(item.button || "Continue", () => {
      closeCard(box);
      nextItem();
    }, true));
    box.appendChild(actions);
  }

  // Free work, then Done, with the lesson's own check when it has one.
  function showTodo(html, check, label) {
    const box = card("todo");
    const text = document.createElement("div");
    text.innerHTML = html;
    box.appendChild(text);
    const problem = document.createElement("p");
    problem.className = "problem";
    problem.hidden = true;
    box.appendChild(problem);
    const actions = document.createElement("p");
    const anyway = button("Go on anyway", () => {
      say("checkpoint " + parts[partIndex].id + "." + (itemIndex + 1) + " passed by the learner");
      closeCard(box);
      nextItem();
    });
    anyway.hidden = true;
    const done = button(label || "Done", async () => {
      done.disabled = true;
      let answer = null;
      if (check && bridge()) {
        try {
          answer = await check(api);
        } catch (error) {
          answer = null;
        }
      }
      done.disabled = false;
      if (answer) {
        problem.textContent = answer;
        problem.hidden = false;
        done.textContent = "Check again";
        anyway.hidden = false;
        say("check " + parts[partIndex].id + "." + (itemIndex + 1) + " not yet: " + answer);
        return;
      }
      say("check " + parts[partIndex].id + "." + (itemIndex + 1) + " ok");
      closeCard(box);
      nextItem();
    }, true);
    actions.append(done, " ", anyway);
    box.appendChild(actions);
  }

  function showOpen(item) {
    const box = card("open");
    box.innerHTML = item.html || "";
    const status = document.createElement("p");
    status.className = "problem";
    status.hidden = true;
    const actions = document.createElement("p");
    const open = button(item.button || "Open the starting design", async () => {
      open.disabled = true;
      try {
        const opening = typeof bridge().openDesign === "function" ? bridge().openDesign(item.open)
                                                                    : bridge().call("open_design", {path: item.open});
        await opening;
      } catch (error) {
        status.textContent = "The design did not open: " + (error && error.message ? error.message : error);
        status.hidden = false;
        open.disabled = false;
        return;
      }
      // The design is read once it is in the window.
      for (let attempt = 0; attempt < 40; attempt += 1) {
        await new Promise(resolve => setTimeout(resolve, 500));
        const answer = item.check ? await item.check(api) : null;
        if (!answer) {
          say("opened " + item.open);
          closeCard(box);
          nextItem();
          return;
        }
        if (attempt === 39) {
          status.textContent = answer;
          status.hidden = false;
          open.disabled = false;
        }
      }
    }, true);
    actions.appendChild(open);
    box.append(status, actions);
  }

  function showGuide(item) {
    const step = item.guide;
    const box = card("guide");
    const text = document.createElement("p");
    text.textContent = step.text;
    box.appendChild(text);
    if (item.html) {
      const more = document.createElement("div");
      more.innerHTML = item.html;
      box.appendChild(more);
    }
    const actions = document.createElement("p");
    box.appendChild(actions);
    const goOn = () => {
      endShownStep().then(() => {
        closeCard(box);
        nextItem();
      });
    };
    if (!step.done) {
      // A step that only points: the learner says when it is done.
      actions.appendChild(button(item.button || "Done", async () => {
        if (item.check && bridge()) {
          const answer = await item.check(api).catch(() => null);
          if (answer) {
            let problem = box.querySelector(".problem");
            if (!problem) {
              problem = document.createElement("p");
              problem.className = "problem";
              box.insertBefore(problem, actions);
            }
            problem.textContent = answer;
            say("check " + parts[partIndex].id + "." + (itemIndex + 1) + " not yet: " + answer);
            return;
          }
        }
        goOn();
      }, true));
    }
    if (!bridge()) {
      return;
    }
    shownStep = step.id;
    bridge().startStep(step).then(() => {
      say("step " + step.id + " shown");
    }, error => {
      // Refused: the same work as a checkpoint, with the reason.
      shownStep = null;
      say("step refused: " + step.id + ": " + (error && error.message ? error.message : error));
      box.remove();
      showTodo("<p>" + escapeText(step.text) + "</p>" + (item.html || "") +
               "<p class=\"note\">MitCad does not point at this here, so do it as the text says, then click " +
               "Done.</p>", item.check, item.button);
    });
  }

  function escapeText(text) {
    const span = document.createElement("span");
    span.textContent = text;
    return span.innerHTML;
  }

  function currentGuideBox() {
    const boxes = itemsBox() ? itemsBox().querySelectorAll(".card.guide:not(.past)") : [];
    return boxes.length ? boxes[boxes.length - 1] : null;
  }

  function finish() {
    endShownStep();
    stage.textContent = "";
    const end = document.createElement("div");
    end.className = "end";
    end.innerHTML = "<h2>Lesson complete</h2>" + (lesson.end || "");
    end.appendChild(button("Back to Tutorials", () => {
      say("back to the tutorials");
      bridge().call("show_tutorials").catch(() => bridge().call("leave"));
    }, true));
    const over = button("Start over", () => showPart(0));
    end.append(" ", over);
    stage.appendChild(end);
    progress({done: true});
    renderOutline();
    place("centre");
    say("finished");
  }

  function offerToContinue(left) {
    const resume = lesson.resume ? lesson.resume(api, left - 1) : Promise.resolve({index: left - 1, text: ""});
    return resume.then(where => {
      const index = Math.max(0, Math.min(where.index, parts.length - 1));
      partIndex = index;
      renderOutline();
      offer.textContent = "You stopped at part " + left + " of " + parts.length + ". " + (where.text || "") + " ";
      offer.append(button("Continue at part " + (index + 1), () => {
        offer.hidden = true;
        showPart(index);
      }, true), " ", button("Start over", () => {
        offer.hidden = true;
        showPart(0);
      }));
      offer.hidden = false;
      say("offered to continue at " + (index + 1) + ", left at " + left);
    });
  }

  if (!bridge()) {
    say("no bridge");
    renderOutline();
    showPart(0);
    return;
  }
  bridge().on("step_done", event => {
    if (event.step !== shownStep) {
      return;
    }
    shownStep = null;
    say("done " + event.step);
    const box = currentGuideBox();
    if (box) {
      closeCard(box);
    }
    nextItem();
  });
  bridge().on("step_left", event => {
    if (event.step !== shownStep || event.reason === "replaced" || event.reason === "ended") {
      return;
    }
    shownStep = null;
    const box = currentGuideBox();
    if (!box || event.reason !== "escape") {
      return;
    }
    // Escape stops the step shown: the page offers it again, or to go on
    // for a learner who did it another way.
    const actions = box.querySelector("p:last-child") || box;
    actions.textContent = "";
    actions.append(button("Show this step again", () => {
      box.remove();
      itemIndex -= 1;
      nextItem();
    }, true), " ", button("I did it, go on", () => {
      closeCard(box);
      nextItem();
    }));
    say("left " + event.step + " (escape)");
  });
  matchTheme();
  say("ready " + lesson.id);
  bridge().state().then(current => {
    const saved = current.progress;
    if (saved && saved.state === "done") {
      partIndex = parts.length;
      finish();
      say("finished before");
    } else if (saved && saved.state === "in_progress" && saved.step > 1 && saved.step <= parts.length) {
      offerToContinue(saved.step).catch(() => showPart(0));
    } else {
      showPart(0);
    }
  }, () => showPart(0));
}());
