import type { Formatting } from './formatting';
import { dropPoint, moveTo, placeOf } from './pictures';

/** Smaller than this it couldn't be grabbed any more. */
const SMALLEST_PICTURE = 16;
/** Pixels before a press becomes a move: a hand is never still. */
const STILL = 5;
/** How close to the edge the text starts to scroll. */
const EDGE = 40;

/**
 * The frame around the picture chosen: pull a corner to resize it, drag it (or its handle, with a finger) to move it.
 * Without React, so the PC program can use it. It stands next to the text, never inside it.
 */
export class PictureFrame {
  private readonly host: HTMLElement;
  private readonly box: HTMLElement;
  private readonly size: HTMLElement;
  private readonly mark: HTMLElement;
  private readonly undo: (() => void)[] = [];
  private image: HTMLImageElement | null = null;
  private busy = false;

  private readonly root: HTMLElement;
  private readonly format: Pick<Formatting, 'image' | 'choose' | 'resize'>;

  constructor(root: HTMLElement, format: Pick<Formatting, 'image' | 'choose' | 'resize'>, moveTitle: string) {
    this.root = root;
    this.format = format;
    this.host = root.parentElement!;
    const make = (cls: string, into?: HTMLElement) => {
      const e = root.ownerDocument.createElement('span');
      e.className = cls;
      into?.append(e);
      return e;
    };
    this.box = make('picture-frame', this.host);
    this.mark = make('picture-drop', this.host);
    this.size = make('picture-size', this.box);
    this.box.hidden = this.mark.hidden = true;
    for (const corner of ['nw', 'ne', 'sw', 'se']) {
      const h = make(`picture-corner ${corner}`, this.box);
      this.on(h, 'pointerdown', (e) => this.image && this.resizing(e, this.image, corner.endsWith('e') ? 1 : -1));
    }
    const handle = make('picture-move', this.box);
    handle.title = moveTitle;
    this.on(handle, 'pointerdown', (e) => this.image && this.moving(e, this.image, 0));
    // A finger on the picture scrolls the page: it moves with the handle.
    this.on(root, 'pointerdown', (e) => {
      if (e.target instanceof HTMLImageElement && e.pointerType === 'mouse' && e.button === 0)
        this.moving(e, e.target, STILL);
    });
    this.on(root, 'dragstart', (e) => e.target instanceof HTMLImageElement && e.preventDefault());
    const show = () => this.show();
    this.on(root, 'input', show);
    this.on(root, 'load', show, true);
    this.on(root.ownerDocument, 'selectionchange', show);
    const grown = new ResizeObserver(show);
    grown.observe(root);
    this.undo.push(() => grown.disconnect());
  }
  private on<K extends keyof DocumentEventMap>(
    where: EventTarget,
    name: K,
    what: (e: DocumentEventMap[K]) => unknown,
    capture = false,
  ) {
    where.addEventListener(name, what as EventListener, capture);
    this.undo.push(() => where.removeEventListener(name, what as EventListener, capture));
  }
  /** The window closes. */
  off() {
    for (const u of this.undo) u();
    this.box.remove();
    this.mark.remove();
  }

