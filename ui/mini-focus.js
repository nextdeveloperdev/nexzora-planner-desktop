// Mini focus bar: shows the planner's timer (`nexzora:focus-state`, sent by
// the Rust side after every syncFocusState) and sends its three actions.
(() => {
  'use strict';

  const $ = (id) => document.getElementById(id);
  const bar = $('bar');
  const PAUSE = 'M7 5h4v14H7zM13 5h4v14h-4z';
  const PLAY = 'M8 5v14l11-7z';

  const clock = (value) => {
    const total = Math.max(0, Math.round(Number(value) || 0));
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    const pad = (n) => String(n).padStart(2, '0');
    return h > 0 ? `${h}:${pad(m)}:${pad(s)}` : `${pad(m)}:${pad(s)}`;
  };

  const render = (state) => {
    const s = state && typeof state === 'object' ? state : {};
    const active = s.active === true;
    const running = active && s.running === true;
    const isBreak = s.mode === 'break';
    bar.classList.toggle('idle', !active);
    bar.classList.toggle('running', running);
    bar.classList.toggle('paused', active && !running);
    bar.classList.toggle('break', isBreak);
    $('mode').textContent = isBreak ? 'Break' : 'Focus';
    // textContent only: the title is never parsed as HTML.
    $('task').textContent = active ? (isBreak ? 'Stretch, breathe, drink water' : String(s.taskTitle || 'Focus session')) : 'No session running';
    $('clock').textContent = active ? clock(s.remainingSeconds) : '--:--';
    const total = Number(s.totalSeconds) || 0;
    const done = total > 0 ? Math.min(1, Math.max(0, 1 - (Number(s.remainingSeconds) || 0) / total)) : 0;
    $('progress').style.width = `${(active ? done : 0) * 100}%`;
    const label = running ? 'Pause' : 'Resume';
    $('toggle').title = label;
    $('toggle').setAttribute('aria-label', label);
    $('toggle-icon').setAttribute('d', running ? PAUSE : PLAY);
    $('toggle').disabled = !active;
    $('stop').disabled = !active;
  };

  const send = (action) => window.nz.invoke('mini_focus_action', { action }).catch(() => undefined);
  $('toggle').addEventListener('click', () => send('toggle'));
  $('stop').addEventListener('click', () => send('stop'));
  $('expand').addEventListener('click', () => send('open-main'));

  render(null);
  window.nz.listen('nexzora:focus-state', render);
  window.nz.invoke('get_focus_state').then(render).catch(() => undefined);
})();
