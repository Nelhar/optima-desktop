;(() => {
  'use strict';
  const pass = [], fail = [];
  const q = (selector, root = document) => root?.querySelector(selector);
  const all = (selector, root = document) => [...(root?.querySelectorAll(selector) || [])];
  const frame = q('#studio');
  const chart = 'chart', folder = 'folder', pdf = 'pdf';
  const draft = 'Исходный критерий', edited = 'Новая правка рядом';
  const firstQuery = 'Квитанция', newQuery = 'Вечер';
  const epsilon = 2;
  const ok = (value, name) => { (value ? pass : fail).push(name); return !!value; };
  const need = (value, name) => { if (!value) throw new Error(name); return value; };
  const test = async (name, fn) => {
    try { await fn(); } catch (error) { fail.push(name + ': ' + error.message); }
  };
  const paint = () => new Promise(resolve => {
    let raf;
    const done = () => { clearTimeout(timer); cancelAnimationFrame(raf); resolve(); };
    const timer = setTimeout(done, 180);
    raf = requestAnimationFrame(() => { raf = requestAnimationFrame(done); });
  });
  const size = async (w, h) => {
    frame.style.cssText = `width:${w}px;height:${h}px;right:auto;bottom:auto`;
    await paint();
  };
  const wide = () => size(1280, 780), narrow = () => size(510, 738);
  const rect = el => el?.getBoundingClientRect();
  const positive = r => !!r && r.width > epsilon && r.height > epsilon;
  const shown = el => positive(rect(el)) && (el.checkVisibility?.({visibilityProperty:true, opacityProperty:true}) ??
    getComputedStyle(el).visibility === 'visible');
  const usable = el => shown(el) && !el.closest('[inert]') && !el.matches(':disabled,[aria-disabled="true"]');
  const actions = (root, prefix) => all('button[data-a]', root).filter(el => el.dataset.a.startsWith(prefix));
  const at = (root, action) => actions(root, action).find(el => el.dataset.a === action && usable(el));
  const click = (el, name) => need(usable(el) && el, name).click();
  const popup = () => q('.pop');
  const dlg = a => click(at(popup(), a), 'команда диалога ' + a);
  const sys = a => click(at(q('.sys'), a), 'системная команда ' + a);
  const win = k => q(`.window[data-win="${k}"]`);
  const active = () => q('.window.front')?.dataset.win;
  const doc = (k, a) => click(at(win(k), a), `команда окна ${k}: ${a}`);
  const field = () => q('[data-criterion="1"]', win(chart) || null);
  const query = () => q('.exQuery', win(folder) || null);
  const escape = () => document.activeElement.dispatchEvent(new KeyboardEvent('keydown',
    {key:'Escape', code:'Escape', bubbles:true, cancelable:true}));
  const dismiss = () => { for (let i = 0; i < 3 && popup(); i++) escape(); };

  function windows() {
    const el = need(at(q('.sys'), 'windows'), 'команда «Окна»');
    // .click() alone leaves the editor focused. Include pointer/mouse down and the normal focus transfer.
    const event = {bubbles:true, cancelable:true, button:0, pointerType:'mouse', pointerId:1, isPrimary:true};
    if (el.dispatchEvent(new PointerEvent('pointerdown', {...event, buttons:1}))) {
      if (el.dispatchEvent(new MouseEvent('mousedown', {...event, buttons:1}))) el.focus({preventScroll:true});
      el.dispatchEvent(new PointerEvent('pointerup', event));
      el.dispatchEvent(new MouseEvent('mouseup', event));
    } else {
      el.dispatchEvent(new PointerEvent('pointerup', event));
    }
    if (el.isConnected) el.click();
  }
  function type(el, value, range = [value.length, value.length, 'none']) {
    need(usable(el) && !el.readOnly, 'доступное поле ввода');
    el.focus({preventScroll:true});
    need(document.activeElement === el, 'фокус поля ввода');
    el.value = value;
    el.dispatchEvent(new Event('input', {bubbles:true}));
    el.setSelectionRange(...range);
  }
  const selection = (el, a, b, d) => el?.selectionStart === a && el.selectionEnd === b &&
    (a === b || el.selectionDirection === d);
  const editing = (value, a, b, d) => usable(field()) && document.activeElement === field() &&
    field().value === value && selection(field(), a, b, d);
  const keys = () => all('.sys .running button[data-a]').map(el => el.dataset.a.replace(/^(app|raise):/, ''));
  const running = k => all('.sys .running button[data-a]').find(el =>
    el.dataset.a === 'app:' + k || el.dataset.a === 'raise:' + k);
  const minimized = k => running(k)?.classList.contains('rest') && !shown(win(k));
  const duplicatesFree = expected => {
    const entries = keys(), panels = all('.window[data-win]').map(el => el.dataset.win);
    return entries.length === expected.length && expected.every(k => entries.includes(k)) &&
      panels.every(k => expected.includes(k)) && new Set(panels).size === panels.length;
  };
  // The existing renderer replaces markup. Its DOM owner reference identifies the live window across renders.
  const instance = k => { const el = need(win(k), 'экземпляр окна ' + k); return el.owner ?? el; };
  const still = (k, original) => { const el = win(k); return !!el && (el.owner ?? el) === original; };
  const book = () => { sys('start'); dlg('app:chart'); };
  const receipt = () => { windows(); dlg('receipt:0'); };
  const explorer = () => { click(at(q('.shortcuts'), 'downloads'), 'открыть Загрузки'); type(query(), firstQuery); };
  const work = () => rect(q('.work'));
  const dims = (w, h) => Math.abs(rect(frame).width - w) < 1 && Math.abs(rect(frame).height - h) < 1;
  const within = (r, b) => positive(r) && positive(b) && r.left >= b.left - epsilon &&
    r.top >= b.top - epsilon && r.right <= b.right + epsilon && r.bottom <= b.bottom + epsilon;
  const horizontal = (left, right) => {
    const a = rect(win(left)), b = rect(win(right)), bounds = work();
    return shown(win(left)) && shown(win(right)) && within(a, bounds) && within(b, bounds) &&
      a.right <= b.left + epsilon && Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > epsilon;
  };
  const position = k => {
    const r = rect(win(k)), b = work();
    return {x:r.left - b.left, y:r.top - b.top, w:r.width, h:r.height};
  };
  const restoredPosition = (k, saved) => {
    const r = rect(win(k)), b = work();
    if (!within(r, b)) return false;
    const p = position(k), clamp = (v, max) => Math.max(0, Math.min(v, max));
    return Math.abs(p.w - saved.w) <= epsilon && Math.abs(p.h - saved.h) <= epsilon &&
      Math.abs(p.x - clamp(saved.x, b.width - r.width)) <= epsilon &&
      Math.abs(p.y - clamp(saved.y, b.height - r.height)) <= epsilon;
  };
  const inScene = el => {
    if (!shown(el)) return false;
    const a = rect(el), b = work();
    return Math.min(a.right, b.right) - Math.max(a.left, b.left) > epsilon &&
      Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > epsilon;
  };
  const bothHalves = () => horizontal(chart, folder) && inScene(field()) && inScene(query());
  const targets = () => actions(popup(), 'nearWith:').filter(usable).map(el => el.dataset.a.slice('nearWith:'.length));
  const tabs = () => actions(document, 'nearTab:').filter(usable);
  const switchHalf = k => click(at(document, 'nearTab:' + k), 'временная вкладка ' + k);
  const pick = () => { windows(); dlg('near'); };
  const choose = k => dlg('nearWith:' + k);
  const begin = k => { pick(); choose(k); };
  const end = () => { windows(); dlg('nearEnd'); };
  const ended = () => {
    windows();
    const result = !!popup() && !at(popup(), 'nearEnd');
    dismiss();
    return result && tabs().length === 0;
  };
  const comparison = () => [pdf, 'pdf1'].some(k =>
    actions(win(k), 'split').some(shown) && actions(win(k), 'month:').length > 0);
  const lone = (k, visible, hidden) => active() === k && inScene(visible) && usable(visible) &&
    !inScene(hidden) && within(rect(win(k)), work());

  async function fresh() {
    await wide();
    dismiss();
    for (let i = 0; i < 8 && keys().length; i++) {
      if (!active()) click(running(keys().at(-1)), 'поднять свёрнутое окно для очистки');
      doc(active(), 'close');
    }
    need(!keys().length && !popup(), 'исходно пустой рабочий стол');
  }

  async function run(event) {
    try {
      ok(event.isTrusted && document.hasFocus(), 'control.start.real-activation');
      need(frame, 'сцена #studio');
      await test('control.pdf', async () => {
        await fresh(); receipt();
        doc(pdf, 'compare'); dlg('compareWith:1'); await paint();
        ok(comparison() && horizontal(pdf, 'pdf1'), 'control.pdf.existing-comparison');
        doc(active(), 'split');
        ok(!comparison() && active() === pdf && duplicatesFree([pdf, 'pdf1']), 'control.pdf.existing-split');
      });
      await fresh();
      receipt(); await paint();
      const third = instance(pdf), thirdPosition = position(pdf);
      explorer(); await paint();
      const originalFolder = instance(folder), folderPosition = position(folder);
      ok(query()?.value === firstQuery && active() === folder, 'control.folder.live-query');
      doc(folder, 'min');
      book(); await paint();
      const originalBook = instance(chart), bookPosition = position(chart);
      let focusEntered = false;
      const plainSize = at(win(chart), 'max')?.getAttribute('aria-label');
      doc(chart, 'max'); await paint();
      const maxLabel = at(win(chart), 'max')?.getAttribute('aria-label');
      const maxPosition = position(chart);
      field()?.addEventListener('focusin', () => { focusEntered = true; }, {once:true});
      type(field(), draft, [2, 8, 'backward']);
      const order = keys().join('|');
      ok(dims(1280, 780) && active() === chart && minimized(folder) && duplicatesFree([pdf, folder, chart]),
        'control.fixture.active-book-and-minimized-folder');
      ok(document.hasFocus() && focusEntered && editing(draft, 2, 8, 'backward'), 'control.book.live-backward-selection');
      ok(!!plainSize && !!maxLabel && plainSize !== maxLabel && within(rect(win(chart)), work()), 'control.book.maximized');
      windows();
      ok(!!popup() && duplicatesFree([pdf, folder, chart]), 'control.windows.opens-without-duplicates');
      if (!ok(!!at(popup(), 'near'), 'near.entry.windows-command')) return;

      await test('near.roundtrip', async () => {
        dlg('near');
        const initialTargets = targets();
        ok(initialTargets.length === 2 && initialTargets.includes(folder) && initialTargets.includes(pdf),
          'near.picker.open-windows-only-including-minimized');
        ok(active() === chart && minimized(folder) && keys().join('|') === order,
          'near.picker.waits-for-choice-before-rearranging');
        escape();
        ok(!targets().length && !tabs().length && !at(popup(), 'nearEnd') && active() === chart &&
          minimized(folder) && keys().join('|') === order, 'near.escape.cancels-picker-without-layout-change');
        dismiss();
        need(field()?.value === draft, 'черновик после Esc');
        field().focus({preventScroll:true}); field().setSelectionRange(2, 8, 'backward');
        begin(folder); await paint();
        ok(!popup() && bothHalves(), 'near.wide.book-left-folder-right-without-overlap');
        ok(still(chart, originalBook) && still(folder, originalFolder) && field()?.value === draft &&
          query()?.value === firstQuery, 'near.wide.same-instances-and-initial-data');
        ok(duplicatesFree([pdf, folder, chart]) && !tabs().length && !comparison(), 'near.wide.third-window-not-duplicated');

        await narrow();
        const list = tabs().map(el => el.dataset.a).sort().join('|');
        ok(dims(510, 738) && list === 'nearTab:chart|nearTab:folder', 'near.narrow.two-temporary-tabs-only');
        ok(lone(chart, field(), query()), 'near.narrow.only-active-book');
        switchHalf(folder); await paint();
        ok(lone(folder, query(), field()) && still(folder, originalFolder), 'near.narrow.switch-to-original-folder');
        type(query(), newQuery);
        switchHalf(chart); await paint();
        ok(lone(chart, field(), query()) && still(chart, originalBook) && field()?.value === draft,
          'near.narrow.switch-back-to-original-book');
        switchHalf(folder); await paint();
        ok(query()?.value === newQuery, 'near.narrow.folder-edit-survives-tab-roundtrip');
        await wide();
        ok(bothHalves() && !tabs().length, 'near.expand.restores-both-halves-and-removes-temporary-tabs');
        end(); await paint();
        ok(!popup() && !tabs().length && minimized(folder) && duplicatesFree([pdf, folder, chart]) &&
          keys().join('|') === order, 'near.end.restores-minimized-state-and-window-order');
        ok(active() === chart && still(chart, originalBook) && restoredPosition(chart, maxPosition) &&
          at(win(chart), 'max')?.getAttribute('aria-label') === maxLabel,
          'near.end.restores-original-active-maximized-book');
        ok(document.hasFocus() && editing(draft, 2, 8, 'backward'), 'near.end.restores-book-focus-and-backward-selection');
        ok(still(pdf, third) && restoredPosition(pdf, thirdPosition), 'near.end.third-window-keeps-instance-and-position');
        ok(ended(), 'near.end.command-no-longer-available');
        doc(chart, 'max'); await paint();
        ok(restoredPosition(chart, bookPosition), 'near.end.restores-original-unmaximized-book-position');
        click(running(folder), 'восстановить Проводник после окончания'); await paint();
        ok(still(folder, originalFolder) && active() === folder && query()?.value === newQuery &&
          restoredPosition(folder, folderPosition), 'near.end.folder-reopens-in-place-with-new-query');
      });

      await test('near.empty', async () => {
        await fresh(); book();
        const original = instance(chart);
        type(field(), draft, [4, 4, 'none']);
        windows();
        need(popup(), 'список окон при единственном окне');
        const command = at(popup(), 'near');
        if (command) { command.click(); await paint(); }
        ok(!targets().length && !tabs().length && !at(popup(), 'nearEnd'), 'near.empty.no-eligible-target-or-session');
        dismiss();
        ok(active() === chart && still(chart, original) && field()?.value === draft && duplicatesFree([chart]),
          'near.empty.preserves-only-open-window');
      });

      await test('near.minimize', async () => {
        await fresh(); explorer(); const other = instance(folder);
        book(); const original = instance(chart);
        type(field(), draft);
        begin(folder); await paint();
        need(horizontal(chart, folder) && active() === chart, 'предусловие: «Рядом» с активной книгой');
        type(field(), edited);
        doc(chart, 'min'); await paint();
        ok(minimized(chart) && still(folder, other) && usable(query()) && query().value === firstQuery &&
          duplicatesFree([folder, chart]), 'near.minimize.only-requested-window-is-minimized');
        ok(ended(), 'near.minimize.ends-session');
        click(running(chart), 'восстановить свёрнутую книгу');
        ok(still(chart, original) && field()?.value === edited, 'near.minimize.same-book-keeps-new-edit');
      });

      await test('near.caret', async () => {
        await fresh(); explorer(); book();
        type(field(), draft, [4, 4, 'none']);
        begin(folder); await paint();
        need(horizontal(chart, folder), 'предусловие: окна заняли две колонки');
        end(); await paint();
        ok(editing(draft, 4, 4), 'near.end.restores-collapsed-caret-without-new-edit');
        begin(folder); await paint();
        need(bothHalves() && active() === chart, 'предусловие: снова активна книга рядом с Проводником');
        type(field(), edited);
        end(); await paint();
        ok(active() === chart && usable(field()) && field().value === edited, 'near.end.keeps-new-book-edit');
      });

      await test('near.close', async () => {
        await fresh(); explorer(); book(); const original = instance(chart);
        type(field(), draft);
        begin(folder); await narrow();
        need(lone(chart, field(), query()), 'предусловие: активна только книга');
        type(field(), edited);
        switchHalf(folder); await paint();
        need(lone(folder, query(), field()), 'предусловие: активен Проводник');
        doc(folder, 'close'); await paint();
        ok(!win(folder) && duplicatesFree([chart]) && still(chart, original) && active() === chart &&
          usable(field()) && field().value === edited, 'near.close.only-target-closes-and-survivor-keeps-edit');
        ok(ended(), 'near.close.ends-session');
      });

      await test('near.pdf-exclusion', async () => {
        await fresh(); book(); receipt();
        doc(pdf, 'compare'); dlg('compareWith:1'); await paint();
        need(comparison() && horizontal(pdf, 'pdf1'), 'предусловие: активно старое сравнение PDF');
        windows();
        const command = at(popup(), 'near');
        if (command) {
          command.click();
          at(popup(), 'nearWith:' + chart)?.click();
        }
        dismiss(); await paint();
        windows();
        const nearby = !!at(popup(), 'nearEnd');
        const old = comparison();
        dismiss();
        ok(nearby !== old, 'near.pdf-exclusion.exactly-one-layout-remains');
        ok(duplicatesFree([chart, pdf, 'pdf1']), 'near.pdf-exclusion.no-lost-or-duplicate-windows');
      });
    } catch (error) {
      fail.push('harness: ' + error.message);
    } finally {
      const pre = document.createElement('pre');
      pre.style.whiteSpace = 'pre-wrap';
      pre.textContent = JSON.stringify({pass, fail});
      document.body.replaceChildren(pre);
    }
  }

  const start = document.createElement('button');
  start.type = 'button';
  start.textContent = 'Проверить окна «Рядом»';
  start.style.cssText = 'position:fixed;inset:30% auto auto 15%;z-index:10000;background:white;color:black;padding:20px';
  start.addEventListener('click', event => { start.remove(); void run(event); }, {once:true});
  document.body.append(start);
})();
