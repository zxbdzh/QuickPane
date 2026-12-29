(() => {
  // 只给当前扩展主文档装窄消息桥，不暴露 Tauri invoke，也不把 iframe 当成面板。
  if (window.top !== window) return;
  const current = new URL(location.href);
  const expected = new URL(__POPUP_URL__);
  current.hash = expected.hash = '';
  if (current.href !== expected.href) return;
  const tabs = window.chrome?.tabs;
  // Chromium 的扩展 action popup 不属于任何标签页：chrome.tabs.getCurrent() 返回 undefined。
  // WebView2 把面板放进独立 WebviewWindow，该 API 可能返回 tab 或抛错；扩展（如 Bitwarden）
  // 据此误判为标签页环境，跳过自身的 popup 宽度设置，导致面板一直撑满窗口。
  if (typeof tabs?.getCurrent === 'function') {
    tabs.getCurrent = function (callback) {
      if (typeof callback === 'function') { callback(undefined); return; }
      return Promise.resolve(undefined);
    };
  }
  if (typeof tabs?.query === 'function') {
    const query = tabs.query;
    tabs.query = function (options, ...args) {
      // WebView2 把面板当作独立窗口；仍由原生查询处理权限和其它筛选，避免误选历史网页。
      if (options?.active === true && options.currentWindow === true
          && options.windowId === undefined && options.lastFocusedWindow !== false) {
        const { currentWindow, ...filters } = options;
        options = { ...filters, lastFocusedWindow: true };
      }
      return query.call(tabs, options, ...args);
    };
  }
  let previous = '';
  let scheduled = false;
  function measure() {
    scheduled = false;
    const body = document.body;
    if (!body) return;
    const box = body.getBoundingClientRect();
    const css = getComputedStyle(body);
    // body 的滚动尺寸已排除内部滚动区裁掉的条目；Range 仍会包含那些不可见条目。
    // 不能固定加余量：100vh 页面会跟随视口长高，反复加 2px 会让窗口永远长不完。
    const width = Math.ceil(Math.max(box.right, box.left + body.scrollWidth) + window.scrollX + (parseFloat(css.marginRight) || 0));
    const height = Math.ceil(Math.max(box.bottom, box.top + body.scrollHeight) + window.scrollY + (parseFloat(css.marginBottom) || 0));
    const value = JSON.stringify({ kind: 'size', width, height });
    if (value !== previous) { previous = value; window.chrome.webview.postMessage(value); }
  }
  function schedule() {
    if (!scheduled) { scheduled = true; requestAnimationFrame(measure); }
  }
  function ready() {
    const style = document.createElement('style');
    // 仅放开外层滚动以适应小屏，不覆盖扩展自己的最小高度和内部滚动布局。
    style.textContent = 'html { overflow: auto !important; } body { overflow: visible !important; }';
    document.documentElement.append(style);
    const resize = new ResizeObserver(schedule);
    let observedBody;
    function followBody() {
      if (observedBody !== document.body) {
        if (observedBody) resize.unobserve(observedBody);
        observedBody = document.body;
        if (observedBody) resize.observe(observedBody);
      }
      schedule();
    }
    // 观察文档才能收到 body 替换；尺寸监听只保留当前节点。
    new MutationObserver(followBody).observe(document, { childList: true, subtree: true, attributes: true, characterData: true });
    window.addEventListener('resize', schedule);
    // 隐藏期间的尺寸可能未被宿主采用；首显请求必须绕过去重重发一次。
    window.addEventListener('quickpane-popup-measure', () => { previous = ''; schedule(); });
    document.addEventListener('load', schedule, true);
    followBody();
  }
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', ready, { once: true });
  else ready();
})();
