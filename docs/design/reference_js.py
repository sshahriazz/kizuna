"""Script for design-language.html: theme switch, slow motion, and the motion demos.
Every number comes from the motion tokens reference.py embeds as `M`."""

JS = r"""
(function () {
  const ALL = JSON.parse(document.getElementById('motion-data').textContent);
  let M, dur, ease, spring, ident, theme = 'light';
  let slow = 1;
  const wait = ms => new Promise(r => setTimeout(r, ms * slow));
  const frame = () => new Promise(r => requestAnimationFrame(() => requestAnimationFrame(r)));

  // identity and theme switch for the whole page; the identity is kept in the hash (#washi)
  function apply() {
    document.body.className = 't-' + theme + ' id-' + ident;
    M = ALL[ident];
    dur = Object.fromEntries(M.durations.map(d => [d.name, d]));
    ease = Object.fromEntries(M.easings.map(e => [e.name, e.css]));
    spring = Object.fromEntries(M.springs.map(s => [s.name, s]));
    document.querySelectorAll('.ident').forEach(el => { el.hidden = el.dataset.identity !== ident; });
    document.querySelectorAll('.idents button[data-identity]').forEach(o =>
      o.setAttribute('aria-pressed', String(o.dataset.identity === ident)));
    document.querySelectorAll('.themes button').forEach(o =>
      o.setAttribute('aria-pressed', String(o.dataset.theme === theme)));
  }
  function fromHash() {
    const want = location.hash.slice(1);
    ident = ALL[want] ? want : document.querySelector('.ident:not([hidden])').dataset.identity;
    apply();
  }
  document.querySelectorAll('.idents button[data-identity]').forEach(b => b.addEventListener('click', () => {
    history.replaceState(null, '', '#' + b.dataset.identity); fromHash();
  }));
  document.querySelectorAll('.themes button').forEach(b => b.addEventListener('click', () => {
    theme = b.dataset.theme; apply();
  }));
  document.querySelectorAll('nav a[data-section]').forEach(a => a.addEventListener('click', ev => {
    ev.preventDefault();
    const el = document.getElementById(a.dataset.section + '-' + ident);
    if (el) el.scrollIntoView({ behavior: 'auto', block: 'start' });
  }));
  window.addEventListener('hashchange', fromHash);
  fromHash();
  document.querySelectorAll('.slow').forEach(box => box.addEventListener('change', () => { slow = box.checked ? 4 : 1; }));

  function tr(el, props, ms, curve) {
    el.style.transition = ms ? props.map(p => `${p} ${ms * slow}ms ${curve}`).join(', ') : 'none';
  }

  // duration demos: enter (fade + rise), hold, exit (fade in place); reduced: opacity only, linear
  async function playDuration(card) {
    const d = dur[card.dataset.token], dist = Number(card.dataset.dist || 0);
    const [full, reduced] = card.querySelectorAll('.mo-obj');
    for (const el of [full, reduced]) { tr(el, [], 0); el.style.opacity = '0'; }
    full.style.transform = `translateY(${dist}px)`;
    await frame();
    tr(full, ['opacity', 'transform'], d.in, ease['ease-enter']);
    full.style.opacity = '1'; full.style.transform = 'none';
    const r = dur['duration-reduced'];
    tr(reduced, ['opacity'], d.in ? r.in : 0, 'linear'); reduced.style.opacity = '1';
    await wait(Math.max(d.in, 100) + 900);
    tr(full, ['opacity'], d.exit, ease['ease-exit']); full.style.opacity = '0';
    tr(reduced, ['opacity'], d.exit ? r.exit : 0, 'linear'); reduced.style.opacity = '0';
    await wait(Math.max(d.exit, 80) + 300);
    for (const el of [full, reduced]) { tr(el, [], 0); el.style.opacity = '1'; el.style.transform = 'none'; }
  }

  // easing demos: a dot crosses the track with the curve; reduced: it moves at once
  async function playEase(card) {
    const [full, reduced] = card.querySelectorAll('.mo-dot');
    const ms = dur['duration-page'].in, travel = full.parentElement.clientWidth - 36;
    const there = full.dataset.at !== '1';
    tr(full, ['transform'], ms, ease[card.dataset.token]);
    full.style.transform = there ? `translateX(${travel}px)` : 'none';
    tr(reduced, [], 0);
    reduced.style.transform = there ? `translateX(${travel}px)` : 'none';
    full.dataset.at = there ? '1' : '0';
  }

  // spring demos: a knob that retargets with its velocity; reduced: it snaps
  const sims = new Map();
  function playSpring(card) {
    const s = spring[card.dataset.token];
    const [full, reduced] = card.querySelectorAll('.mo-knob');
    const travel = full.parentElement.clientWidth - 22;
    const target = full.dataset.at === '1' ? 0 : travel;
    full.dataset.at = target ? '1' : '0';
    reduced.style.transform = `translateX(${target}px)`;
    let st = sims.get(full) || { x: 0, v: 0, running: false };
    st.target = target; sims.set(full, st);
    if (st.running) return;
    st.running = true;
    let last = performance.now();
    function step(now) {
      let dt = Math.min(0.05, (now - last) / 1000) / slow; last = now;
      const h = 1 / 960;
      for (; dt > 0; dt -= h) {
        const a = (-s.stiffness * (st.x - st.target) - s.damping * st.v) / s.mass;
        st.v += a * Math.min(h, dt); st.x += st.v * Math.min(h, dt);
      }
      full.style.transform = `translateX(${st.x}px)`;
      if (Math.abs(st.x - st.target) < M.spring_epsilon.offset_px && Math.abs(st.v) < 1) {
        st.x = st.target; st.v = 0; st.running = false;
        full.style.transform = `translateX(${st.x}px)`;
        return;
      }
      requestAnimationFrame(step);
    }
    requestAnimationFrame(step);
  }

  // the reaction you add: emoji grows from 60 % on spring-lift, the burst plays once; reduced: count only
  async function playReaction(card) {
    const s = spring['spring-lift'], b = dur['duration-burst'];
    const [full, reduced] = card.querySelectorAll('.mo-react');
    const emoji = full.querySelector('.mo-ebox span'), burst = full.querySelector('.mo-burst');
    for (const el of [full, reduced]) el.querySelector('b').textContent = '3';
    let x = M.burst.emoji_from_scale, v = 0, last = performance.now();
    const start = last;
    burst.style.opacity = '1';
    function step(now) {
      let dt = Math.min(0.05, (now - last) / 1000) / slow; last = now;
      const h = 1 / 960;
      for (; dt > 0; dt -= h) { const a = (-s.stiffness * (x - 1) - s.damping * v) / s.mass; v += a * Math.min(h, dt); x += v * Math.min(h, dt); }
      emoji.style.transform = `scale(${x})`;
      const t = Math.min(1, (now - start) / (b.in * slow));
      const e = bezier(M.easings.find(q => q.name === 'ease-enter').cubic_bezier, t);
      const mv = M.burst;
      burst.style.transform = `scale(${mv.scale[0] + (mv.scale[1] - mv.scale[0]) * e})`;
      burst.style.opacity = String(1 - e);
      if (t < 1 || Math.abs(x - 1) > M.spring_epsilon.opacity || Math.abs(v) > 0.01) requestAnimationFrame(step);
      else { emoji.style.transform = 'none'; burst.style.opacity = '0'; }
    }
    requestAnimationFrame(step);
    await wait(1400);
    for (const el of [full, reduced]) el.querySelector('b').textContent = '2';
  }

  function bezier(p, t) {
    const [x1, y1, x2, y2] = p;
    const cx = (a, b, s) => 3 * a * s * (1 - s) ** 2 + 3 * b * s * s * (1 - s) + s ** 3;
    let lo = 0, hi = 1, s = t;
    for (let i = 0; i < 30; i++) { s = (lo + hi) / 2; if (cx(x1, x2, s) < t) lo = s; else hi = s; }
    return cx(y1, y2, s);
  }

  // tints: a jumped-to message settles back (reduced: held 1 s, then removed); a sent one (reduced: none)
  async function playTint(card) {
    const d = dur['duration-settle'];
    const [full, reduced] = card.querySelectorAll('.mo-tint');
    const tint = `var(--${card.dataset.tint})`;
    for (const el of [full, reduced]) { tr(el, [], 0); el.style.background = 'var(--bg-app)'; }
    await frame();
    full.style.background = tint;
    if (card.dataset.reduced === 'hold') reduced.style.background = tint;
    await wait(400);
    tr(full, ['background-color'], d.in, ease['ease-settle']); full.style.background = 'var(--bg-app)';
    const hold = M.reduce_motion.rules.find(r => r.becomes === 'hold').hold_ms;
    await wait(hold - 400);
    reduced.style.background = 'var(--bg-app)';
  }

  const play = { duration: playDuration, ease: playEase, spring: playSpring, reaction: playReaction, tint: playTint };
  document.querySelectorAll('[data-demo]').forEach(card => {
    const btn = card.querySelector('button.btn');
    if (btn) btn.addEventListener('click', () => play[card.dataset.demo](card));
  });
  document.querySelectorAll('.play-all').forEach(all => all.addEventListener('click', () =>
    all.closest('.ident').querySelectorAll('[data-demo]').forEach(c => play[c.dataset.demo](c))));
})();
"""
