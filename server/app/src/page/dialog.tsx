// A dialog, and the one that picks something from a list. The browser's own `<dialog>` keeps the focus inside, closes on
// Escape and gives the focus back.

import { useContext, useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type ChangeEvent, type KeyboardEvent, type MouseEvent, type ReactNode } from "react";
import { Icon } from "./icons.tsx";
import { useTelling, type Refused } from "./stores.ts";
import { TeamContext } from "./team.tsx";

export const isMac = /Mac|iP(hone|ad)/.test(navigator.platform);
export const isSend = (event: { key: string; metaKey: boolean; ctrlKey: boolean }): boolean =>
  event.key === "Enter" && (event.metaKey || event.ctrlKey);

/** Where something opens: at what was clicked. Without it, in the middle of the page, as when a key opened it. */
export interface At {
  left: number;
  top: number;
  right: number;
  bottom: number;
}
export const atOf = ({ currentTarget }: { currentTarget: Element }): At => {
  const { left, top, right, bottom } = currentTarget.getBoundingClientRect();
  return { left, top, right, bottom };
};

/** The same for a button that has the focus again after what it opened: Safari gives it none when it is clicked. */
export const pressed = (event: { currentTarget: HTMLElement }): At => (event.currentTarget.focus(), atOf(event));

/** Safari gives a radio button or a checkbox that is clicked no focus, and the keys after it would go nowhere. */
export const focused = (change: (isOn: boolean) => void) => ({ target }: ChangeEvent<HTMLInputElement>): void => {
  target.focus();
  change(target.checked);
};

/** What is left free between a box and the edge of the page. */
const EDGE = 8;

/** Puts a box under what it belongs to, or over it where there is more room, and always whole on the page. */
function stand(element: HTMLElement, at: At): void {
  const { offsetWidth: width, offsetHeight: height } = element;
  const [edge, gap] = [EDGE, 4];
  // By its left side, or by its right one where it would leave the page.
  const left = at.left + width > innerWidth - edge ? Math.max(edge, at.right - width) : at.left;
  const under = at.bottom + gap;
  const top = under + height <= innerHeight - edge || at.top < innerHeight - at.bottom ? under : Math.max(edge, at.top - gap - height);
  element.style.left = `${left}px`;
  element.style.top = `${Math.max(edge, Math.min(top, innerHeight - edge - height))}px`;
}

/**
 * Puts the cursor back in the box that a dialog was opened from. The browser gives that box the focus again, but once the dialog
 * is off the page Chrome has no cursor in it, and what is typed goes nowhere.
 */
function cursorOf(box: Element | null): () => void {
  if (!(box instanceof HTMLTextAreaElement || (box instanceof HTMLInputElement && box.selectionStart !== null))) return () => {};
  const [start, end, had] = [box.selectionStart, box.selectionEnd, box.value];
  return () => queueMicrotask(() => {
    if (document.activeElement !== box) return;
    // What is in it by now may be another text.
    if (box.value === had) box.setSelectionRange(start, end);
    else box.setSelectionRange(box.value.length, box.value.length);
  });
}

interface Frame {
  label: string;
  close: () => void;
  /** What Cmd+Enter or Ctrl+Enter does. */
  send?: () => void;
  wide?: boolean;
  /** Whether what is in it tells of that refusal itself. */
  tells?: (refused: Refused) => boolean;
  /** `picker`: what is chosen from, which leaves the page behind it as bright as it was. `seen-large`: it has the whole page. */
  as?: "picker" | "seen-large" | undefined;
  at?: At | undefined;
  children: ReactNode;
}

