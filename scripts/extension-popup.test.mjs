import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

const popupUrl = 'chrome-extension://abcdefghijklmnopabcdefghijklmnop/popup.html';
const script = readFileSync(new URL('../src-tauri/src/extension-popup.js', import.meta.url), 'utf8')
  .replace('__POPUP_URL__', JSON.stringify(popupUrl));

function openDocument({ href = popupUrl, child = false } = {}) {
  const messages = [];
  const frames = [];
  const window = {
    addEventListener() {},
    chrome: { webview: { postMessage(message) {
      // Wry 先读取 WebView2 消息，非字符串会让它返回错误。
      assert.equal(typeof message, 'string');
      messages.push(JSON.parse(message));
    } } },
    scrollX: 0,
    scrollY: 0,
  };
  window.top = child ? {} : window;
  const style = { setProperty() {} };
  let changed;
  let mutationTarget;
  let resized;
  const observed = new Set();
  let size = { right: 248, bottom: 188 };
  const body = {
    style, offsetWidth: 240, offsetHeight: 180,
    getBoundingClientRect: () => ({ right: 248 - window.scrollX, bottom: 188 - window.scrollY }),
  };
  const document = {
    body, readyState: 'complete',
    documentElement: { style, append() {} },
    createRange: () => ({
      selectNodeContents() {},
      getBoundingClientRect: () => ({ right: size.right - window.scrollX, bottom: size.bottom - window.scrollY }),
    }),
    createElement: () => ({}),
    addEventListener() {},
  };
  runInNewContext(script, {
    window, document, URL, location: new URL(href),
    getComputedStyle: () => ({ marginRight: '8px', marginBottom: '8px' }),
    requestAnimationFrame: (callback) => frames.push(callback),
    ResizeObserver: class {
      constructor(callback) { resized = callback; }
      observe(node) { observed.add(node); }
      unobserve(node) { observed.delete(node); }
      disconnect() { observed.clear(); }
    },
    MutationObserver: class {
      constructor(callback) { changed = callback; }
      observe(node) { mutationTarget = node; }
    },
  });
  const flush = () => frames.splice(0).forEach((callback) => callback());
  flush();
  return {
    messages,
    replaceBody(right, bottom) {
      document.body = { ...body };
      size = { right, bottom };
      if (mutationTarget === document || mutationTarget === document.documentElement) changed();
      flush();
    },
    resizeBody(right, bottom) {
      size = { right, bottom };
      if (observed.has(document.body)) resized();
      flush();
    },
    get observedBodyCount() { return observed.size; },
    update(right, bottom, scrollX = 0, scrollY = 0) {
      size = { right, bottom };
      window.scrollX = scrollX;
      window.scrollY = scrollY;
      changed();
      flush();
    },
  };
}

test('扩展面板尺寸会随内容增减，滚动不会改变测量结果', () => {
  const popup = openDocument();
  popup.update(1600, 1900);
  popup.update(1600, 1900, 500, 600);
  popup.update(248, 188);
  assert.deepEqual(popup.messages, [
    { kind: 'size', width: 256, height: 196 },
    { kind: 'size', width: 1608, height: 1908 },
    { kind: 'size', width: 256, height: 196 },
  ]);
});

test('替换 body 后持续测量，且不再观察已经脱离文档的 body', () => {
  const popup = openDocument();
  popup.replaceBody(480, 290);
  popup.resizeBody(700, 390);
  popup.replaceBody(560, 310);
  assert.deepEqual(popup.messages.slice(1), [
    { kind: 'size', width: 488, height: 298 },
    { kind: 'size', width: 708, height: 398 },
    { kind: 'size', width: 568, height: 318 },
  ]);
  assert.equal(popup.observedBodyCount, 1);
});

test('尺寸消息只来自目标顶层文档，支持同页片段', () => {
  assert.equal(openDocument({ href: `${popupUrl}#settings` }).messages.length, 1);
  assert.deepEqual(openDocument({ href: popupUrl.replace('popup.html', 'options.html') }).messages, []);
  assert.deepEqual(openDocument({ child: true }).messages, []);
});
