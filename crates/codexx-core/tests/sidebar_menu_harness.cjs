const assert = require("node:assert/strict");
const fs = require("node:fs");
const vm = require("node:vm");

const source = fs.readFileSync(process.argv[2], "utf8");
const names = [
  "codexPlusSidebarAnchor",
  "positionCodexPlusSidebarMenu",
  "setCodexPlusTriggerLabel",
  "codexPlusComposerWorkStatus",
  "codexPlusEffectiveStatus",
  "renderCodexPlusStatusLine",
];
const functions = names.map((name) => {
  const start = source.indexOf(`  function ${name}(`);
  assert.notEqual(start, -1, `missing production function: ${name}`);
  const end = source.indexOf("\n  }\n", start);
  assert.notEqual(end, -1);
  return source.slice(start, end + 5);
});

function rectangle(left, top, width, height) {
  return { left, top, width, height, right: left + width, bottom: top + height };
}

const properties = new Map();
const label = { dataset: {}, textContent: "" };
const trigger = {
  attributes: {},
  querySelector: () => label,
  classList: { contains: (name) => name === "codex-plus-sidebar-trigger" },
  setAttribute(name, value) { this.attributes[name] = value; },
};
const line = { dataset: { status: "checking" }, offsetWidth: 24, title: "" };
function classList(initial = []) {
  const names = new Set(initial);
  return {
    add(name) { names.add(name); },
    remove(name) { names.delete(name); },
    contains(name) { return names.has(name); },
    toggle(name, force) {
      const enabled = force === undefined ? !names.has(name) : force;
      if (enabled) names.add(name);
      else names.delete(name);
      return enabled;
    },
  };
}
const body = {
  children: [],
  appendChild(node) {
    node.parentElement?.children?.splice(node.parentElement.children.indexOf(node), 1);
    this.children.push(node);
    node.parentElement = this;
  },
};
const menu = {
  hidden: false,
  dataset: {},
  classList: classList(["codex-plus-sidebar-menu"]),
  parentElement: body,
  style: {
    setProperty: (name, value) => properties.set(name, value),
    getPropertyValue: (name) => properties.get(name) || "",
  },
  getBoundingClientRect: () => rectangle(0, 0, 36, 44),
};
body.children.push(menu);
const upperControls = {
  children: [],
  getBoundingClientRect: () => rectangle(6, 50, 40, 859),
  querySelector: () => ({}),
};
const bottomControls = {
  children: [],
  getBoundingClientRect: () => rectangle(8, 915, 36, 80),
  querySelector: () => ({}),
};
const rail = {
  children: [upperControls, bottomControls],
  getBoundingClientRect: () => rectangle(0, 44, 52, 955),
};
let railVisible = true;
let toolbarWidth = 64;
const profileButton = {
  parentElement: null,
  getBoundingClientRect: () => rectangle(12, 920, 24, 24),
  getAttribute: (name) => name === "aria-label" ? "打开个人资料菜单" : null,
};
const toolbar = {
  className: "h-toolbar",
  children: [profileButton],
  get lastElementChild() { return this.children.at(-1) || null; },
  getBoundingClientRect: () => rectangle(8, 915, toolbarWidth, 36),
  appendChild(node) {
    if (node.parentElement?.children) {
      const index = node.parentElement.children.indexOf(node);
      if (index >= 0) node.parentElement.children.splice(index, 1);
    }
    this.children.push(node);
    node.parentElement = this;
  },
};
profileButton.parentElement = toolbar;
const sidebar = {
  getBoundingClientRect: () => rectangle(0, 44, 300, 956),
  querySelectorAll: () => [profileButton],
};
const sendButton = {
  hidden: false,
  disabled: true,
  getAttribute: (name) => name === "aria-label" ? "发送" : null,
  getClientRects: () => [{}],
  matches: () => false,
};
const hiddenStopButton = {
  hidden: false,
  disabled: false,
  getAttribute: (name) => name === "aria-label" ? "停止" : null,
  getClientRects: () => [],
  matches: () => false,
};
const composerButtons = [sendButton];
const footer = {
  querySelectorAll: () => composerButtons,
  querySelector: () => null,
};
const context = vm.createContext({
  HTMLElement: Object,
  getComputedStyle: () => ({ display: "flex", visibility: "visible" }),
  document: {
    body,
    querySelector: (selector) => selector === '[data-app-navigation-rail="true"]'
      ? railVisible ? rail : null
      : sidebar,
    getElementById: () => menu,
    querySelectorAll: (selector) => selector === "[data-codex-plus-status-line]" ? [line] : [],
  },
  window: { innerWidth: 1549, innerHeight: 1003, setTimeout: () => 1 },
  codexPlusMenuId: "codex-plus-menu",
  codexPlusSidebarMenuLastPosition: "",
  codexPlusDisplayName: "CodexGO",
  codexPlusVersion: "1.5.0",
  codexPlusBackendStatus: { status: "ok" },
  codexPlusWorkState: "idle",
  codexPlusComposerFooter: () => footer,
});
vm.runInContext(functions.join("\n"), context);

