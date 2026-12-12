const testBtn = document.getElementById('testBtn');
const pingBtn = document.getElementById('pingBtn');
const portStatus = document.getElementById('portStatus');
const output = document.getElementById('output');

function loadSessionPortStatus() {
  if (!chrome.storage || !chrome.storage.session) {
    portStatus.textContent = 'حالة المنفذ: غير متاح';
    return;
  }
  chrome.storage.session.get(['hmdmStatus', 'hmdmDetail'], (data) => {
    if (chrome.runtime.lastError) {
      portStatus.textContent = `حالة المنفذ: ${chrome.runtime.lastError.message}`;
      return;
    }
    const status = data && data.hmdmStatus ? data.hmdmStatus : 'idle';
    const detail = data && data.hmdmDetail ? ` (${data.hmdmDetail})` : '';
    portStatus.textContent = `حالة المنفذ: ${status}${detail}`;
  });
}

function sendAction(action, statusLabel) {
  output.textContent = statusLabel;
  chrome.runtime.sendMessage({ action }, (reply) => {
    if (chrome.runtime.lastError) {
      output.textContent = `Extension error: ${chrome.runtime.lastError.message}`;
    } else {
      output.textContent = JSON.stringify(reply, null, 2);
    }
    loadSessionPortStatus();
  });
}

testBtn.addEventListener('click', () => {
  sendAction('send_hello', 'Connecting to com.hmdm.host...');
});

pingBtn.addEventListener('click', () => {
  sendAction('ping', 'Sending Ping to com.hmdm.host...');
});

loadSessionPortStatus();
