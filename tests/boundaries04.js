;(() => {
  'use strict';
  const pass = [], fail = [];
  const q = (sel, root = document) => root?.querySelector(sel);
  const all = (sel, root = document) => [...(root?.querySelectorAll(sel) || [])];
  const studio = q('#studio'), active = () => document.activeElement;
  const windowOf = k => q(`.window[data-win="${k}"]`);
  const frontKey = () => q('.window.front')?.dataset.win;
  const action = (root, id) => q(`button[data-a="${id}"]`, root);
  const rect = el => el.getBoundingClientRect();
  const shown = el => !!el?.getClientRects().length &&
    (el.checkVisibility?.({visibilityProperty:true, opacityProperty:true}) ?? getComputedStyle(el).visibility === 'visible');
  const usable = el => shown(el) && !el.closest('[inert], :disabled, [aria-disabled="true"]');
  const need = (condition, message) => { if (!condition) throw new Error(message); return condition; };
  const check = (id, condition) => (condition ? pass : fail).push(id);
  const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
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
  function point(el) {
    if (!usable(el)) return null;
    const r = rect(el);
    const x = (Math.max(0, r.left) + Math.min(innerWidth, r.right)) / 2;
    const y = (Math.max(0, r.top) + Math.min(innerHeight, r.bottom)) / 2;
    return el.contains(document.elementFromPoint(x, y)) ? {clientX:x, clientY:y} : null;
  }
  const focused = el => active() === el && !!point(el) && document.hasFocus();
  function focus(el, label) {
    need(usable(el), `Недоступна цель: ${label}`);
    el.scrollIntoView({block:'nearest', inline:'nearest'});
    el.focus({preventScroll:true});
    need(focused(el), `Не получен фокус: ${label}`);
  }
  function press(el, label) {
    need(usable(el), `Недоступна команда: ${label}`);
    el.scrollIntoView({block:'nearest', inline:'nearest'});
    const p = {bubbles:true, cancelable:true, button:0, detail:1, ...need(point(el), `Не видна команда: ${label}`)};
    const pointer = {...p, pointerId:1, pointerType:'mouse', isPrimary:true};
    const down = el.dispatchEvent(new PointerEvent('pointerdown', {...pointer, buttons:1}));
    if (down && el.dispatchEvent(new MouseEvent('mousedown', {...p, buttons:1})) && el.isConnected) {
      el.focus({preventScroll:true});
    }
    el.dispatchEvent(new PointerEvent('pointerup', pointer));
    if (down) el.dispatchEvent(new MouseEvent('mouseup', p));
    if (el.isConnected) el.dispatchEvent(new MouseEvent('click', p));
  }
  const tap = (root, id) => press(action(root, id), id);
  const bar = id => tap(q('.sys'), id);
  const dialog = id => tap(q('.pop'), id);
  const doc = (k, id) => tap(windowOf(k), id);
  const key = (name, mods = {}) => active().dispatchEvent(new KeyboardEvent('keydown',
    {key:name, code:name, bubbles:true, cancelable:true, ...mods}));
  const input = (el, value) => { el.value = value; el.dispatchEvent(new Event('input', {bubbles:true})); };

  // Reset the fixture, not the state under test during a branch.
  async function branch(id, scenario) {
    try {
      active().blur(); clearTimeout(flashTimer); q('#status').textContent = '';
      model = base(); group = pos = 0; spaces = [space()]; s = spaces[0]; history5 = [];
      pop = query = focusBack = focusArea = ''; remove = -1; night = allApps = false; exOnline.sd = true;
      const ready = size(1280); render(); await ready;
      need(!q('.window,.pop,.context61'), 'Не пустой исходный стол');
      await scenario();
    } catch (error) { fail.push(`${id}.setup-or-control: ${error.message}`); }
  }

  const draft = 'Исходный критерий', field = () => q('[data-criterion="1"]', windowOf('chart'));
  const editing = () => frontKey() === 'chart' && focused(field()) && field().value === draft &&
    field().selectionStart === 2 && field().selectionEnd === 8 && field().selectionDirection === 'backward';
  const pair = () => all('.nearWindow').length === 2 &&
    ['chart', 'folder'].every(k => windowOf(k)?.matches('.nearWindow'));
  const exited = () => !q('.nearWindow,.nearTabs,.pop');
  async function bookPair() {
    tap(q('.shortcuts'), 'downloads'); bar('start'); dialog('app:chart');
    const cell = field(); focus(cell, 'ячейка книги'); input(cell, draft); cell.setSelectionRange(2, 8, 'backward');
    need(editing(), 'Нет исходного выделения в книге');
    bar('windows'); dialog('near'); dialog('nearWith:folder'); await paint();
    need(pair() && frontKey() === 'chart' && shown(windowOf('folder')), 'Не открылась широкая пара с книгой');
  }
  async function endPair() {
    await bookPair(); bar('windows'); dialog('nearEnd'); await paint();
    need(exited() && frontKey() === 'chart' && shown(windowOf('folder')), 'Пара не завершилась с обоими окнами');
  }
  function commonBottom() {
    const [dock, sys, work, desk] = ['.dock', '.sys', '.work', '.desk'].map(sel => q(sel));
    if (![dock, sys, work, desk].every(shown) || dock.dataset.edge !== 'bottom' || sys.dataset.edge !== 'bottom') return false;
    const [d, b, w, scene] = [dock, sys, work, desk].map(rect);
    const same = (x, y) => Math.abs(x - y) <= 1;
    return same(b.bottom, scene.bottom) && same(d.bottom, b.top) && same(w.bottom, d.top) &&
      [d, b, w].every(r => same(r.left, scene.left) && same(r.right, scene.right));
  }
  const nearTab = k => action(q('.nearTabs'), 'nearTab:' + k);
  const narrowPair = () => pair() && point(nearTab('chart')) && point(nearTab('folder')) &&
    nearTab('chart').getAttribute('aria-pressed') === 'true' && !shown(windowOf('folder'));

  const sd = 'dcim|IMG_1216.jpg', phone = 'camera|IMG_2512.jpg';
  const explorer = sel => q(sel, windowOf('folder'));
  const rows = () => all('.exList .exRow[data-key61]', windowOf('folder'));
  const row = id => rows().find(el => el.dataset.key61 === id);
  const picked = () => rows().filter(el => el.matches('.picked61,[aria-pressed="true"]'));
  const only = id => picked().length === 1 && row(id)?.matches('.picked61[aria-pressed="true"]');
  const searchKept = () => explorer('.exQuery')?.value === 'IMG_' &&
    action(explorer('.exSide'), 'ex:pc')?.getAttribute('aria-current') === 'location';
  function toggleSD(command) {
    tap(explorer('.exHead'), 'ex:devices');
    const toggle = () => action(explorer('.exDevices'), 'ex:toggle:sd');
    need(q('b', toggle())?.innerText === command, `Устройства: SD должна предлагать «${command}»`);
    press(toggle(), command + ' SD');
    need(q('b', toggle())?.innerText === (command === 'Отключить' ? 'Подключить' : 'Отключить'),
      'Состояние SD не изменилось');
    tap(explorer('.exDevices'), 'ex:devices');
  }
  async function unplug() {
    tap(q('.shortcuts'), 'ex:pc'); doc('folder', 'max');
    const search = explorer('.exQuery'); focus(search, 'поиск в «Этот компьютер»'); input(search, 'IMG_');
    need(searchKept() && rows().length === 2 && row(sd) && row(phone), 'Не найдены оба снимка');
    press(row(sd), 'снимок SD'); need(only(sd) && focused(row(sd)), 'Не выделен снимок SD');
    toggleSD('Отключить'); await paint();
    need(frontKey() === 'folder' && !explorer('.exDevices') && searchKept() && rows().length === 1 && point(row(phone)),
      'Нет возврата к тем же результатам с одним снимком телефона');
  }
  const unavailable = () => [explorer('.fileStatus61'), q('#status')].some(el => {
    if (!shown(el) || !el.innerText.includes('Источник недоступен')) return false;
    const r = rect(el);
    return r.left >= 0 && r.top >= 0 && r.right <= innerWidth && r.bottom <= innerHeight;
  });
  const noFileMenu = () => !all('.context61 [data-cmd61]').some(el =>
    ['show', 'locate', 'info', 'tab'].includes(el.dataset.cmd61) && usable(el));

  async function run(event) {
    try {
      check('control.start', event.isTrusted && document.hasFocus());
      await branch('near.ended.close', async () => {
        await endPair(); bar('start'); dialog('app:mail');
        need(frontKey() === 'mail' && shown(windowOf('mail')), 'Почта не открылась после завершения пары');
        tap(q('.sys .running'), 'app:chart');
        need(frontKey() === 'chart', 'Книга не активировалась поверх Почты');
        doc('chart', 'close'); await paint();
        check('near.ended.close.returns-to-mail', exited() && !windowOf('chart') && !!windowOf('folder') &&
          frontKey() === 'mail' && shown(windowOf('mail')) && windowOf('mail').contains(active()));
      });
      await branch('near.ended.grip', async () => {
        await endPair();
        const grip = () => action(q('.dock'), 'edge:dock');
        need(q('.dock').dataset.edge === 'left' && editing(), 'Нет исходной панели слева и выделения в книге');
        // Activate the grip as a button: synthetic pointers cannot acquire native drag capture.
        focus(grip(), 'ручка'); grip().click(); dialog('place:dock:bottom'); await paint();
        check('control.near.ended.grip.moved', exited() && commonBottom() && frontKey() === 'chart');
        check('near.ended.grip.returns-to-grip', focused(grip()));
      });
      for (const width of [510, 320]) await branch(`near.settings.${width}`, async () => {
        await bookPair(); await size(width);
        need(Math.abs(rect(studio).width - width) <= 1 && narrowPair() && editing(), 'Нет узкой пары с выделением в ячейке');
        bar('settings');
        const select = q('.pop.settings select[data-s="dock"]');
        focus(select, 'Панели и острова: панель приложений');
        need(select.value === 'left', 'Панель не на исходной левой грани');
        select.value = 'bottom'; select.dispatchEvent(new Event('change', {bubbles:true}));
        need(q('.pop.settings select[data-s="dock"]')?.value === 'bottom', 'Селект не применил нижнюю грань');
        dialog('hide'); await paint();
        check(`control.near.settings.${width}.moved`, !q('.pop') && commonBottom() && narrowPair());
        check(`near.settings.${width}.returns-to-selection`, editing());
      });
      await branch('pdf.detach', async () => {
        bar('windows'); dialog('receipt:0'); doc('pdf', 'max');
        const pdf = sel => q(sel, windowOf('pdf'));
        const marks = () => ['save', 'bookmark:3'].every(id => action(windowOf('pdf'), id)?.getAttribute('aria-pressed') === 'true');
        doc('pdf', 'save'); doc('pdf', 'bookmark:3'); need(marks(), 'Не выставлены избранное и закладка PDF');
        const helper = () => pdf('.helper .inside'), citation = () => action(helper(), 'cite:1');
        doc('pdf', 'tool'); tap(helper(), 'consent'); tap(helper(), 'allow');
        const deadline = performance.now() + 4500;
        while (!citation() && performance.now() < deadline) await sleep(25);
        need(citation() && pdf('[data-review-result]')?.innerText === 'Сумма сходится', 'Нет ссылки в результате сверки');
        press(citation(), 'ссылка на вторую строку');
        need(point(pdf('.charges.cite[data-row="1"]')) && focused(pdf('.page')), 'Ссылка не подсветила вторую строку PDF');
        need(action(helper(), 'dismiss')?.innerText.trim() === 'Убрать инструмент', 'Нет команды удаления');
        tap(helper(), 'dismiss'); await paint();
        check('pdf.detach.clears-only-result-highlight', frontKey() === 'pdf' && !pdf('.helper,.cite'));
        check('pdf.detach.preserves-favorite-and-bookmark', marks());
      });
      await branch('explorer.suspended', async () => {
        await unplug();
        check('explorer.suspended.focus-not-selection', focused(row(phone)) && !picked().length);
        check('explorer.suspended.visible-status', unavailable());
        need(!picked().length, 'Неявное выделение уже возникло до проверки клавиш');
        // If automatic return failed, test the key guards independently on a focused but unselected row.
        if (!focused(row(phone))) focus(row(phone), 'снимок телефона без выбора');
        key('F10', {shiftKey:true}); await paint();
        check('explorer.suspended.shift-f10-no-file-actions', noFileMenu() && frontKey() === 'folder' && !picked().length);
        if (q('.context61')) key('Escape');
        need(frontKey() === 'folder' && !q('.context61') && !picked().length, 'Не восстановлена точка перед Enter');
        if (!focused(row(phone))) focus(row(phone), 'снимок телефона без выбора');
        key('Enter', {altKey:true}); await paint();
        check('explorer.suspended.alt-enter-no-properties', !q('.context61') && frontKey() === 'folder' && !picked().length);
        if (q('.context61')) key('Escape');
        key('Enter'); await paint();
        check('explorer.suspended.enter-does-not-open', frontKey() === 'folder' && all('.window').length === 1 && !picked().length);
      });
      await branch('explorer.reselect', async () => {
        await unplug(); need(!picked().length, 'Телефон не должен быть выделен до явного клика');
        press(row(phone), 'явный выбор снимка телефона');
        need(only(phone) && focused(row(phone)), 'Клик не выделил снимок телефона');
        key('Enter'); await paint();
        const title = q('.window.front .inside h2'), source = title?.nextElementSibling;
        check('explorer.reselect.enter-opens-exact-phone-photo', shown(title) && shown(source) &&
          title.innerText === 'IMG_2512.jpg' && source.innerText === 'Этот компьютер › Смартфон › Внутренняя память › DCIM' &&
          shown(q('.window.front .photoArt')));
      });
      await branch('explorer.reconnect', async () => {
        await unplug(); need(!picked().length, 'Неожиданное выделение до повторного подключения');
        toggleSD('Подключить'); await paint();
        check('explorer.reconnect.restores-original-selection', frontKey() === 'folder' && !explorer('.exDevices') &&
          searchKept() && rows().length === 2 && point(row(sd)) && point(row(phone)) && only(sd));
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
  start.textContent = 'Проверить границы второго аудита';
  start.style.cssText = 'position:fixed;inset:30% auto auto 15%;z-index:10000;background:white;color:black;padding:20px';
  start.addEventListener('click', event => { start.remove(); void run(event); }, {once:true});
  document.body.append(start);
})();
