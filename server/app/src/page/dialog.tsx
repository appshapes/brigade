// A dialog, and the one that picks something from a list. The browser's own `<dialog>` keeps the focus inside, closes on
// Escape and gives the focus back.

import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type ReactNode } from "react";

export const isMac = /Mac|iP(hone|ad)/.test(navigator.platform);
export const isSend = (event: { key: string; metaKey: boolean; ctrlKey: boolean }): boolean =>
  event.key === "Enter" && (event.metaKey || event.ctrlKey);

export function Dialog({ label, close, wide, children }: { label: string; close: () => void; wide?: boolean; children: ReactNode }) {
  const dialog = useRef<HTMLDialogElement>(null);
  // Before anything in it is measured, and closed while it is still there, or the focus would not go back.
  useLayoutEffect(() => {
    const element = dialog.current!;
    if (!element.open) element.showModal();
    return () => element.close();
  }, []);
  return (
    <dialog
      ref={dialog}
      aria-label={label}
      className={wide ? "wide" : undefined}
      // The browser lets a page hold back its own closing only once, so Escape never comes to it.
      onKeyDown={(event) => {
        if (event.key !== "Escape" || event.nativeEvent.isComposing) return;
        event.preventDefault();
        close();
      }}
      onCancel={(event) => {
        event.preventDefault();
        close();
      }}
      // A phone's own way back can close it all the same: what is in it is not over with that.
      onClose={() => dialog.current?.isConnected && dialog.current.showModal()}
      // The dialog itself is hit only beside what is in it.
      onPointerDown={(event) => event.target === dialog.current && close()}
    >
      <div className="inside">{children}</div>
    </dialog>
  );
}

export interface Option {
  key: string;
  name: string;
  /** Words it is found by beside its name. */
  also?: string;
  mark?: ReactNode;
  hint?: ReactNode;
  group?: string;
}

interface Common {
  label: string;
  options: Option[];
  close: () => void;
  /** The words so far, for options that come from elsewhere. */
  words?: (words: string) => void;
  /** An option for words that no option has, such as a new tag. */
  make?: (words: string) => Option | undefined;
  /** Options that were found by the server and are shown whatever the words are. */
  found?: Option[];
  none?: string;
  initial?: string;
}

/** Picks one, at once. */
export function Pick({ pick, chosen, ...common }: Common & { chosen?: string | undefined; pick: (key: string) => void }) {
  return (
    <Dialog label={common.label} close={common.close}>
      <Options
        {...common}
        chosen={chosen === undefined ? [] : [chosen]}
        take={(key) => {
          common.close();
          pick(key);
        }}
      />
    </Dialog>
  );
}

/** Picks several, and hands them back when it is done. */
export function PickSome({ pick, chosen, ...common }: Common & { chosen: string[]; pick: (keys: string[], before: string[]) => void }) {
  // What was chosen when this opened: somebody else can change it meanwhile, and that was not picked here.
  const [before] = useState(chosen);
  const [keys, setKeys] = useState(before);
  const done = () => {
    common.close();
    pick(keys, before);
  };
  const options = [
    ...common.options,
    ...keys.filter((key) => !common.options.some((option) => option.key === key)).map((key) => ({ key, name: key })),
  ];
  return (
    <Dialog label={common.label} close={common.close}>
      <div onKeyDown={(event) => isSend(event) && (event.preventDefault(), done())}>
        <Options
          {...common}
          options={options}
          many
          chosen={keys}
          take={(key) => setKeys(keys.includes(key) ? keys.filter((one) => one !== key) : [...keys, key])}
        />
        <div className="acts">
          <button type="button" className="first" onClick={done}>Done</button>
          <span className="quiet">Enter picks, {isMac ? "⌘" : "Ctrl"}+Enter is done</span>
        </div>
      </div>
    </Dialog>
  );
}

const SHOWN = 100;

function Options({ label, options, chosen, take, words: tell, make, found = [], none = "Nothing has these words.", many, initial = "" }: Common & {
  chosen: string[];
  take: (key: string) => void;
  many?: boolean;
}) {
  const [words, setWords] = useState(initial);
  const id = useId();
  const list = useRef<HTMLUListElement>(null);
  const shown = useMemo(() => {
    const asked = words.toLowerCase().split(/\s+/).filter(Boolean);
    const fits = options.filter(({ name, also }) => {
      const text = `${name} ${also ?? ""}`.toLowerCase();
      return asked.every((word) => text.includes(word));
    });
    // What begins with the words is meant before what has them somewhere.
    const begins = ({ name }: Option) => (name.toLowerCase().startsWith(words.trim().toLowerCase()) ? 0 : 1);
    const groups = [...new Set(fits.map(({ group }) => group))];
    const place = ({ group }: Option) => groups.indexOf(group);
    if (asked.length > 0) fits.sort((a, b) => place(a) - place(b) || begins(a) - begins(b));
    const made = asked.length > 0 ? make?.(words.trim()) : undefined;
    const more = found.filter(({ key }) => !fits.some((option) => option.key === key));
    return [...fits.slice(0, SHOWN), ...more, ...(made ? [made] : [])];
  }, [options, words, make, found]);
  const first = many ? 0 : Math.max(0, shown.findIndex(({ key }) => chosen.includes(key)));
  const [at, setAt] = useState(first);
  const active = Math.min(at, shown.length - 1);
  useEffect(() => {
    list.current?.children[active]?.scrollIntoView({ block: "nearest" });
  }, [active]);

  const onKeyDown = (event: KeyboardEvent) => {
    const move = { ArrowDown: 1, ArrowUp: -1, PageDown: 8, PageUp: -8 }[event.key];
    if (move) {
      event.preventDefault();
      if (shown.length > 0) setAt(Math.abs(move) === 1 ? (active + move + shown.length) % shown.length : Math.min(shown.length - 1, Math.max(0, active + move)));
    } else if (event.key === "Enter" && !isSend(event) && !event.nativeEvent.isComposing) {
      event.preventDefault();
      if (shown[active]) take(shown[active].key);
    }
  };
  return (
    <>
      <input
        type="text"
        role="combobox"
        aria-label={label}
        aria-expanded="true"
        aria-controls={id}
        aria-activedescendant={shown[active] ? `${id}-${active}` : undefined}
        aria-autocomplete="list"
        autoFocus
        autoComplete="off"
        placeholder={label}
        value={words}
        onKeyDown={onKeyDown}
        onChange={({ target }) => {
          setWords(target.value);
          setAt(0);
          tell?.(target.value);
        }}
      />
      <ul id={id} ref={list} role="listbox" aria-label={label} aria-multiselectable={many} className="options">
        {shown.map((option, index) => (
          <li
            key={option.key}
            id={`${id}-${index}`}
            role="option"
            aria-selected={many ? chosen.includes(option.key) : index === active}
            className={index === active ? "active" : undefined}
            data-group={option.group !== shown[index - 1]?.group ? option.group : undefined}
            onPointerMove={() => index !== active && setAt(index)}
            onClick={() => take(option.key)}
          >
            {many && <span className={chosen.includes(option.key) ? "box done" : "box"} />}
            {option.mark}
            <span className="name">{option.name}</span>
            {!many && chosen.includes(option.key) && <span className="hint">now</span>}
            {option.hint !== undefined && <span className="hint">{option.hint}</span>}
          </li>
        ))}
      </ul>
      {shown.length === 0 && <p className="quiet" role="status">{none}</p>}
    </>
  );
}
