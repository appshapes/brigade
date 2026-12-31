// A title or a description, edited where it stands: a click puts the cursor there, and what is typed keeps itself.

import { useEffect, useLayoutEffect, useRef, type Dispatch, type KeyboardEvent, type MouseEvent, type ReactNode, type SetStateAction } from "react";
import { caretAt } from "./caret.ts";
import { onProject } from "../core/named.ts";
import { isSend } from "./dialog.tsx";
import { box, useDraftOf } from "./drafts.ts";
import { Grows } from "./grows.tsx";
import { arrived, clean, forgetKept, isKept, isOthers, isUnkept, keep, keyOf, PAUSE, shows, textIn, textLeft, type, type Field } from "./keeping.ts";
import { isAnothers, useShown, useTeam } from "./team.tsx";

/** The text that has the cursor, and where in it that is to stand: at its end, when nothing is said. */
export interface At {
  field: Field;
  caret?: number | undefined;
}

/**
 * Whether a press is under way that will be a click. A finger's comes as one of the mouse once the finger is up, and it is
 * that one which takes the cursor from a text. One that opens a menu may never be said to end.
 */
let isDown = false;
const ENDS = ["mouseup", "dragend", "blur"];
addEventListener("mousedown", ({ button, ctrlKey }) => (isDown = button === 0 && !ctrlKey), true);
for (const end of ENDS) addEventListener(end, ({ target }) => end === "blur" && target !== window || (isDown = false), true);

/**
 * Runs once it is settled where a press that is under way goes to. Whatever the page shows differently for it would move
 * away from under the press, and the click would arrive nowhere.
 */
function afterPress(run: () => void): void {
  if (!isDown) return run();
  const done = () => {
    removeEventListener("click", done, true);
    for (const end of ENDS) removeEventListener(end, late, true);
    clearTimeout(timer);
    run();
  };
  // A press that is let go somewhere else is no click.
  let timer: ReturnType<typeof setTimeout> | undefined;
  const late = ({ type, target }: Event) => {
    if (type !== "blur" || target === window) timer ??= setTimeout(done);
  };
  addEventListener("click", done, true);
  for (const end of ENDS) addEventListener(end, late, true);
}