export function Dialog({ label, close, send, wide, tells, as, at, children }: Frame) {
  const dialog = useRef<HTMLDialogElement>(null);
  // Before anything in it is measured, and closed while it is still there, or the focus would not go back.
  useLayoutEffect(() => {
    const element = dialog.current!;
    const keepsCursor = cursorOf(document.activeElement);
    if (!element.open) element.showModal();
    // The browser gives the focus to the first control in it, which is not always the one that is meant.
    element.querySelector<HTMLElement>("[data-first]")?.focus();
    // On a phone there is no room beside anything.
    if (!at || innerWidth <= 760) return () => (element.close(), keepsCursor());
    stand(element, at);
    // One that grows goes up as far as it has to: what it is sent with is at its end.
    const grows = new ResizeObserver(() => {
      const top = parseFloat(element.style.top);
      const over = top + element.offsetHeight - (innerHeight - EDGE);
      if (over > 0) element.style.top = `${Math.max(EDGE, top - over)}px`;
    });
    grows.observe(element);
    return () => {
      grows.disconnect();
      element.close();
      keepsCursor();
    };
  }, []);
  return (
    <dialog
      ref={dialog}
      aria-label={label}
      className={[as, at && "at", wide && "wide"].filter(Boolean).join(" ") || undefined}
      // The browser lets a page hold back its own closing only once, so Escape never comes to it.
      onKeyDown={(event) => {
        // From anywhere in it, but not from one that was opened over it.
        if (send && isSend(event) && (event.target as Element).closest("dialog") === dialog.current) return event.preventDefault(), send();
        if (event.key !== "Escape" || event.nativeEvent.isComposing) return;
        event.preventDefault();
        // One that was opened from another closes alone.
        event.stopPropagation();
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
      <Refusals but={tells} />
    </dialog>
  );
}

/**
 * What was refused while a dialog is open, for who hears the page: whatever is behind the uppermost one is not there for a screen
 * reader, and neither is what it says. On the page it stays where it is, and nobody loses what they are just choosing.
 */
function Refusals({ but }: { but: Frame["tells"] }) {
  const { refused } = useTelling();
  const team = useContext(TeamContext);
  const [before] = useState(() => new Set(refused.map(({ key }) => key)));
  return (
    <div role="alert" className="said">
      {refused.filter((one) => !before.has(one.key) && !but?.(one)).map(({ key, store, notice: { act, kind, several, text }, kept }) => {
        const where = store && store !== team?.store ? ` in ${store.shown?.team_name}` : "";
        const what = act?.do === "add" || act?.do === "add-requirement" ? `“${act.title}” was not added${where}.` : kind === "refused" && `${several ?? "This was not done"}${where}.`;
        return <p key={key}>{[what, text, kept].filter(Boolean).join(" ")}</p>;
      })}
    </div>
  );
}

/** Asks once more before what cannot be taken back, or touches everyone. */
export function Sure({ label, yes, no = "No", close, run, children }: { label: string; yes: string; no?: string; close: () => void; run: () => void; children: ReactNode }) {
  return (
    <Dialog label={label} close={close}>
      <h2>{label}</h2>
      <p>{children}</p>
      <div className="acts">
        <button type="button" autoFocus onClick={close}>{no}</button>
        <button type="button" className="first" onClick={() => (close(), run())}>{yes}</button>
      </div>
    </Dialog>
  );
}

export interface Option {
  key: string;
  name: string;
  /** Its name as it stands there, when more than the words are shown. */
  shows?: ReactNode;
  /** Words it is found by beside its name. */
  also?: string;
  mark?: ReactNode;
  hint?: ReactNode;
  group?: string;
  /** It stands there and cannot be taken now. */
  isOff?: boolean;
}

interface Common {
  label: string;
  /** What the choice is for, when it is a work item: its number and its title. */
  about?: string | undefined;
  /** What stands in the box before anything is typed. */
  hint?: string;
  at?: At | undefined;
  /** The first nine are taken by their digits, where nobody would type one to find something. */
  digits?: boolean;
  options: Option[];
  close: () => void;
  /** The words so far, for options that come from elsewhere. */
  words?: (words: string) => void;
  /** An option for words that no option has, such as a new tag. */
  make?: (words: string) => Option | undefined;
  /** Options that were found by the server and are shown whatever the words are. */
  found?: Option[];
  /** The server has not said yet what it finds for these words: `found` is of earlier ones. */
  isDue?: boolean;
  none?: string;
  initial?: string;
  /** The key that opens this, shown where the words are typed. */
  keys?: ReactNode;
  /** What is to be read before any of them. */
  over?: ReactNode;
  /** What is said under the options, such as why somebody is none of them. */
  under?: ReactNode;
}

/** Picks one, at once. */
export function Pick({ pick, chosen, ...common }: Common & { chosen?: string | undefined; pick: (key: string) => void }) {
  return (
    <Dialog label={common.label} close={common.close} as="picker" at={common.at}>
      <Options
        {...common}
        chosen={chosen === undefined ? [] : [chosen]}
        take={(key) => {
          common.close();
          pick(key);
        }}
      />
      {common.under && <p className="said-under">{common.under}</p>}
    </Dialog>
  );
}

/** Picks several, and hands them back when it is done. */
/** `ticked` is told of what is chosen so far, where the options say something of it. */
export function PickSome({ pick, chosen, ticked, ...common }: Common & { chosen: string[]; ticked?: (keys: string[]) => void; pick: (keys: string[], before: string[]) => void }) {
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
    <Dialog label={common.label} close={common.close} as="picker" at={common.at}>
      <div className="some" onKeyDown={(event) => isSend(event) && (event.preventDefault(), done())}>
        <Options
          {...common}
          options={options}
          many
          chosen={keys}
          take={(key) => {
            const now = keys.includes(key) ? keys.filter((one) => one !== key) : [...keys, key];
            setKeys(now);
            ticked?.(now);
          }}
        />
        <div className="foot">
          <span className="quiet small">Enter picks, {isMac ? "⌘" : "Ctrl"}+Enter is done</span>
          <span className="space" />
          <button type="button" className="first" onClick={done}>Done</button>
        </div>
      </div>
    </Dialog>
  );
}

const SHOWN = 100;

function Options({ label, about, hint, keys, digits: byDigit, over, options, chosen, take: taken, words: tell, make, found = [], isDue, none = "Nothing has these words.", many, initial = "" }: Common & {
  chosen: string[];
  take: (key: string) => void;
  many?: boolean;
}) {
  const [words, setWords] = useState(initial);
  const id = useId();
  const list = useRef<HTMLUListElement>(null);
  const input = useRef<HTMLInputElement>(null);
  const take = (key: string) => {
    if (options.some((option) => option.key === key && option.isOff)) return;
    taken(key);
    // Where several are picked, the next words take the place of these.
    if (many) input.current?.select();
  };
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
    return [...fits.slice(0, SHOWN), ...more, ...(made && !fits.some(({ key }) => key === made.key) ? [made] : [])];
  }, [options, words, make, found]);
  // Where some cannot be taken, none is gone to by itself: Enter would mean the only one that can.
  const first = many ? 0 : shown.some(({ isOff }) => isOff) ? -1 : Math.max(0, shown.findIndex(({ key }) => chosen.includes(key)));
  // One of `options` is gone to by its key: when others come or go in the list that is open, Enter means the same one, and none when it
  // is that one that went. What the server finds comes and goes with the words.
  const placed = (at: number) => ({ at, key: options.find(({ key }) => key === shown[at]?.key)?.key });
  const [on, setOn] = useState(() => placed(first));
  const setAt = (at: number) => setOn(placed(at));
  const active = on.key === undefined ? Math.min(on.at, shown.length - 1) : shown.findIndex(({ key }) => key === on.key);
  useEffect(() => {
    // Of what is none of `options` there is no key to take, and to set the same place again would have this run for ever.
    if (on.key === undefined && placed(active).key !== undefined) setAt(active);
  }, [on, shown]);
  useEffect(() => {
    list.current?.children[active]?.scrollIntoView({ block: "nearest" });
  }, [active]);

  // Enter on what was found for earlier words means what these find, and waits for that: the first, or the one that was gone to.
  const waits = useRef<{ key: string | undefined }>(undefined);
  useEffect(() => {
    const waited = waits.current;
    waits.current = undefined;
    if (isDue || !waited) return;
    const one = waited.key === undefined ? shown[0] : shown.find(({ key }) => key === waited.key);
    if (one) take(one.key);
  }, [isDue]);

  const digits = byDigit && words === "";
  const onKeyDown = (event: KeyboardEvent) => {
    waits.current = undefined;
    const digit = digits && !event.metaKey && !event.ctrlKey && !event.altKey && /^[1-9]$/.test(event.key) ? shown[Number(event.key) - 1] : undefined;
    if (digit) {
      event.preventDefault();
      setAt(Number(event.key) - 1);
      return take(digit.key);
    }
    const move = { ArrowDown: 1, ArrowUp: -1, PageDown: 8, PageUp: -8 }[event.key];
    if (move) {
      event.preventDefault();
      const to = Math.abs(move) === 1 ? (Math.max(active, move > 0 ? -1 : 0) + move + shown.length) % shown.length : Math.min(shown.length - 1, Math.max(0, active + move));
      const at = shown[to]?.isOff ? shown.findIndex(({ isOff }) => !isOff) : to;
      if (shown.length > 0) setAt(at);
    } else if (event.key === "Enter" && !isSend(event) && !event.nativeEvent.isComposing) {
      event.preventDefault();
      const one = shown[active];
      if (isDue && (!one || found.includes(one))) waits.current = { key: active > 0 ? one!.key : undefined };
      else if (one) take(one.key);
    }
  };
  return (
    <>
      {about && <p className="about-it">{about}</p>}
      <div className="asks">
        <input
          ref={input}
          type="text"
          role="combobox"
          aria-label={label}
          aria-expanded="true"
          aria-controls={id}
          aria-activedescendant={shown[active] ? `${id}-${active}` : undefined}
          aria-autocomplete="list"
          autoFocus
          autoComplete="off"
          placeholder={hint ?? label}
          value={words}
          onKeyDown={onKeyDown}
          onChange={({ target }) => {
            setWords(target.value);
            setOn({ at: 0, key: undefined });
            tell?.(target.value);
          }}
        />
        {keys}
      </div>
      {over}
      <ul id={id} ref={list} role="listbox" aria-label={label} aria-multiselectable={many} className="options">
        {shown.map((option, index) => (
          <li
            key={option.key}
            id={`${id}-${index}`}
            role="option"
            aria-disabled={option.isOff}
            aria-selected={many ? chosen.includes(option.key) : index === active}
            className={index === active ? "active" : undefined}
            data-group={option.group !== shown[index - 1]?.group ? option.group || undefined : undefined}
            onPointerMove={() => index !== active && !option.isOff && setAt(index)}
            onClick={() => take(option.key)}
          >
            {many && <span className={chosen.includes(option.key) ? "box done" : "box"} />}
            {option.mark}
            <span className="name">{option.shows ?? option.name}</span>
            {option.hint !== undefined && <span className="hint">{option.hint}</span>}
            {!many && chosen.includes(option.key) && <><Icon is="check" /><span className="said">now</span></>}
            {digits && index < 9 && <kbd aria-hidden="true">{index + 1}</kbd>}
          </li>
        ))}
      </ul>
      {shown.length === 0 && <p className="quiet" role="status">{none}</p>}
    </>
  );
}

/** A choice at the end of a line, and the window that it opens. */
export function Choose({ name, is, waits, children }: { name: string; is: ReactNode; waits?: boolean; children: (at: At, close: () => void) => ReactNode }) {
  const [at, setAt] = useState<At>();
  return (
    <>
      <button type="button" className="plain" aria-haspopup="dialog" aria-disabled={waits} onClick={(event: MouseEvent<HTMLButtonElement>) => waits || setAt(atOf(event))}><span className="said">{name}: </span>{is}<Icon is="open" /></button>
      {at && children(at, () => setAt(undefined))}
    </>
  );
}
