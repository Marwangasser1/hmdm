const HOST_NAME = 'com.hmdm.host';
const MAX_RECONNECT_MS = 16000;

let port = null;
let reconnectMs = 500;
let reconnectTimer = null;
const pendingCallbacks = [];

function updateSessionStatus(status, detail) {
  chrome.storage.session
    .set({
      hmdmStatus: status,
      hmdmDetail: detail || '',
      updatedAt: Date.now(),
    })
    .catch(() => {});
}

function scheduleReconnect() {
  if (reconnectTimer !== null) return;
  const delay = reconnectMs;
  reconnectMs = Math.min(reconnectMs * 2, MAX_RECONNECT_MS);
  reconnectTimer = setTimeout(() => {
    reconnectTimer = null;
    ensurePort();
  }, delay);
}

function ensurePort() {
  if (port) return port;
  try {
    const nextPort = chrome.runtime.connectNative(HOST_NAME);
    nextPort.onMessage.addListener((msg) => {
      reconnectMs = 500;
      const detail =
        msg && msg.app && msg.version
          ? `${msg.app} v${msg.version}`
          : (msg && msg.type) || 'ok';
      updateSessionStatus('connected', detail);
      const resolve = pendingCallbacks.shift();
      if (resolve) resolve({ ok: true, response: msg });
    });

    nextPort.onDisconnect.addListener(() => {
      const errMsg = chrome.runtime.lastError
        ? chrome.runtime.lastError.message
        : 'Native host disconnected';
      port = null;
      updateSessionStatus('disconnected', errMsg);
      while (pendingCallbacks.length > 0) {
        const resolve = pendingCallbacks.shift();
        if (resolve) resolve({ ok: false, error: errMsg });
      }
      scheduleReconnect();
    });

    port = nextPort;
    updateSessionStatus('connecting', 'Port opened');
    return port;
  } catch (err) {
    updateSessionStatus('error', String(err));
    return null;
  }
}

function sendToNativeHost(payload) {
  return new Promise((resolve) => {
    const activePort = ensurePort();
    if (!activePort) {
      resolve({ ok: false, error: 'Failed to open Native Messaging port' });
      return;
    }
    pendingCallbacks.push(resolve);
    try {
      activePort.postMessage(payload);
    } catch (err) {
      const idx = pendingCallbacks.indexOf(resolve);
      if (idx !== -1) pendingCallbacks.splice(idx, 1);
      port = null;
      resolve({ ok: false, error: String(err) });
    }
  });
}

chrome.runtime.onInstalled.addListener(() => {
  ensurePort();
});

chrome.runtime.onStartup.addListener(() => {
  ensurePort();
});

chrome.runtime.onMessage.addListener((message, _sender, sendResponse) => {
  if (message?.action === 'send_hello') {
    chrome.tabs.query({ active: true, currentWindow: true }, (tabs) => {
      const activeUrl = tabs && tabs[0] && tabs[0].url ? tabs[0].url : null;
      void sendToNativeHost({
        type: 'hello',
        source: 'browser-mv3',
        tab_url: activeUrl,
      }).then(sendResponse);
    });
    return true;
  }

  if (message?.action === 'ping') {
    void sendToNativeHost({ type: 'ping' }).then(sendResponse);
    return true;
  }

  return false;
});
