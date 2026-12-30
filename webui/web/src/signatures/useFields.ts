import { useEffect, useRef, type RefObject } from 'react';

/** Puts a field where one was writing: the place isn't lost while a button is pressed. Without one, at the end. */
export function useFields(editor: RefObject<HTMLDivElement | null>, onChange: () => void): (text: string) => void {
  const caret = useRef<Range | null>(null);
  useEffect(() => {
    const moved = () => {
      const r = document.getSelection();
      if (r?.rangeCount && editor.current?.contains(r.anchorNode)) caret.current = r.getRangeAt(0).cloneRange();
    };
    document.addEventListener('selectionchange', moved);
    return () => document.removeEventListener('selectionchange', moved);
  }, [editor]);
  return (text) => {
    const root = editor.current!;
    const r = caret.current && root.contains(caret.current.startContainer) ? caret.current : null;
    const node = document.createTextNode(text);
    if (r) {
      r.deleteContents();
      r.insertNode(node);
      r.setStartAfter(node);
      r.collapse(true);
    } else (root.lastElementChild ?? root).append(node);
    onChange();
  };
}
