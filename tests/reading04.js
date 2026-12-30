// Concept 04 PDF: removing the tool must keep the cited heating row in view.
function readingRow04() {
  const page = document.querySelector('.front .page');
  const row = page?.querySelector('.charges[data-row="1"]');
  if (!row?.innerText.includes('Отопление')) return false;
  const r = row.getBoundingClientRect(), p = page.getBoundingClientRect();
  return r.height > 0 && r.top >= p.top - 1 && r.bottom <= p.bottom + 1 &&
    row.contains(document.elementFromPoint(r.left + r.width / 2, r.top + r.height / 2));
}