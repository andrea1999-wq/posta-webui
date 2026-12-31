// Runs inside the browser opened by formatting.test.ts, after formatting.page.js, whose helpers it uses.
const PICTURE = (id, more = '') => `<img id="${id}" src="${SQUARE}" ${more}>`;
const SQUARE = `data:image/svg+xml;base64,${btoa('<svg xmlns="http://www.w3.org/2000/svg" width="200" height="100"><rect width="200" height="100" fill="red"/></svg>')}`;
const img = (id) => document.getElementById(id);
const tidy = () =>
  root.innerHTML.replace(/<img[^>]*id="(\w+)"[^>]*>/g, '[$1]').replace(/ style="[^"]*"| align="[^"]*"/g, '');
const at = (node, n) => {
  const r = document.createRange();
  r.setStart(node, n);
  return r;
};
const press = (e, type, x, y, more = {}) =>
  e.dispatchEvent(
    new PointerEvent(type, {
      bubbles: true,
      cancelable: true,
      clientX: x,
      clientY: y,
      pointerId: 7,
      pointerType: 'mouse',
      button: 0,
      ...more,
    }),
  );
const middle = (e) => {
  const r = e.getBoundingClientRect();
  return [r.left + r.width / 2, r.top + r.height / 2];
};

Object.assign(cases, {
  'foto al centro di un paragrafo: lo divide, e prende una riga sua'() {
    start(`<p>uno ${PICTURE('a')} due</p>`);
    place(root, img('a'), 'center');
    same(tidy(), '<p>uno </p><div>[a]</div><p> due</p>');
    same([placeOf(root, img('a')), img('a').parentElement.getAttribute('align')], ['center', 'center']);
    place(root, img('a'), 'right');
    same([placeOf(root, img('a')), tidy()], ['right', '<p>uno </p><div>[a]</div><p> due</p>']);
    place(root, img('a'), 'left');
    same([placeOf(root, img('a')), img('a').parentElement.hasAttribute('style')], ['left', false]);
  },
  'foto con il testo intorno: entra nella riga sotto, e Outlook lo capisce'() {
    start(`<div>${PICTURE('a')}</div><div>testo</div>`);
    place(root, img('a'), 'wrapRight');
    same(tidy(), '<div>[a]testo</div>');
    same(
      [img('a').style.float, img('a').getAttribute('align'), placeOf(root, img('a'))],
      ['right', 'right', 'wrapRight'],
    );
    place(root, img('a'), 'center');
    same([img('a').style.float, placeOf(root, img('a'))], ['', 'center']);
  },
  'foto con testo intorno, ma sotto c’è la firma: non ci entra'() {
    start(`<div>${PICTURE('a')}</div><div class="posta-firma">Anna</div>`);
    place(root, img('a'), 'wrapLeft');
    same(tidy(), '<div>[a]</div><div class="posta-firma">Anna</div>');
  },
  'foto spostata fra due parole, con il suo link'() {
    start(`<div>uno <a href="https://x.it">${PICTURE('a')}</a></div><div id="b">due tre</div>`);
    moveTo(root, img('a'), at(root.querySelector('#b').firstChild, 4));
    same(tidy(), '<div>uno </div><div id="b">due <a href="https://x.it">[a]</a>tre</div>');
  },
  'foto con una riga sua: spostandola la riga la segue, e non ne resta una vuota'() {
    start(`<div>${PICTURE('a')}</div><div>uno</div><div id="b">due</div>`);
    place(root, img('a'), 'center');
    const r = root.querySelector('#b').getBoundingClientRect();
    const to = dropPoint(root, img('a'), r.left + 5, r.bottom - 2);
    moveTo(root, img('a'), to);
    same(tidy(), '<div>uno</div><div id="b">due</div><div>[a]</div><div><br></div>');
    same(placeOf(root, img('a')), 'center');
  },
  'foto in una cella: la cella resta'() {
    start(`<table><tbody><tr><td>${PICTURE('a')}</td><td id="c">x</td></tr></tbody></table>`);
    moveTo(root, img('a'), at(root.querySelector('#c').firstChild, 1));
    same(tidy(), '<table><tbody><tr><td><br></td><td id="c">x[a]</td></tr></tbody></table>');
    removePicture(root, img('a'));
    same(tidy(), '<table><tbody><tr><td><br></td><td id="c">x</td></tr></tbody></table>');
  },
  'foto dentro un testo colorato: esce senza rompere niente'() {
    start(`<div>uno <b>due ${PICTURE('a')}</b> tre</div>`);
    place(root, img('a'), 'center');
    same(root.textContent, 'uno due  tre');
    same(placeOf(root, img('a')), 'center');
  },
  async 'cornice: tirando un angolo cambia la larghezza, e le proporzioni restano'() {
    start(`<div>testo ${PICTURE('a')}</div>`);
    await img('a').decode();
    const frame = new PictureFrame(root, f, 'sposta');
    f.choose(img('a'));
    frame.show();
    const box = document.querySelector('.picture-frame');
    same([box.hidden, Math.round(box.getBoundingClientRect().width)], [false, 200]);
    const corner = box.querySelector('.se');
    press(corner, 'pointerdown', 300, 300);
    press(window, 'pointermove', 250, 300);
    press(window, 'pointerup', 250, 300);
    const r = img('a').getBoundingClientRect();
    same([r.width, r.height, img('a').getAttribute('width')], [150, 75, '150']);
    // Escape gives up.
    press(corner, 'pointerdown', 300, 300);
    press(window, 'pointermove', 200, 300);
    dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape' }));
    same(img('a').getBoundingClientRect().width, 150);
    frame.off();
    same(document.querySelectorAll('.picture-frame, .picture-drop').length, 0);
  },
  async 'cornice: trascinando la foto va dove la si lascia, e un clic non la muove'() {
    start(`<div>${PICTURE('a')}</div><div>uno</div><div id="b">due</div>`);
    await img('a').decode();
    const frame = new PictureFrame(root, f, 'sposta');
    const [x, y] = middle(img('a'));
    press(img('a'), 'pointerdown', x, y);
    press(window, 'pointermove', x + 2, y);
    press(window, 'pointerup', x + 2, y);
    same(tidy(), '<div>[a]</div><div>uno</div><div id="b">due</div>');
    const b = root.querySelector('#b').getBoundingClientRect();
    press(img('a'), 'pointerdown', x, y);
    press(window, 'pointermove', b.left + 4, b.top + 2);
    same(document.querySelector('.picture-drop').hidden, false);
    press(window, 'pointerup', b.left + 4, b.top + 2);
    same(tidy(), '<div>uno</div><div>[a]</div><div id="b">due</div>');
    same([f.image() === img('a'), img('a').hasAttribute('class')], [true, false]);
    frame.off();
  },
});
