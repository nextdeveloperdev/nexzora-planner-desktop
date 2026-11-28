// Offline screen: "Retry Now" and an automatic check every 5 seconds. The
// Rust side opens the planner (and closes this window) once it is reachable.
(() => {
  'use strict';

  const INTERVAL = 5;
  const button = document.getElementById('retry');
  const label = document.getElementById('retry-label');
  const status = document.getElementById('status');
  let left = INTERVAL;
  let busy = false;

  const check = async () => {
    if (busy) return;
    busy = true;
    button.disabled = true;
    button.classList.add('busy');
    label.textContent = 'Checking…';
    status.textContent = 'Trying to reach plan.nexzora.lk…';
    let online = false;
    try {
      online = (await window.nz.invoke('retry_connect')) === true;
    } catch (_) {
      online = false;
    }
    busy = false;
    button.disabled = false;
    button.classList.remove('busy');
    label.textContent = 'Retry Now';
    left = INTERVAL;
    status.textContent = online ? 'Connected. Opening your planner…' : `Still offline. Checking again in ${left} seconds…`;
  };

  button.addEventListener('click', () => void check());

  window.setInterval(() => {
    if (busy) return;
    left -= 1;
    if (left <= 0) {
      void check();
      return;
    }
    status.textContent = `Checking again in ${left} second${left === 1 ? '' : 's'}…`;
  }, 1000);
})();