export function Text({ id, field, text, at: open, setAt, label, limit, hasEdit = field !== "title", also, children }: {
  id: string;
  field: Field;
  /** What the board has. */
  text: string;
  at: At | undefined;
  setAt: Dispatch<SetStateAction<At | undefined>>;
  /** What it is called, and the most characters it takes, when it is no work item's. */
  label?: string;
  /** Whether the button is here, and nowhere else on the page. */
  hasEdit?: boolean;
  limit?: number | undefined;
  /** What stands beside the button. */
  also?: ReactNode;
  children: (text: string) => ReactNode;
}) {
  const { store, line } = useTeam();
  const { limits } = useShown();
  const key = keyOf(store, id, field);
  const draft = useDraftOf(key);
  const at = open?.field === field ? open : undefined;
  const area = useRef<HTMLTextAreaElement>(null);
  const waits = isUnkept(field, draft);
  // One that waits with nobody at it, after a sign-in or a refusal, is in its box as well.
  const isBox = !!at || (waits && !draft!.left);

  // The id can change while this is open, and what runs when it closes has to know the last one.
  const now = useRef({ id, isBox });
  now.current = { id, isBox };
  const leave = () => keep(store, now.current.id, field, true);

  useEffect(() => arrived(store, id, field), [store, id, field, text]);
  useEffect(() => shows(key), [key]);
  useEffect(() => (isBox ? box(() => keep(store, now.current.id, field, false)) : undefined), [isBox, store, field]);
  // Whoever goes to another work item or another page leaves the text as well. One who is signed out, or
  // in whose browser somebody else is signed in, goes on with it later.
  useEffect(() => () => void (now.current.isBox && line.state !== "out" && !isAnothers() && leave()), []);
  useEffect(() => {
    if (!isBox || !waits) return;
    const timer = setTimeout(() => keep(store, now.current.id, field, false), PAUSE);
    return () => clearTimeout(timer);
  }, [isBox, waits, draft?.text, draft?.of]);
  // With the box and not after it: who presses a key and types on would lose the first letters.
  useLayoutEffect(() => {
    const element = area.current;
    if (!at || !element || element === document.activeElement) return;
    // Somebody who clicked is looking at the place already.
    element.focus({ preventScroll: at.caret !== undefined });
    const caret = at.caret ?? element.value.length;
    element.setSelectionRange(caret, caret);
  }, [at]);

  if (!isBox) {
    const click = (event: MouseEvent<HTMLDivElement>) => {
      if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      if ((event.target as Element).closest("a, button") || !getSelection()!.isCollapsed) return;
      setAt({ field, caret: caretAt(text, event.currentTarget, event) });
    };
    const edit = <button type="button" aria-label={label && `Edit: ${label}`} onClick={() => setAt({ field })}>Edit</button>;
    return (
      <>
        <div className={`text ${field}`} onClick={click}>{children(textLeft(field, draft, text))}</div>
        {hasEdit && (also ? <span className="edit-row">{edit}{also}</span> : edit)}
      </>
    );
  }

  const onKeyDown = (event: KeyboardEvent<HTMLTextAreaElement>) => {
    if (event.nativeEvent.isComposing) return;
    const isOn = field === "title" && !event.altKey && !event.shiftKey && !event.metaKey && !event.ctrlKey && ["Enter", "Tab"].includes(event.key);
    if (isOn) {
      event.preventDefault();
      leave();
      setAt({ field: "description" });
    } else if (event.key === "Escape" || isSend(event)) {
      event.preventDefault();
      // The box is left with the focus, and what is in it is kept.
      event.currentTarget.closest<HTMLElement>(".beside, [data-texts]")!.focus({ preventScroll: true });
    }
  };
  const isOther = draft && waits && (draft.met || isOthers(field, draft, text));
  return (
    <div className={`text ${field}`}>
      <Grows
        box={area}
        aria-label={label ?? (field === "title" ? "Title" : "Description")}
        maxLength={limit ?? (field === "title" ? limits.title : limits.description)}
        placeholder={field === "title" ? undefined : "**Bold**, - lists and links work"}
        value={textIn(field, draft, text)}
        set={(typed) => type(store, id, field, field === "title" ? typed.replace(/\n/g, " ") : typed)}
        onFocus={() => at || setAt({ field })}
        onBlur={({ currentTarget }) => {
          // The whole window was left, and the cursor is still here when somebody comes back.
          if (document.activeElement === currentTarget) return;
          afterPress(() => {
            // They may have come back to it with the same press.
            if (document.activeElement === currentTarget) return;
            leave();
            setAt((now) => (now === at ? undefined : now));
          });
        }}
        onKeyDown={onKeyDown}
      />
      {isOther && <p role="status" className="warn">Somebody has changed {label ? "this" : `the ${field}`} while you write. When you leave it, you see both and choose.</p>}
      {draft?.refused && draft.refused.text === clean(field, draft.text) && <p role="alert" className="warn">This is not on the board. {draft.refused.why} It is kept once you have changed it.</p>}
    </div>
  );
}

/** Says of a work item, a project or a requirement whether what was typed in its texts is on the board. A project's name is typed in a window. */
export function IsKept({ id }: { id: string }) {
  const { store } = useTeam();
  const drafts = [["title", useDraftOf(keyOf(store, id, "title"))], ["description", useDraftOf(keyOf(store, id, "description"))], ["out_of_scope", useDraftOf(keyOf(store, id, "out_of_scope"))]] as const;
  const now = useRef(id);
  now.current = id;
  useEffect(() => () => forgetKept(store, now.current), [store]);
  const { requirement, project } = onProject(id) ?? {};
  const isOfProject = !!project && !requirement;
  const said = () => {
    if (drafts.some(([field, draft]) => !(field === "title" && isOfProject) && isUnkept(field, draft))) return "Not kept yet";
    if (drafts.some(([, draft]) => draft?.sent !== undefined)) return "Keeping it";
    return isKept(store, id) ? "Kept" : "";
  };
  return <span role="status" className="is-kept quiet small">{said()}</span>;
}
