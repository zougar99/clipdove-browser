/* WER Shield's settings page. Reads and writes the same settings object the
 * background page keeps, through the same message channel, so the two cannot
 * disagree about what a switch means.
 */
"use strict";

/* global WER, browser */

const $ = (id) => document.getElementById(id);

let current = WER.settings(null);

function toast(text) {
  const box = $("status");
  box.textContent = text;
  box.classList.add("show");
  clearTimeout(toast._t);
  toast._t = setTimeout(() => box.classList.remove("show"), 2200);
}

function fillProfiles() {
  const select = $("profile");
  select.textContent = "";
  for (const name of Object.keys(WER.PROFILES)) {
    const option = document.createElement("option");
    option.value = name;
    option.textContent = WER.PROFILES[name].label;
    select.appendChild(option);
  }
}

function fillHours() {
  for (const id of ["quietFrom", "quietTo"]) {
    const select = $(id);
    select.textContent = "";
    const off = document.createElement("option");
    off.value = "-1";
    off.textContent = "off";
    select.appendChild(off);
    for (let h = 0; h < 24; h++) {
      const option = document.createElement("option");
      option.value = String(h);
      option.textContent = String(h).padStart(2, "0") + ":00";
      select.appendChild(option);
    }
  }
}

function explainProfile() {
  const p = WER.profile(current.profile);
  const bits = [];
  if (p.suspendAfterMinutes) {
    bits.push(
      "A background tab is put to sleep after " +
        p.suspendAfterMinutes +
        (p.suspendAfterMinutes === 1 ? " minute" : " minutes") +
        "."
    );
  } else {
    bits.push("No tab is ever put to sleep automatically in this profile.");
  }
  bits.push("Something is said once " + p.warnAtTabs + " tabs are open.");
  bits.push(p.mediaAutoplay ? "Media from a site may start on its own." : "Media never starts on its own.");
  $("profileExplain").textContent = bits.join(" ");
}

function paint() {
  $("trackers").checked = current.trackers;
  $("strip").checked = current.stripTracking;
  $("risky").checked = current.warnRiskyDownloads;
  $("notify").checked = current.notifyOnSuspend;
  $("profile").value = current.profile;
  $("quietFrom").value = String(current.quietHoursFrom);
  $("quietTo").value = String(current.quietHoursTo);
  explainProfile();
}

function paintCounters(result) {
  if (!result || !result.ok) return;
  $("c-blocked").textContent = String(result.summary.blocked);
  $("c-stripped").textContent = String(result.summary.stripped);
  $("c-suspended").textContent = String(result.summary.suspended || 0);
}

function paintWarnings(result) {
  const box = $("warnings");
  const list = (result && result.summary && result.summary.warnings) || [];
  if (list.length === 0) {
    box.textContent =
      "Nothing has gone wrong this session. Warnings appear here when this extension could not do something it was asked to do.";
    return;
  }
  box.textContent = "";
  const ul = document.createElement("ul");
  ul.style.margin = "0";
  ul.style.paddingLeft = "18px";
  for (const w of list.slice(-12)) {
    const li = document.createElement("li");
    const when = new Date(w.at);
    li.textContent =
      when.toLocaleTimeString() + " - " + (w.text || "something went wrong");
    ul.appendChild(li);
  }
  box.appendChild(ul);
}

async function load() {
  const result = await browser.runtime.sendMessage({ kind: "settings" });
  if (result && result.ok) {
    current = result.settings;
    paint();
  }
  const summary = await browser.runtime.sendMessage({ kind: "summary" });
  // The summary carries counters only through the state the background keeps;
  // ask for them the same way the popup does so there is one source.
  if (summary && summary.ok) {
    paintWarnings({ ok: true, summary: { warnings: [] } });
    $("c-blocked").textContent = String(summary.summary.blocked);
    $("c-stripped").textContent = String(summary.summary.stripped);
    $("c-suspended").textContent = String(summary.summary.suspended || 0);
  } else {
    paintWarnings(summary);
  }
}

async function save(next) {
  const result = await browser.runtime.sendMessage({ kind: "save", next });
  if (result && result.ok) {
    current = result.settings;
    paint();
    toast("Saved. It takes effect at once.");
  } else {
    toast("That setting was not saved.");
  }
}

$("trackers").addEventListener("change", (e) => save({ trackers: e.target.checked }));
$("strip").addEventListener("change", (e) => save({ stripTracking: e.target.checked }));
$("risky").addEventListener("change", (e) => save({ warnRiskyDownloads: e.target.checked }));
$("notify").addEventListener("change", (e) => save({ notifyOnSuspend: e.target.checked }));
$("profile").addEventListener("change", (e) => save({ profile: e.target.value }));
$("quietFrom").addEventListener("change", (e) =>
  save({ quietHoursFrom: parseInt(e.target.value, 10) })
);
$("quietTo").addEventListener("change", (e) =>
  save({ quietHoursTo: parseInt(e.target.value, 10) })
);

$("sweep").addEventListener("click", async () => {
  const result = await browser.runtime.sendMessage({ kind: "sweep" });
  const count = result && result.ok ? result.count : 0;
  toast(
    count === 0
      ? "Nothing was idle enough to put to sleep."
      : "Put " + count + (count === 1 ? " tab" : " tabs") + " to sleep."
  );
});

$("reset").addEventListener("click", async () => {
  await browser.runtime.sendMessage({ kind: "resetState" });
  toast("The counters start again from zero.");
  await load();
});

$("trackerCount").textContent = String(WER.TRACKERS.length);

if (browser && browser.runtime && browser.runtime.getManifest) {
  const m = browser.runtime.getManifest();
  $("version").textContent = "version " + m.version;
}

fillProfiles();
fillHours();
load();
