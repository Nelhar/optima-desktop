;(() => {
  'use strict';
  const pass = [], fail = [];
  const q = (selector, root = document) => root?.querySelector(selector) ?? null;
  const chart = 'chart', pdf = 'pdf';
  const verdict = /Предложения по книге|Проверка пройдена|Замечаний\s*:/u;
  const links = '[data-a^="cite:"]';
  const win = key => q(`.window[data-win="${key}"]`);
  const active = () => q('.window.front')?.dataset.win;
  const helper = (key = chart) => q('.helper', win(key));
  const inside = (key = chart) => q('.inside', helper(key));
  const field = (row, part = 'criterion') => q(`[data-${part}="${row}"]`, win(chart));
  const text = el => (el?.textContent ?? '').replace(/\s+/gu, ' ').trim();
  const shown = el => !!el?.getClientRects().length &&
    (el.checkVisibility?.({visibilityProperty:true, opacityProperty:true}) ?? getComputedStyle(el).visibility === 'visible');
  const usable = el => shown(el) && !el.closest('[inert], :disabled, [aria-disabled="true"]');
  const action = (root, key) => q(`button[data-a="${key}"]`, root);
  const revoke = (key = chart) => action(inside(key), 'dismiss');
  const running = (key = chart) => text(revoke(key)) === 'Отозвать доступ' && /^Проверяем строки/u.test(text(inside(key)));
  const bookResult = () => verdict.test(text(inside())) && !running();
  const pdfResult = () => /Сумма сходится/u.test(text(inside(pdf))) && !!q(links, inside(pdf)) && !running(pdf);
  const check = (name, value) => (value ? pass : fail).push(name);
  const need = (value, message) => { if (!value) throw new Error(message); return value; };
  const control = (name, value, message) => { need(value, message); pass.push('control.' + name); };
  const sleep = ms => new Promise(resolve => setTimeout(resolve, ms));
  // The unmodified demo replies in 1100 ms. Negative checks span that deadline.
  const lateWindow = () => sleep(1600);
  const until = async predicate => {
    const deadline = performance.now() + 4500;
    do {
      if (predicate()) return true;
      await sleep(20);
    } while (performance.now() < deadline);
    return !!predicate();
  };

  function click(root, key) {
    const button = action(root, key);
    need(usable(button), 'Недоступна команда ' + key);
    button.click();
  }
  const sys = key => click(q('.sys'), key);
  const dialog = key => click(q('.pop'), key);
  const doc = (key, command) => {
    need(active() === key, 'Ожидалось активное окно ' + key);
    click(win(key), command);
  };
  const raise = key => {
    if (active() !== key) sys('app:' + key);
    need(active() === key, 'Не удалось поднять ' + key);
  };
  const openBook = () => { sys('start'); dialog('app:chart'); doc(chart, 'max'); };
  const openPdf = () => { sys('windows'); dialog('receipt:0'); };
  const ask = (key = chart) => { doc(key, 'tool'); click(inside(key), 'consent'); };
  const allow = (key = chart) => {
    click(inside(key), 'allow');
    need(running(key), 'Нет состояния проверки до ответа: ' + key);
  };
  const startBook = () => { openBook(); ask(); allow(); };

  function focus(el) {
    need(usable(el), 'Цель фокуса недоступна');
    el.focus({preventScroll:true});
    need(document.activeElement === el, 'Цель не получила DOM-фокус');
  }
  function edit(row, value, part) {
    const input = field(row, part);
    focus(input);
    need(!input.readOnly && input.value !== value, 'Нужна новая правка книги');
    input.value = value;
    input.dispatchEvent(new InputEvent('input', {bubbles:true, inputType:'insertReplacementText', data:value}));
  }
  const onScreen = (r, clip) => r.width > 0 && r.height > 0 &&
    Math.min(r.right, clip.right, innerWidth) > Math.max(r.left, clip.left, 0) &&
    Math.min(r.bottom, clip.bottom, innerHeight) > Math.max(r.top, clip.top, 0);
  function renderedText(root) {
    if (!shown(root)) return '';
    const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
    const visible = [];
    for (let node; (node = walker.nextNode());) {
      if (!node.data.trim() || !shown(node.parentElement)) continue;
      const clip = (node.parentElement.closest('.scroll') ?? root).getBoundingClientRect();
      const range = document.createRange();
      range.selectNodeContents(node);
      if ([...range.getClientRects()].some(rect => onScreen(rect, clip))) visible.push(node.data);
    }
    return visible.join(' ');
  }
  const versions = value => [...value.matchAll(/верси(?:я|и|ю|ей|е)\s*(?:№\s*)?(\d+)/giu)].map(m => Number(m[1]));
  const bookVersion = () => versions(text(q('[data-book-version]', win(chart))))[0];
  const hasOnlyVersion = (value, revision) => {
    const found = versions(value);
    return found.length > 0 && found.every(v => v === revision);
  };
  const bookmark = () => action(win(pdf), 'bookmark:3');
  const favorite = () => action(win(chart), 'save');
  const marked = button => button?.getAttribute('aria-pressed') === 'true';
  const noBookHighlight = () => {
    const highlight = win(chart)?.owner?.highlight;
    return !q('.cite', win(chart)) && (highlight == null || highlight === -1);
  };
  function noBookPublication() {
    return !verdict.test(text(helper())) && !q(links, helper()) && !win(chart)?.owner?.result && noBookHighlight();
  }
  function publicationWatch() {
    let stayedQuiet = true;
    const observer = new MutationObserver(records => {
      const status = q('#status');
      const toastChanged = records.some(({target}) => status?.contains(target));
      if (!noBookPublication() || (toastChanged && verdict.test(text(status)))) stayedQuiet = false;
    });
    observer.observe(document.body, {subtree:true, childList:true, characterData:true});
    return {quiet:() => stayedQuiet && noBookPublication(), stop:() => observer.disconnect()};
  }

  async function test(name, scenario) {
    try {
      if (q('.pop')) dialog('hide');
      for (let i = 0; i < 4 && active(); i++) doc(active(), 'close');
      need(!q('.sys .running button'), 'Не удалось очистить рабочий стол');
      await scenario();
    } catch (error) {
      fail.push(name + '.setup-or-control: ' + error.message);
    }
  }

  async function run() {
    try {
      check('control.start.real-activation', document.hasFocus());
      need(q('#studio'), 'Нет сцены #studio').style.cssText = 'width:1280px;height:780px;right:auto;bottom:auto';

      await test('consent.version', async () => {
        openBook(); ask();
        const before = bookVersion();
        control('version.consent-pending', Number.isInteger(before) && usable(action(inside(), 'allow')) &&
          !running() && noBookPublication(), 'До согласия есть версия книги и нет результата или проверки');
        check('consent.version.visible-before-allow', hasOnlyVersion(renderedText(helper()), before));
        // Replace the default R-02 duplicate with a duplicate that only the edited snapshot has.
        edit(2, 'R-01', 'book-code');
        const current = bookVersion();
        control('version.edit-while-consent-pending', Number.isInteger(current) && current > before &&
          field(2, 'book-code')?.value === 'R-01' && usable(action(inside(), 'allow')) && !running(),
          'Правка меняет версию при открытом согласии, проверка ещё не запущена');
        check('consent.version.refreshes-before-allow', hasOnlyVersion(renderedText(helper()), current));
        allow();
        check('consent.snapshot.running-uses-current-version', hasOnlyVersion(text(inside()), current));
        control('version.completed', await until(bookResult), 'Не получен результат проверки книги');
        const refs = [...inside().querySelectorAll(links)].map(text).join(' ');
        check('consent.snapshot.result-matches-edited-version-and-data', hasOnlyVersion(text(inside()), current) &&
          /повтор кода R-01/u.test(refs) && !/повтор кода R-02/u.test(refs));
      });

      await test('completion.focus.revoke', async () => {
        startBook();
        focus(revoke());
        pass.push('control.focus.revoke-focused-while-running');
        control('focus.completed-with-link', await until(() => bookResult() && q(links, inside())),
          'Не получен результат с проверяемой ссылкой');
        const target = document.activeElement;
        const status = target.closest('[role="status"], [aria-live], h2, h3, [role="heading"]');
        check('completion.focus.revoke-to-visible-result-status', inside()?.contains(target) &&
          status && verdict.test(renderedText(target)) && usable(target) &&
          !target.closest('button, a, [role="button"], [role="link"], [data-a]'));
      });

      await test('completion.focus.editor', async () => {
        startBook();
        const input = field(0), value = input?.value;
        focus(input);
        input.setSelectionRange(1, 5, 'backward');
        control('focus.editor-backward-selection-while-running', running() && input.selectionStart === 1 &&
          input.selectionEnd === 5 && input.selectionDirection === 'backward', 'Нет исходного выделения в редакторе');
        control('focus.editor-result-published', await until(bookResult), 'Проверка не завершилась при фокусе в редакторе');
        const current = field(0);
        check('completion.focus.editor-keeps-focus-and-selection', document.activeElement === current && usable(current) &&
          current.value === value && current.selectionStart === 1 && current.selectionEnd === 5 && current.selectionDirection === 'backward');
      });

      await test('detach.citation', async () => {
        openPdf(); doc(pdf, 'bookmark:3');
        openBook(); doc(chart, 'save');
        control('detach.user-marks-set', marked(favorite()) && marked(bookmark()),
          'Не выставлены «В избранном» книги и отметка строки PDF');
        ask(); allow();
        control('detach.result-link', await until(() => bookResult() && q('[data-a="cite:1"][data-cell="criterion"]', inside())),
          'Нет ссылки на пустой критерий строки 2');
        click(inside(), 'cite:1');
        control('detach.citation-navigates-to-row', q('[data-row="1"].cite', win(chart)) && document.activeElement === field(1),
          'Ссылка не выделила строку 2 и не перевела фокус в её критерий');
        need(text(revoke()) === 'Убрать инструмент', 'Нет кнопки «Убрать инструмент»');
        click(inside(), 'dismiss');
        check('detach.citation.cleared-on-removal', !helper() && noBookHighlight());
        edit(1, 'Новая проверяемая формулировка');
        check('detach.citation.not-restored-by-edit', field(1)?.value === 'Новая проверяемая формулировка' &&
          !helper() && noBookHighlight());
        check('detach.user-marks.preserved', marked(favorite()) && marked(bookmark()));
        raise(pdf);
        doc(pdf, 'resume:pdf');
        check('detach.user-marks.pdf-resumes-exact-row', marked(bookmark()) && usable(bookmark()) && document.activeElement === bookmark());
      });

      await test('revoke.concurrent', async () => {
        startBook(); openPdf(); ask(pdf); allow(pdf);
        const receipt = win(pdf)?.owner;
        raise(chart);
        control('concurrent.both-pending', running() && running(pdf), 'Обе проверки должны ожидать ответа в момент отзыва');
        const watch = publicationWatch();
        try {
          click(inside(), 'dismiss');
          check('revoke.concurrent.book-immediately-detached', !helper() && noBookPublication());
          const [pdfFinished] = await Promise.all([until(pdfResult), lateWindow()]);
          check('revoke.concurrent.book-never-publishes', !helper() && watch.quiet());
          raise(pdf);
          check('revoke.concurrent.pdf-finishes-independently', pdfFinished && pdfResult() && usable(inside(pdf)) &&
            win(pdf)?.owner === receipt && shown(q(links, inside(pdf))));
        } finally { watch.stop(); }
      });

      await test('reopen.in-flight', async () => {
        openBook(); edit(2, 'R-01', 'book-code'); ask(); allow();
        const previous = need(win(chart)?.owner, 'Нет исходного экземпляра книги');
        const watch = publicationWatch();
        try {
          doc(chart, 'close');
          need(!win(chart), 'Исходное окно книги не закрылось');
          openBook(); ask();
          control('reopen.new-instance-awaits-consent', win(chart)?.owner && win(chart).owner !== previous &&
            usable(action(inside(), 'allow')) && !running(), 'После закрытия нужна новая книга с неподтверждённым согласием');
          await lateWindow();
          check('reopen.in-flight.no-old-result-without-new-consent', watch.quiet() &&
            usable(action(inside(), 'allow')) && !running());
        } finally { watch.stop(); }
        allow();
        control('reopen.new-consent-completed', await until(bookResult), 'Новая проверка не дала результат');
        const refs = [...inside().querySelectorAll(links)].map(text).join(' ');
        check('reopen.new-consent.only-new-book-data', /повтор кода R-02/u.test(refs) && !/повтор кода R-01/u.test(refs));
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

  const button = document.createElement('button');
  button.type = 'button';
  button.textContent = 'Проверить согласие на проверку книги';
  button.style.cssText = 'position:fixed;inset:30% auto auto 15%;z-index:10000;background:white;color:black;padding:20px';
  button.addEventListener('click', event => {
    if (!event.isTrusted) return;
    button.remove();
    void run();
  });
  document.body.append(button);
})();
