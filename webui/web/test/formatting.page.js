// Runs inside the browser opened by formatting.test.ts: `Formatting` and the rest of the module are already there.
const results = [];
const root = document.getElementById('text');
let f;
const start = (html) => {
  root.innerHTML = html;
  f = new Formatting(root);
  root.focus();
};
/** Chooses the text of an element, or a part of it. */
const select = (q, from = 0, to) => {
  const e = root.querySelector(q);
  const r = document.createRange();
  r.selectNodeContents(e);
  if (to) {
    r.setStart(e.firstChild, from);
    r.setEnd(e.firstChild, to);
  }
  getSelection().removeAllRanges();
  getSelection().addRange(r);
  f.remember();
};
const caret = (q, at = 0) => (getSelection().collapse(root.querySelector(q), at), f.remember());
const type = (t) => (document.execCommand('insertText', false, t), f.settle());
const holder = (word) => [...root.querySelectorAll('*')].reverse().find((e) => e.textContent.includes(word) && ![...e.children].some((c) => c.textContent.includes(word)));
const style = (word) => getComputedStyle(holder(word));
const same = (a, b, what) => {
  if (JSON.stringify(a) !== JSON.stringify(b)) throw new Error(`${what ?? ''} ${JSON.stringify(a)} invece di ${JSON.stringify(b)} in ${root.innerHTML}`);
};
const cases = {
  'font, e ritorno a quello di partenza'() {
    start('<div>ciao <b>mondo</b></div>');
    select('b');
    f.font('Georgia');
    same(f.look().font, 'Georgia');
    same(f.look().bold, true);
    same(root.innerHTML.includes('Georgia'), true);
    f.font('');
    same(f.look().font, '');
    same(/font-family|posta-none/.test(root.innerHTML), false);
  },
  'grandezza in numeri, anche da 48 e su un testo già cambiato'() {
    start('<div id="a">ciao mondo</div>');
    for (const n of [48, 12, 23, 48, 10, 11]) {
      select('#a');
      f.size(n);
      same(f.look().size, n);
    }
    same(/size="/.test(root.innerHTML), false);
    select('#a');
    f.size(null);
    same(f.look().size, 15);
  },
  'grandezza scelta senza selezione: vale per le lettere dopo'() {
    start('<div id="a">prima</div>');
    caret('#a', 1);
    f.size(30);
    type('dopo');
    same(style('dopo').fontSize, '30px');
    same(style('prima').fontSize, '15px');
  },
  'le grandezze di un messaggio citato restano'() {
    start('<div id="a">mio</div><blockquote type="cite"><font size="7">suo</font></blockquote>');
    select('#a');
    f.size(20);
    same(root.querySelector('blockquote').innerHTML, '<font size="7">suo</font>');
  },
  'colore del testo, e di nuovo automatico'() {
    start('<div id="a">ciao</div>');
    select('#a');
    f.color('#d32f2f');
    same(style('ciao').color, 'rgb(211, 47, 47)');
    f.restore();
    f.color(null);
    same(root.innerHTML.includes('color'), false);
  },
  'evidenziatore: scuro sotto, ma chi ha un colore suo lo tiene'() {
    start('<div id="a">ciao</div><div id="b">rosso</div>');
    select('#a');
    f.marker('#fff176');
    same(style('ciao').backgroundColor, 'rgb(255, 241, 118)');
    same(style('ciao').color, 'rgb(32, 33, 36)');
    f.marker(null);
    same(/color/.test(root.innerHTML), false);
    select('#b');
    f.color('#d32f2f');
    f.marker('#fff176');
    same(style('rosso').color, 'rgb(211, 47, 47)');
  },
  'allineamento, rientri, titoli e ritorno'() {
    start('<div id="a">ciao</div>');
    for (const x of ['center', 'right', 'justify', 'left']) {
      caret('#a, div');
      f.align(x);
      same(f.look().align, x);
    }
    f.indent(true);
    const dentro = holder('ciao').getBoundingClientRect().left;
    f.indent(false);
    same(dentro - holder('ciao').getBoundingClientRect().left, 40);
    f.block('h1');
    same(f.look().block, 'h1');
    f.block('h2');
    same(f.look().block, 'h2');
    f.block('h2');
    same(f.look().block, 'text');
  },
  'linea, con lo spazio per continuare sotto'() {
    start('<div id="a">ciao</div>');
    caret('#a', 1);
    f.line();
    same(!!root.querySelector('hr')?.nextSibling, true);
  },
  'tabella: righe, colonne, Tab, e via'() {
    start('<div id="a">ciao</div>');
    caret('#a', 1);
    f.table(2, 3);
    const t = () => root.querySelector('table');
    const size = () => [t().rows.length, t().rows[0].cells.length];
    same(size(), [2, 3]);
    same(!!t().nextSibling, true);
    same(f.look().table, true);
    type('uno');
    same(t().rows[0].cells[0].textContent, 'uno');
    f.changeTable('row+');
    same(size(), [3, 3]);
    same(t().rows[1].cells[0].style.padding, '6px 9px');
    f.changeTable('column+');
    same(size(), [3, 4]);
    f.changeTable('column-');
    f.changeTable('row-');
    same(size(), [2, 3]);
    caret('tr:last-child td:last-child');
    same(f.tab(false), true);
    same(size(), [3, 3]);
    same(f.tab(true), true);
    f.changeTable('table-');
    same(t(), null);
    same(root.textContent, 'ciao');
    same(f.tab(false), false);
  },
  'le tabelle di un messaggio citato non si toccano'() {
    start('<blockquote type="cite"><table><tbody><tr><td id="c">x</td></tr></tbody></table></blockquote>');
    caret('#c');
    same(f.look().table, false);
    f.changeTable('table-');
    same(!!root.querySelector('table'), true);
  },
  async 'foto: larga al massimo una pagina, poi quanto si vuole'() {
    const k = document.createElement('canvas');
    k.width = 1500;
    k.height = 300;
    start('<div id="a">ciao</div>');
    caret('#a', 1);
    await f.insertImage(k.toDataURL());
    const i = root.querySelector('img');
    same(f.width(i), 600);
    f.choose(i);
    same(f.look().image, 600);
    f.resize(250);
    same([f.look().image, i.getAttribute('width'), Math.round(i.getBoundingClientRect().width / i.getBoundingClientRect().height)], [250, '250', 5]);
    f.resize(null);
    same([f.look().image, i.hasAttribute('width')], [1500, false]);
  },
  'il cursore torna dov’era dopo aver scritto in un altro campo'() {
    start('<div id="a">ciao mondo</div>');
    select('#a', 0, 4);
    document.getElementById('other').focus();
    f.restore();
    f.color('#1c7ed6');
    same(style('ciao').color, 'rgb(28, 126, 214)');
    same(style('mondo').color, 'rgb(0, 0, 0)');
  },
  'le modifiche si vengono a sapere, e si annullano'() {
    start('<div id="a">ciao</div>');
    let times = 0;
    const count = () => times++;
    root.addEventListener('input', count);
    caret('#a', 1);
    f.table(1, 1);
    const before = times;
    f.changeTable('row+');
    same(times > before, true);
    root.removeEventListener('input', count);
    start('<div id="a">ciao</div>');
    select('#a');
    f.size(30);
    document.execCommand('undo');
    document.execCommand('undo');
    same(style('ciao').fontSize, '15px');
  },
};
for (const [name, run] of Object.entries(cases)) {
  try {
    await run();
    results.push([name, '']);
  } catch (e) {
    results.push([name, String(e?.message ?? e)]);
  }
}
document.getElementById('results').textContent = JSON.stringify(results);
