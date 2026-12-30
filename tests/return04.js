;(() => {
  'use strict';
  const pass = [], fail = [];
  const q = (selector, root = document) => root?.querySelector(selector);
  const all = (selector, root = document) => [...(root?.querySelectorAll(selector) || [])];
  const studio = q('#studio');
  const win = k => q(`.window[data-win="${k}"]`);
  const frontKey = () => q('.window.front')?.dataset.win;
  const field = () => q('[data-criterion="1"]', win('chart'));
  const active = () => document.activeElement;
  const rect = el => el.getBoundingClientRect();
  const A = 'downloads|Квитанция.pdf', B = 'downloads|Квитанция за ноябрь.pdf';
  const draft = 'Исходный критерий', edited = 'Последняя правка в книге';
  const photo = 'Вечер на озере.jpg';
  const photos = [['downloads', 'Загрузки'], ['pictures', 'Фотографии']];
  const need = (condition, what) => { if (!condition) throw new Error(what); return condition; };
  const check = (id, condition) => (condition ? pass : fail).push(id);
  const paint = () => new Promise(resolve => {
    let raf;
    const done = () => { clearTimeout(timer); cancelAnimationFrame(raf); resolve(); };
    const timer = setTimeout(done, 180);
    raf = requestAnimationFrame(() => { raf = requestAnimationFrame(done); });
  });
  const size = width => {
    studio.style.cssText = `width:${width}px;height:738px;right:auto;bottom:auto`;
    return paint();
  };
  const boxShown = el => !!el?.getClientRects().length &&
    (el.checkVisibility?.({visibilityProperty:true, opacityProperty:true}) ??
      getComputedStyle(el).visibility === 'visible');
  function point(el) {
    if (!boxShown(el)) return null;
    const r = rect(el), d = rect(studio);
    const l = Math.max(r.left, d.left, 0), t = Math.max(r.top, d.top, 0);
    const right = Math.min(r.right, d.right, innerWidth), bottom = Math.min(r.bottom, d.bottom, innerHeight);
    if (right - l < 2 || bottom - t < 2) return null;
    const x = (l + right) / 2, y = (t + bottom) / 2;
    return el.contains(document.elementFromPoint(x, y)) ? {clientX:x, clientY:y} : null;
  }
  const available = el => !!point(el) && !el.closest('[inert]') && !el.matches(':disabled,[aria-disabled="true"]');
  const focusIs = el => document.hasFocus() && available(el) && active() === el;
  const actionButton = (root, action) => all('button[data-a]', root).find(el => el.dataset.a === action);
  const button = (selector, action) => actionButton(q(selector), action);
  const key = (name, modifiers = {}) => active().dispatchEvent(new KeyboardEvent('keydown',
    {key:name, code:name, bubbles:true, cancelable:true, ...modifiers}));

  // Scripted MouseEvents do not perform default focus transfer. Include it after a non-cancelled mousedown.
  function press(el, what) {
    need(available(el), `нет доступной цели: ${what}`);
    const p = {bubbles:true, cancelable:true, button:0, detail:1, ...point(el)};
    const pointer = {...p, pointerId:1, pointerType:'mouse', isPrimary:true};
    const down = el.dispatchEvent(new PointerEvent('pointerdown', {...pointer, buttons:1}));
    if (down && el.dispatchEvent(new MouseEvent('mousedown', {...p, buttons:1})) && el.isConnected) {
      el.focus({preventScroll:true});
    }
    el.dispatchEvent(new PointerEvent('pointerup', pointer));
    if (down) el.dispatchEvent(new MouseEvent('mouseup', p));
    if (el.isConnected) el.dispatchEvent(new MouseEvent('click', p));
  }
  const tap = (root, action) => press(button(root, action), action);
  const bar = action => tap('.sys', action);
  const dialog = action => tap('.pop', action);
  const downloads = () => tap('.shortcuts', 'downloads');
  const book = () => { bar('start'); dialog('app:chart'); };
  const pairWith = k => { bar('windows'); dialog('near'); dialog('nearWith:' + k); };
  const end = () => { bar('windows'); dialog('nearEnd'); };
  const tab = k => button('.nearTabs', 'nearTab:' + k);
  const switchTab = k => press(tab(k), 'временная вкладка ' + k);
  const isSelectedTab = k => tab(k)?.getAttribute('aria-pressed') === 'true';
  const pair = (a, b) => [a,b].every(k => win(k)?.matches('.nearWindow')) && all('.nearWindow').length === 2;
  const widePair = (a, b) => pair(a,b) && boxShown(win(a)) && boxShown(win(b)) &&
    rect(win(a)).right <= rect(win(b)).left + 1;
  const exited = () => !q('.nearWindow,.nearTabs,.pop');

  function write(el, value, start, end = start, direction = 'none') {
    need(available(el) && !el.readOnly, 'нет видимого редактируемого поля');
    el.focus({preventScroll:true});
    need(focusIs(el), 'не установлен исходный фокус поля');
    el.value = value;
    el.setSelectionRange(start, end, direction);
    el.dispatchEvent(new Event('input', {bubbles:true}));
  }
  const editAt = (value, start, end = start, direction = 'none') => {
    const el = field();
    return frontKey() === 'chart' && focusIs(el) && el.value === value &&
      el.selectionStart === start && el.selectionEnd === end && (start === end || el.selectionDirection === direction);
  };
  async function bookPair(start, end = start, direction = 'none') {
    downloads(); book();
    write(field(), draft, start, end, direction);
    need(editAt(draft, start, end, direction), 'исходная точка в ячейке');
    pairWith('folder'); await paint();
    need(widePair('chart', 'folder') && frontKey() === 'chart' && available(field()) && field().value === draft,
      'широкая пара с той же ячейкой');
  }

  // Reset only the fixture between branches. No focus or selection from an earlier branch is reused.
  async function fresh() {
    active().blur();
    clearTimeout(flashTimer);
    q('#status').textContent = '';
    model = base(); group = pos = 0; spaces = [space()]; s = spaces[0]; history5 = [];
    pop = query = focusBack = focusArea = ''; remove = -1; night = allApps = false;
    const ready = size(1280); render(); await ready;
    need(!q('.window,.pop,.context61'), 'не пустой исходный стол');
  }
  async function branch(id, scenario) {
    try { await fresh(); check(id, await scenario()); }
    catch (error) { fail.push(`${id}: ${error.message}`); }
  }

  const fileRows = () => all('.exList .exRow[data-key61]', win('folder'));
  const file = id => fileRows().find(el => el.dataset.key61 === id);
  function selectedOnly(id) {
    const rows = fileRows().filter(el => el.matches('.picked61,[aria-pressed="true"]'));
    return rows.length === 1 && rows[0] === file(id) && rows[0].matches('.picked61[aria-pressed="true"]');
  }
  const menu = () => q('.context61[role="menu"]');
  const openCommand = () => q('button[data-cmd61="show"]', menu());
  function selectAThenFocusB() {
    downloads();
    need(button('.exSide', 'ex:downloads')?.getAttribute('aria-current') === 'location', 'не Загрузки');
    press(file(A), 'клик по файлу A');
    need(selectedOnly(A) && focusIs(file(A)), 'клик не выделил A');
    key('ArrowDown', {ctrlKey:true});
    need(selectedOnly(A) && focusIs(file(B)), 'Ctrl+↓ не отделил фокус B от выделения A');
  }
  function keyboardMenu() {
    key('F10', {shiftKey:true});
    need(available(openCommand()) && focusIs(active()) && menu()?.contains(active()), 'Shift+F10 не открыл видимое меню с фокусом');
  }
  function rightClick(el) {
    need(available(el), 'цель ПКМ не видна');
    const p = {bubbles:true, cancelable:true, button:2, buttons:2, ...point(el)};
    const pointer = {...p, pointerId:1, pointerType:'mouse', isPrimary:true};
    el.dispatchEvent(new PointerEvent('pointerdown', pointer));
    el.dispatchEvent(new MouseEvent('mousedown', p));
    el.dispatchEvent(new MouseEvent('contextmenu', p));
    el.dispatchEvent(new PointerEvent('pointerup', {...pointer, buttons:0}));
    el.dispatchEvent(new MouseEvent('mouseup', {...p, buttons:0}));
  }
  function receiptShown(k, month, other) {
    const title = q('.paper h2', win(k));
    return frontKey() === k && point(title) && title.innerText === 'Квитанция за ' + month && !win(other) && !menu();
  }

  function activePhoto(source) {
    const panel = q('.front');
    const title = q('.inside h2', panel), location = q('.inside h2 + small', panel);
    return point(title) && point(location) && title.innerText === photo && location.innerText.endsWith(source);
  }
  function openPhoto(dir) {
    bar('search');
    const input = need(q('#search'), 'строка поиска');
    input.value = 'Вечер'; input.dispatchEvent(new Event('input', {bubbles:true}));
    const id = dir + '|' + photo;
    press(all('#results button[data-key61]').find(el => el.dataset.key61 === id), id);
    return frontKey();
  }
  // Require the source in real rendered text. Tooltip/ARIA, off-screen text, and a clipped suffix do not count.
  const clips = overflow => overflow !== 'visible';
  function visibleWord(tabButton, word) {
    if (!available(tabButton)) return false;
    const bounds = rect(tabButton);
    const walk = document.createTreeWalker(tabButton, NodeFilter.SHOW_TEXT);
    for (let node = walk.nextNode(); node; node = walk.nextNode()) {
      const at = node.data.indexOf(word), parent = node.parentElement;
      if (at < 0 || !boxShown(parent)) continue;
      const range = document.createRange(); range.setStart(node, at); range.setEnd(node, at + word.length);
      const parts = [...range.getClientRects()];
      if (!parts.length) continue;
      const visible = parts.every(r => {
        if (r.width < 1 || r.height < 1 || r.left < bounds.left - 1 || r.right > bounds.right + 1 ||
            r.top < bounds.top - 1 || r.bottom > bounds.bottom + 1) return false;
        for (let p = parent; p && p !== tabButton; p = p.parentElement) {
          const css = getComputedStyle(p), b = rect(p);
          const left = b.left + p.clientLeft, top = b.top + p.clientTop;
          const ellipsis = css.textOverflow === 'ellipsis' && p.scrollWidth > p.clientWidth + 1;
          const reserve = ellipsis ? parseFloat(css.fontSize) : 0;
          if (clips(css.overflowX) && (r.left < left - 1 || r.right > left + p.clientWidth - reserve + 1)) return false;
          if (clips(css.overflowY) && (r.top < top - 1 || r.bottom > top + p.clientHeight + 1)) return false;
        }
        const y = (r.top + r.bottom) / 2;
        return [r.left + 0.5, r.right - 0.5].every(x => tabButton.contains(document.elementFromPoint(x,y)));
      });
      if (visible) return true;
    }
    return false;
  }

  async function run(event) {
    try {
      check('control.start', event.isTrusted && document.hasFocus());
      await branch('control.end-unchanged', async () => {
        await bookPair(2, 8, 'backward');
        need(editAt(draft, 2, 8, 'backward'), 'вход в пару не сохранил обратное выделение');
        end(); await paint();
        return exited() && editAt(draft, 2, 8, 'backward');
      });
      await branch('near.end.latest-caret', async () => {
        await bookPair(2, 8, 'backward');
        write(field(), edited, 13);
        need(editAt(edited, 13), 'новая каретка в той же ячейке до завершения');
        end(); await paint();
        return exited() && editAt(edited, 13);
      });
      await branch('near.desktop.focus-return', async () => {
        await bookPair(5);
        need(editAt(draft, 5), 'ячейка в фокусе перед сменой стола');
        bar('spaces'); dialog('newSpace'); await paint();
        need(!q('.window,.nearTabs') && button('.sys', 'spaces')?.innerText.includes('Стол 2'), 'переход на второй пустой стол');
        bar('spaces'); dialog('space:0'); await paint();
        return button('.sys', 'spaces')?.innerText.includes('Стол 1') && widePair('chart', 'folder') && editAt(draft, 5);
      });
      await branch('near.panel.focus-return', async () => {
        await bookPair(7);
        need(editAt(draft, 7), 'ячейка в фокусе перед переносом панели');
        const grip = button('.dock', 'edge:dock');
        need(available(grip) && q('.dock').dataset.edge !== 'bottom', 'исходный край панели');
        // Activate the grip menu, not a synthetic drag (pointer capture needs a real active pointer).
        grip.click(); dialog('place:dock:bottom'); await paint();
        const dock = q('.dock'), desk = q('.desk');
        const gap = q('.sys').dataset.edge === 'bottom' ? rect(q('.sys')).height : 0;
        const moved = dock.dataset.edge === 'bottom' && Math.abs(rect(desk).bottom - rect(dock).bottom - gap) <= 1;
        check('control.panel.bottom', moved && widePair('chart', 'folder'));
        return moved && widePair('chart', 'folder') && editAt(draft, 7);
      });
      await branch('near.close.focus-return', async () => {
        await bookPair(9);
        await size(510);
        need(available(tab('chart')) && available(tab('folder')) && isSelectedTab('chart') &&
          !boxShown(win('folder')) && editAt(draft, 9), 'узкая пара с активной ячейкой');
        switchTab('folder'); await paint();
        need(frontKey() === 'folder' && isSelectedTab('folder') && boxShown(win('folder')) && !boxShown(field()),
          'вкладка Проводника активна, книга скрыта');
        press(actionButton(win('folder'), 'close'), 'закрыть окно Проводника'); await paint();
        check('control.close.only-explorer', exited() && !win('folder') && frontKey() === 'chart' &&
          available(field()) && field().value === draft);
        return exited() && !win('folder') && editAt(draft, 9);
      });
      await branch('control.explorer.click-ctrl-down', () => { selectAThenFocusB(); return true; });
      await branch('explorer.keyboard-menu.escape', async () => {
        selectAThenFocusB(); keyboardMenu();
        const keptWhileOpen = selectedOnly(A);
        key('Escape'); await paint();
        return keptWhileOpen && !menu() && selectedOnly(A) && focusIs(file(B));
      });
      await branch('explorer.keyboard-menu.open-A', async () => {
        selectAThenFocusB(); keyboardMenu();
        if (active() !== openCommand()) key('Home');
        need(focusIs(openCommand()), 'фокус на команде «Открыть»');
        key('Enter'); await paint();
        return receiptShown('pdf', 'декабрь', 'pdf1');
      });
      await branch('control.explorer.right-click-B', async () => {
        selectAThenFocusB(); rightClick(file(B));
        const addressesB = selectedOnly(B);
        press(openCommand(), 'ПКМ по B → «Открыть»'); await paint();
        return addressesB && receiptShown('pdf1', 'ноябрь', 'pdf');
      });
      await branch('near.tabs.visible-photo-sources', async () => {
        const keys = photos.map(([dir, source]) => {
          const k = openPhoto(dir);
          need(k && activePhoto(source), 'снимок из папки «' + source + '»');
          return k;
        });
        need(keys[0] !== keys[1], 'два самостоятельных окна снимков');
        pairWith(keys[0]); await size(510);
        need(Math.abs(rect(studio).width - 510) < 1 && pair(...keys) && keys.every(k => available(tab(k))) &&
          all('.nearTabs button[data-a^="nearTab:"]').length === 2, 'две видимые вкладки при 510 px');
        let switchable = true;
        for (const [i, k] of keys.entries()) {
          switchTab(k); await paint();
          const other = keys[1 - i];
          switchable = switchable && frontKey() === k && isSelectedTab(k) && !isSelectedTab(other) &&
            !boxShown(win(other)) && activePhoto(photos[i][1]);
        }
        check('control.tabs.switch-photos', switchable);
        return keys.every((k, i) => visibleWord(tab(k), photos[i][1]) && !visibleWord(tab(k), photos[1 - i][1]));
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
  start.textContent = 'Проверить возврат фокуса, каретку и вкладки';
  start.style.cssText = 'position:fixed;inset:30% auto auto 15%;z-index:10000;background:white;color:black;padding:20px';
  start.addEventListener('click', event => { start.remove(); void run(event); }, {once:true});
  document.body.append(start);
})();