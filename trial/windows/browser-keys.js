"use strict";
var K = (() => {
  var __defProp = Object.defineProperty;
  var __getOwnPropDesc = Object.getOwnPropertyDescriptor;
  var __getOwnPropNames = Object.getOwnPropertyNames;
  var __hasOwnProp = Object.prototype.hasOwnProperty;
  var __export = (target, all) => {
    for (var name in all)
      __defProp(target, name, { get: all[name], enumerable: true });
  };
  var __copyProps = (to, from, except, desc) => {
    if (from && typeof from === "object" || typeof from === "function") {
      for (let key of __getOwnPropNames(from))
        if (!__hasOwnProp.call(to, key) && key !== except)
          __defProp(to, key, { get: () => from[key], enumerable: !(desc = __getOwnPropDesc(from, key)) || desc.enumerable });
    }
    return to;
  };
  var __toCommonJS = (mod) => __copyProps(__defProp({}, "__esModule", { value: true }), mod);

  // src/lib/browserKeys.ts
  var browserKeys_exports = {};
  __export(browserKeys_exports, {
    initBrowserKeys: () => initBrowserKeys
  });
  var KEYS = ["r", "p", "j"];
  var NOT_WRITTEN = '[type="checkbox"], [type="radio"], [type="range"]';
  function onkeydown(e) {
    const held = e.ctrlKey && !e.altKey && !e.metaKey;
    if (e.key === "F5" || held && KEYS.includes(e.key.toLowerCase())) e.preventDefault();
  }
  function hasAUse(e) {
    const at = e.target;
    if (!(at instanceof Element)) return false;
    if (at.matches("img")) return true;
    const field = at.closest("input, textarea, [contenteditable]");
    if (field && !field.matches(`${NOT_WRITTEN}, [contenteditable="false"]`)) return true;
    const selection = getSelection();
    if (!selection?.rangeCount || selection.isCollapsed) return false;
    const lines = [...selection.getRangeAt(0).getClientRects()];
    return lines.some((l) => e.clientX >= l.left && e.clientX <= l.right && e.clientY >= l.top && e.clientY <= l.bottom);
  }
  function oncontextmenu(e) {
    if (!hasAUse(e)) e.preventDefault();
  }
  function initBrowserKeys() {
    window.addEventListener("keydown", onkeydown);
    window.addEventListener("contextmenu", oncontextmenu);
    return () => {
      window.removeEventListener("keydown", onkeydown);
      window.removeEventListener("contextmenu", oncontextmenu);
    };
  }
  return __toCommonJS(browserKeys_exports);
})();
