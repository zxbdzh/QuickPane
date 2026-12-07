import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { test } from 'node:test';
import { runInNewContext } from 'node:vm';

const popupUrl = 'chrome-extension://abcdefghijklmnopabcdefghijklmnop/popup.html';
const script = readFileSync(new URL('../src-tauri/src/extension-popup.js', import.meta.url), 'utf8')
  .replace('__POPUP_URL__', JSON.stringify(popupUrl));

function openDocument({ href = popupUrl, child = false, tabs } = {}) {
  const messages = [];
  const frames = [];
  const listeners = new Map();
  const window = {
    addEventListener(name, callback) { listeners.set(name, callback); },
    chrome: { tabs, webview: { postMessage(message) {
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
  const styles = [];
  let size = { right: 248, bottom: 188 };
  let contentRange;
  let scrollWidth = 240;
  let scrollHeight = 180;
  const body = {
    style, offsetWidth: 240, offsetHeight: 180,
    get scrollWidth() { return scrollWidth; },
    get scrollHeight() { return scrollHeight; },
    getBoundingClientRect: () => ({ left: 8 - window.scrollX, top: 8 - window.scrollY, right: size.right - window.scrollX, bottom: size.bottom - window.scrollY }),
  };
  const document = {
    body, readyState: 'complete',
    // 根节点尺寸至少等于视口：故意给大值，确保测量不会拿它当内容宽度。
    documentElement: { style, append(node) { styles.push(node.textContent); }, scrollWidth: 800, scrollHeight: 600 },
    createRange: () => ({
      selectNodeContents() {},
      getBoundingClientRect: () => ({ right: (contentRange ?? size).right - window.scrollX, bottom: (contentRange ?? size).bottom - window.scrollY }),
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
    styles,
    requestMeasure() {
      listeners.get('quickpane-popup-measure')?.();
      flush();
    },
    setClippedRange(right, bottom) {
      contentRange = { right, bottom };
      changed();
      flush();
    },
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
    // 模拟 body 内溢出内容撑大滚动尺寸。
    setScroll(width, height) {
      scrollWidth = width;
      scrollHeight = height;
      changed();
      flush();
    },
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

test('首显请求会重发相同尺寸，普通观察仍去重', () => {
  const popup = openDocument();
  popup.update(248, 188);
  assert.equal(popup.messages.length, 1);
  popup.requestMeasure();
  assert.equal(popup.messages.length, 2);
  assert.deepEqual(popup.messages[0], popup.messages[1]);
  popup.update(248, 188);
  assert.equal(popup.messages.length, 2);
});

test('body 溢出内容计入尺寸，视口再宽也不会把面板锁在视口值', () => {
  const popup = openDocument();
  popup.setScroll(400, 300);
  assert.deepEqual(popup.messages.at(-1), { kind: 'size', width: 416, height: 316 });
});

test('不覆盖扩展预留给列表的最小高度', () => {
  assert.doesNotMatch(openDocument().styles.join(''), /min-height\s*:/);
});

test('内部滚动列表的裁剪外内容不扩大弹窗，匹配视口时不会逐次长高', () => {
  const popup = openDocument();
  popup.update(480, 600);
  popup.setClippedRange(480, 1200);
  assert.deepEqual(popup.messages.at(-1), { kind: 'size', width: 488, height: 608 });
  popup.requestMeasure();
  assert.deepEqual(popup.messages.at(-1), { kind: 'size', width: 488, height: 608 });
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

test('面板查询当前活动页时使用最后聚焦网页窗口，保留原生 Promise 和全部筛选', async () => {
  const page = { id: 12, url: 'http://127.0.0.1:8765/' };
  const self = { id: 13, url: popupUrl };
  const calls = [];
  const result = Promise.resolve([page]);
  const tabs = {
    query(options) {
      assert.equal(this, tabs);
      calls.push(options);
      return options.lastFocusedWindow ? result : Promise.resolve([self]);
    },
  };
  openDocument({ tabs });
  const options = { active: true, currentWindow: true, status: 'complete', url: 'http://127.0.0.1/*' };
  const promise = tabs.query(options);
  assert.equal(promise, result);
  assert.deepEqual(await promise, [page]);
  assert.deepEqual({ ...calls[0] }, {
    active: true, lastFocusedWindow: true, status: 'complete', url: 'http://127.0.0.1/*',
  });
  assert.equal(options.currentWindow, true);
  assert.equal(options.lastFocusedWindow, undefined);
});

test('面板兼容查询透传原生回调与同步错误', () => {
  const failure = new Error('native query error');
  const tabs = {
    query(options, callback) {
      if (options.status === 'invalid') throw failure;
      callback([{ id: 12 }]);
    },
  };
  openDocument({ tabs });
  let delivered;
  const value = tabs.query({ active: true, currentWindow: true }, (items) => { delivered = items; });
  assert.equal(value, undefined);
  assert.deepEqual(delivered, [{ id: 12 }]);
  assert.throws(() => tabs.query({ active: true, currentWindow: true, status: 'invalid' }), (error) => error === failure);
});

test('其它查询与非目标文档使用原生查询', () => {
  const calls = [];
  const query = (options) => { calls.push(options); return Promise.resolve([]); };
  const tabs = { query };
  openDocument({ tabs });
  for (const options of [
    {}, { active: true }, { currentWindow: true },
    { active: false, currentWindow: true }, { active: true, currentWindow: false },
    { active: true, currentWindow: true, windowId: 27 },
    { active: true, currentWindow: true, lastFocusedWindow: false },
    null, undefined,
  ]) {
    tabs.query(options);
    assert.equal(calls.at(-1), options);
  }
  const childTabs = { query };
  openDocument({ tabs: childTabs, child: true });
  assert.equal(childTabs.query, query);
  const otherTabs = { query };
  openDocument({ tabs: otherTabs, href: popupUrl.replace('popup.html', 'options.html') });
  assert.equal(otherTabs.query, query);
});

test('原生查询拒绝和空结果不被兼容层改写，无 tabs API 仍可测量', async () => {
  const failure = new Error('permission denied');
  const rejected = Promise.reject(failure);
  const denied = { query: () => rejected };
  openDocument({ tabs: denied });
  assert.equal(denied.query({ active: true, currentWindow: true }), rejected);
  await assert.rejects(rejected, (error) => error === failure);
  const empty = { query: () => Promise.resolve([]) };
  openDocument({ tabs: empty });
  assert.deepEqual(await empty.query({ active: true, currentWindow: true }), []);
  assert.equal(openDocument().messages.length, 1);
});
