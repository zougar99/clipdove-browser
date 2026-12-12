/* WER Shield's popup. Reads a summary and writes the three switches.
 *
 * No logic lives here: the verdict comes from `WER.summary`, which is tested.
 * This file turns that object into text and sends changes back to the
 * background page.
 */
"use strict";

/* global WER, browser */

const $ = (id) => document.getElementById(id);

function say(where, text, level) {
  const line = document.createElement("div");
  line.className = "line";
  const dot = document.createElement("span");
  dot.className = "dot" + (level === 3 ? " bad" : level === 2 ? " warn" : "");
  const words = document.createElement("span");
  words.textContent = text;
  line.appendChild(dot);
  line.appendChild(words);
  where.appendChild(line);
}

function paint(result) {
  if (!result || !result.ok) {
    $("verdict").textContent = "The background page did not answer. Reload the extension.";
    return;
  }
  const s = result.summary;

  $("site").textContent = s.site || "this page";
  $("blocked").textContent = String(s.blocked);
  $("stripped").textContent = String(s.stripped);
  $("suspended").textContent = String(result.summary.suspended || 0);

  const verdict = $("verdict");
  verdict.textContent = "";

  if (!s.secure) {
    say(verdict, "This page is not encrypted.", 2);
  }
  for (const risk of s.risks) {
    say(verdict, risk.why, 3);
  }
  if (s.risks.length === 0 && s.secure) {
    say(verdict, "Nothing this shield checks for was found on this page.", 0);
  }
  if (!s.trackersOn) {
    const line = document.createElement("div");
    line.className = "line quiet";
    line.textContent = "Tracker blocking is off.";
    verdict.appendChild(line);
  }

  $("trackers").checked = s.trackersOn;
  $("strip").checked = s.stripOn;
  $("risky").checked = result.settings ? result.settings.warnRiskyDownloads : true;
}

async function refresh() {
  try {
    const result = await browser.runtime.sendMessage({ kind: "summary" });
    paint(result);
  } catch (e) {
    $("verdict").textContent = "Could not reach the background page: " + e;
  }
}

async function save(next) {
  try {
    const result = await browser.runtime.sendMessage({ kind: "save", next });
    if (result && result.ok) {
      await refresh();
    } else {
      $("verdict").textContent = "That setting was not saved.";
    }
  } catch (e) {
    $("verdict").textContent = "Could not save: " + e;
  }
}

$("trackers").addEventListener("change", (e) => save({ trackers: e.target.checked }));
$("strip").addEventListener("change", (e) => save({ stripTracking: e.target.checked }));
$("risky").addEventListener("change", (e) => save({ warnRiskyDownloads: e.target.checked }));

$("sweep").addEventListener("click", async () => {
  const result = await browser.runtime.sendMessage({ kind: "sweep" });
  const count = result && result.ok ? result.count : 0;
  await refresh();
  const button = $("sweep");
  // A button that does nothing visible is a broken button. This one says what
  // happened, including when the answer is "nothing needed putting to sleep".
  button.textContent = count === 0 ? "Nothing was idle enough" : "Put " + count + " to sleep";
  setTimeout(() => {
    button.textContent = "Put idle tabs to sleep";
  }, 2500);
});

$("open").addEventListener("click", () => {
  browser.runtime.openOptionsPage();
  window.close();
});

refresh();