assert.equal(context.codexPlusSidebarAnchor().anchor, bottomControls);
context.positionCodexPlusSidebarMenu();
assert.equal(properties.get("--codex-plus-sidebar-menu-left"), "8px");
assert.equal(properties.get("--codex-plus-sidebar-menu-top"), "864px");
assert.equal(menu.hidden, false);

bottomControls.getBoundingClientRect = () => rectangle(8, 959, 36, 36);
assert.equal(context.codexPlusSidebarAnchor().anchor, bottomControls);
context.positionCodexPlusSidebarMenu();
assert.equal(properties.get("--codex-plus-sidebar-menu-top"), "908px");

bottomControls.getBoundingClientRect = () => rectangle(8, 516, 36, 80);
rail.getBoundingClientRect = () => rectangle(0, 44, 52, 556);
context.window.innerHeight = 604;
context.positionCodexPlusSidebarMenu();
assert.equal(properties.get("--codex-plus-sidebar-menu-top"), "465px");

context.setCodexPlusTriggerLabel(trigger);
assert.equal(label.textContent, "1.5.0");
assert.equal(trigger.attributes["aria-label"], "CodexGO 1.5.0");
context.codexPlusVersion = "1.5.1";
context.setCodexPlusTriggerLabel(trigger);
assert.equal(label.textContent, "1.5.1");
assert.equal(trigger.attributes["aria-label"], "CodexGO 1.5.1");

context.codexPlusWorkState = "working";
context.renderCodexPlusStatusLine();
assert.equal(line.dataset.status, "working");
context.codexPlusWorkState = "idle";
context.renderCodexPlusStatusLine();
assert.equal(line.dataset.status, "idle");
context.codexPlusBackendStatus.status = "failed";
context.renderCodexPlusStatusLine();
assert.equal(line.dataset.status, "failed");
assert.notEqual(line.dataset.completion, "true");

assert.equal(context.codexPlusComposerWorkStatus(), "idle");
composerButtons.push(hiddenStopButton);
assert.equal(context.codexPlusComposerWorkStatus(), "idle");
hiddenStopButton.getClientRects = () => [{}];
assert.equal(context.codexPlusComposerWorkStatus(), "working");

railVisible = false;
toolbarWidth = 64;
assert.equal(context.codexPlusSidebarAnchor().mode, "collapsed");
context.positionCodexPlusSidebarMenu();
assert.equal(menu.hidden, true);

toolbarWidth = 290;
assert.equal(context.codexPlusSidebarAnchor().mode, "toolbar");
context.positionCodexPlusSidebarMenu();
assert.equal(menu.hidden, false);
assert.equal(menu.parentElement, toolbar);
assert.equal(menu.classList.contains("codex-plus-sidebar-inline-menu"), true);

const downloadButton = { parentElement: toolbar };
toolbar.children.push(downloadButton);
context.positionCodexPlusSidebarMenu();
assert.equal(toolbar.lastElementChild, menu);

railVisible = true;
context.positionCodexPlusSidebarMenu();
assert.equal(menu.parentElement, body);
assert.equal(menu.classList.contains("codex-plus-sidebar-inline-menu"), false);

railVisible = false;
toolbarWidth = 64;
context.positionCodexPlusSidebarMenu();
assert.equal(menu.hidden, true);
toolbarWidth = 290;
context.positionCodexPlusSidebarMenu();
assert.equal(menu.hidden, false);

const noSidebarDocument = {
  querySelector: () => null,
};
const previousDocument = context.document;
context.document = noSidebarDocument;
assert.equal(context.codexPlusSidebarAnchor(), null);
context.document = previousDocument;

console.log("Sidebar layouts, dynamic toolbar items, and status transitions passed.");