  /** Puts the frame around the picture chosen, or hides it. */
  show() {
    // While the size is typed the text has no selection: the frame stays where it was.
    const active = this.root.ownerDocument.activeElement;
    if (!this.busy && (active === this.root || !this.image?.isConnected)) this.image = this.format.image();
    this.box.hidden = !this.image?.isConnected;
    if (!this.image || this.box.hidden) return;
    this.at(this.box, this.image.getBoundingClientRect());
    this.size.textContent = `${Math.round(this.image.getBoundingClientRect().width)} px`;
  }
  /** Where the host stands on the screen. In the PC program the text is the whole page, and it's the page that scrolls. */
  private seen(): Pick<DOMRect, 'left' | 'top' | 'bottom'> {
    const page = this.root.ownerDocument.documentElement;
    return this.host === page ? { left: 0, top: 0, bottom: page.clientHeight } : this.host.getBoundingClientRect();
  }
  private at(e: HTMLElement, r: { left: number; top: number; width: number; height: number }) {
    const h = this.seen();
    e.style.left = `${r.left - h.left + this.host.scrollLeft}px`;
    e.style.top = `${r.top - h.top + this.host.scrollTop}px`;
    e.style.width = `${r.width}px`;
    e.style.height = `${r.height}px`;
  }
  /** From here on, until the button goes up. Escape gives up. */
  private follow(e: PointerEvent, move: (e: PointerEvent) => void, end: (done: boolean) => void) {
    const w = this.root.ownerDocument.defaultView!;
    const stop = (done: boolean) => {
      w.removeEventListener('pointermove', onMove);
      w.removeEventListener('pointerup', onUp);
      w.removeEventListener('pointercancel', onCancel);
      w.removeEventListener('keydown', onKey, true);
      this.busy = false;
      this.box.classList.remove('busy');
      end(done);
      this.show();
    };
    const onMove = (x: PointerEvent) => x.pointerId === e.pointerId && move(x);
    const onUp = (x: PointerEvent) => x.pointerId === e.pointerId && stop(true);
    const onCancel = (x: PointerEvent) => x.pointerId === e.pointerId && stop(false);
    const onKey = (x: KeyboardEvent) => {
      if (x.key !== 'Escape') return;
      // Not also the window being written in.
      x.preventDefault();
      x.stopPropagation();
      stop(false);
    };
    w.addEventListener('pointermove', onMove);
    w.addEventListener('pointerup', onUp);
    w.addEventListener('pointercancel', onCancel);
    w.addEventListener('keydown', onKey, true);
  }

  private resizing(e: PointerEvent, image: HTMLImageElement, side: 1 | -1) {
    e.preventDefault();
    const before = image.getAttribute('style');
    const start = image.getBoundingClientRect().width;
    const css = getComputedStyle(this.root);
    const most = this.root.clientWidth - parseFloat(css.paddingLeft) - parseFloat(css.paddingRight);
    // In the middle it grows on both sides: twice, to stay under the finger.
    const pull = placeOf(this.root, image) === 'center' ? 2 : 1;
    let width = Math.round(start);
    this.busy = true;
    this.box.classList.add('busy');
    this.follow(
      e,
      (x) => {
        width = Math.round(Math.min(most, Math.max(SMALLEST_PICTURE, start + (x.clientX - e.clientX) * side * pull)));
        image.style.width = `${width}px`;
        image.style.height = 'auto';
        this.show();
      },
      (done) => {
        if (done && width !== Math.round(start)) this.format.resize(width, image);
        else if (before === null) image.removeAttribute('style');
        else image.setAttribute('style', before);
        this.format.choose(image);
      },
    );
  }

  private moving(e: PointerEvent, image: HTMLImageElement, still: number) {
    e.preventDefault();
    let to: Range | null = null;
    let gone = false;
    this.follow(
      e,
      (x) => {
        if (!gone && Math.hypot(x.clientX - e.clientX, x.clientY - e.clientY) < still) return;
        if (!gone) {
          gone = this.busy = true;
          this.image = image;
          this.box.classList.add('busy');
          image.classList.add('picture-moving');
        }
        const h = this.seen();
        if (x.clientY < h.top + EDGE) this.host.scrollBy(0, -12);
        else if (x.clientY > h.bottom - EDGE) this.host.scrollBy(0, 12);
        to = dropPoint(this.root, image, x.clientX, x.clientY);
        this.show();
        this.point(to);
      },
      (done) => {
        image.classList.remove('picture-moving');
        if (!image.classList.length) image.removeAttribute('class');
        this.mark.hidden = true;
        if (done && gone && to) moveTo(this.root, image, to);
        this.root.focus({ preventScroll: true });
        this.format.choose(image);
      },
    );
  }
  /** A line where the picture would go: upright between two letters, lying between two lines. */
  private point(to: Range | null) {
    this.mark.hidden = !to;
    if (!to) return;
    const letter = to.getClientRects()[0];
    if (letter && to.startContainer.nodeType === 3)
      return this.at(this.mark, { left: letter.left - 1, top: letter.top, width: 2, height: letter.height });
    const n = to.startContainer.childNodes;
    const [next, prev] = [n[to.startOffset], n[to.startOffset - 1]];
    const e = next instanceof HTMLElement ? next : prev instanceof HTMLElement ? prev : this.root;
    const r = e.getBoundingClientRect();
    this.at(this.mark, {
      left: r.left,
      top: e === next ? r.top - 1 : r.bottom - 1,
      width: Math.max(r.width, 24),
      height: 2,
    });
  }
}
