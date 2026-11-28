// Lightweight Web Audio notification chime and localStorage mute preference.

const MUTED_KEY = 'agent-deck:muted';

export function loadMuted(): boolean {
  try {
    return localStorage.getItem(MUTED_KEY) === '1';
  } catch {
    return false;
  }
}

export function saveMuted(muted: boolean): void {
  try {
    localStorage.setItem(MUTED_KEY, muted ? '1' : '0');
  } catch {
    // Storage may be unavailable in restricted contexts.
  }
}

/** Plays a short, subtle sine chime with zero external assets or background cost. */
export function playChime(kind: 'waiting' | 'failed'): void {
  try {
    const AudioCtx = window.AudioContext;
    if (!AudioCtx) return;
    const ctx = new AudioCtx();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = 'sine';
    osc.frequency.value = kind === 'failed' ? 330 : 587.33;
    gain.gain.setValueAtTime(0.06, ctx.currentTime);
    gain.gain.exponentialRampToValueAtTime(0.0001, ctx.currentTime + 0.16);
    osc.connect(gain);
    gain.connect(ctx.destination);
    osc.start();
    osc.stop(ctx.currentTime + 0.16);
    osc.onended = () => void ctx.close().catch(() => {});
  } catch {
    // Ignore autoplay/headless AudioContext restrictions.
  }
}
