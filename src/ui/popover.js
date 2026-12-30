'use strict';
const $ = (id) => document.getElementById(id);
const send = (type, payload = {}) => window.ipc.postMessage(JSON.stringify({ type, ...payload }));
const fmt = (n) => Number(n || 0).toLocaleString('en-US');
const providers = [
  ['chatgpt', 'codex', 'Codex'],
  ['gemini', 'gemini', 'Gemini'],
  ['glm', 'glm', 'GLM'],
  ['x-super', 'grok', 'Grok'],
  ['deepseek', 'deepseek', 'DeepSeek'],
  ['openrouter', 'openrouter', 'OpenRouter'],
];
let prefs = { days: 7, dark: false, pinned: true, showOverview: true };

function remainingOf(planId, source) {
  const snap = data?.snapshots?.[source];
  if (!snap) return '暂无读数';
  if (source === 'grok' && Number.isFinite(snap.remaining)) return snap.remaining.toFixed(0) + '%';
  if (source === 'deepseek' && snap.balances?.[0]?.total_balance != null)
    return snap.balances[0].currency + ' ' + snap.balances[0].total_balance;
  if (source === 'openrouter' && snap.remaining != null) return '$' + Number(snap.remaining).toFixed(2);
  const windows = snap.windows || [];
  if (windows.length) {
    const first = windows[0];
    return (first.label ? first.label + ' ' : '') + Number(first.remaining).toFixed(0) + '%';
  }
  const custom = data.snapshots['quota:' + planId];
  if (custom?.unit === 'percent') return Number(custom.amount).toFixed(0) + '%';
  return '暂无读数';
}

let data;
function render() {
  $('showOverview').checked = prefs.showOverview !== false;
  $('overview').hidden = prefs.showOverview === false;
  if (!data) return;
  const rows = providers
    .map(([plan, source, name]) => {
      const value = remainingOf(plan, source);
      return `<div class="row"><span>${name}</span><b>${value}</b></div>`;
    })
    .join('');
  $('quotas').innerHTML = rows || '<div id="empty">暂无额度读数</div>';
  const today = (data.by_day || []).find((row) => row.day === data.today);
  const week = (data.by_day || []).reduce((sum, row) => sum + (row.input_tokens + row.output_tokens), 0);
  const requests = (data.by_day || []).reduce((sum, row) => sum + (row.requests || 0), 0);
  $('today').textContent = fmt(today ? today.input_tokens + today.output_tokens : 0);
  $('week').textContent = fmt(week);
  $('requests').textContent = fmt(requests);
  const last = (data.last_sync || []).filter((s) => s.status === 'ok').at(-1)?.finished_at;
  $('status').textContent = last ? '上次同步 ' + last.slice(11, 16) : '暂无同步数据';
}

$('sync').onclick = () => send('sync');
$('full').onclick = () => send('openFull');
$('showOverview').onchange = () => {
  prefs.showOverview = $('showOverview').checked;
  render();
  send('preferences', { prefs });
};
window.receive = (msg) => {
  if (msg.prefs) prefs = { ...prefs, ...msg.prefs };
  if (msg.data) data = msg.data;
  render();
};
send('ready');
